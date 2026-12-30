//! Requests that go on as they are, with only the model's name changed: chat, embeddings,
//! reranking, decisions, and the formats of Codex (/v1/responses) and Claude Code (/v1/messages).

use std::sync::Arc;

use axum::body::{Body, Bytes};
use axum::extract::State;
use axum::http::{header, HeaderMap, HeaderName, HeaderValue};
use axum::response::{IntoResponse, Response};
use axum::{Extension, Json};
use futures_util::StreamExt;
use serde_json::{json, Map, Value};

use crate::calls::Call;
use crate::config::Provider;
use crate::remembered;
use crate::room::Busy;
use crate::routing::{find, try_targets, Need, Target};
use crate::server::{error_answer, parse_object, purpose_for, AppState, Caller, Shared, PASS_HEADERS, PURPOSE_HEADER};
use crate::upstream::{
    auth_headers, cohere_root, connection_error, map_status, read_limited, send_retry, upstream_url, UpstreamError, MAX_ERROR_BODY,
    TOTAL_TIMEOUT,
};
use crate::usage::Tokens;

const MAX_ANSWER: usize = 64 * 1024 * 1024;

#[derive(Clone, Copy, PartialEq)]
enum Format {
    Chat,
    Responses,
    Messages,
    CountTokens,
    Embeddings,
    Rerank,
    /// The last part of the address the program used.
    Decision(&'static str),
}

impl Format {
    fn service(self) -> &'static str {
        match self {
            Format::Embeddings => "embeddings",
            Format::Rerank => "rerank",
            Format::Decision(_) => "decision",
            _ => "chat",
        }
    }

    fn agent(self) -> Option<&'static str> {
        match self {
            Format::Responses => Some("responses"),
            Format::Messages | Format::CountTokens => Some("messages"),
            _ => None,
        }
    }

    fn url(self, provider: &Provider) -> String {
        match self {
            Format::Chat => upstream_url(provider, "chat/completions"),
            Format::Responses => upstream_url(provider, "responses"),
            Format::Messages => upstream_url(provider, "messages"),
            Format::CountTokens => upstream_url(provider, "messages/count_tokens"),
            Format::Embeddings => upstream_url(provider, "embeddings"),
            Format::Rerank if provider.adapter() == "cohere" => format!("{}/v2/rerank", cohere_root(provider)),
            Format::Rerank => upstream_url(provider, "rerank"),
            Format::Decision(asked) => upstream_url(
                provider,
                match provider.preset.as_str() {
                    "openrouter" => "decisions",
                    "typesafe" | "ollama-local" | "ollama-network" | "lmstudio-local" | "lmstudio-network" => "systemone",
                    _ => asked,
                },
            ),
        }
    }

    fn headers(self, target: &Target, incoming: &HeaderMap) -> HeaderMap {
        let mut headers = auth_headers(&target.provider, &target.key);
        let mut pass = |name: &'static str| {
            if let Some(value) = incoming.get(name) {
                headers.insert(HeaderName::from_static(name), value.clone());
            }
        };
        if self.agent() == Some("messages") {
            pass("anthropic-version");
            pass("anthropic-beta");
            // Its own API reads a Bearer value as a login, not as a key.
            if target.provider.preset == "anthropic" {
                headers.remove(header::AUTHORIZATION);
            }
        } else if let Format::Decision(_) = self {
            pass("typesafe-danger-zone-images");
        }
        headers
    }
}

/// Does the conversation carry a picture?
fn has_pictures(value: &Value) -> bool {
    match value {
        Value::Array(items) => items.iter().any(has_pictures),
        Value::Object(map) => {
            matches!(map.get("type").and_then(Value::as_str), Some("image_url" | "input_image" | "image"))
                || map.get("content").is_some_and(has_pictures)
        }
        _ => false,
    }
}

/// Reads a stream as it passes: the first token, the tokens used, and the extra last event that
/// only we asked for, which is taken out.
#[derive(Default)]
struct Tap {
    line: Vec<u8>,
    /// Take out the event that holds nothing but the usage.
    hide: bool,
    skip_blank: bool,
    ended: bool,
}

impl Tap {
    fn read_line(&mut self, tokens: &mut Tokens) -> bool {
        let text = String::from_utf8_lossy(&self.line);
        let text = text.trim_end();
        if text.is_empty() {
            return !std::mem::take(&mut self.skip_blank);
        }
        self.skip_blank = false;
        let Some(data) = text.strip_prefix("data:").map(str::trim) else { return true };
        if data == "[DONE]" {
            self.ended = true;
            return true;
        }
        let Ok(event) = serde_json::from_str::<Value>(data) else { return true };
        tokens.observe(&event);
        if matches!(event["type"].as_str(), Some("message_stop" | "response.completed" | "response.incomplete" | "response.failed")) {
            self.ended = true;
        }
        let only_usage = event["usage"].is_object() && event["choices"].as_array().is_some_and(|c| c.is_empty());
        self.skip_blank = self.hide && only_usage;
        !self.skip_blank
    }

    /// What goes on to the program of this chunk.
    fn pass(&mut self, chunk: Bytes, tokens: &mut Tokens) -> Bytes {
        let mut out = Vec::new();
        for part in chunk.split_inclusive(|b| *b == b'\n') {
            self.line.extend_from_slice(part);
            if part.ends_with(b"\n") {
                let keep = self.read_line(tokens);
                if self.hide && keep {
                    out.extend_from_slice(&self.line);
                }
                self.line.clear();
            } else if self.line.len() > MAX_ANSWER {
                self.line.clear();
            }
        }
        if self.hide { out.into() } else { chunk }
    }

    fn rest(&mut self, tokens: &mut Tokens) -> Bytes {
        if self.line.is_empty() {
            return Bytes::new();
        }
        let keep = self.read_line(tokens);
        let line = std::mem::take(&mut self.line);
        if self.hide && keep { line.into() } else { Bytes::new() }
    }
}

enum Answer {
    Whole(HeaderMap, Bytes),
    Stream(HeaderMap, reqwest::Response, bool, Option<Busy>),
}

/// Asks one target. A stream comes back once the provider agreed to answer. `context`: how many tokens it should read.
async fn ask(
    state: Arc<AppState>,
    format: Format,
    context: Option<u64>,
    mut body: Map<String, Value>,
    incoming: HeaderMap,
    target: Target,
) -> Result<Answer, UpstreamError> {
    let provider = &target.provider;
    let stream = body.get("stream").and_then(Value::as_bool).unwrap_or(false);
    let name = crate::control::sized(&state, &target, context).await;
    body.insert("model".into(), json!(name));
    let mut hide = false;
    if format == Format::Chat && stream && provider.preset().is_some_and(|p| p.stream_usage) {
        let options = body.entry("stream_options").or_insert_with(|| json!({}));
        if options.is_null() {
            *options = json!({});
        }
        if let Some(options) = options.as_object_mut() {
            hide = options.get("include_usage").and_then(Value::as_bool) != Some(true);
            options.insert("include_usage".into(), json!(true));
        }
    }
    // Venice puts words of its own before those of the program, unless it is told not to.
    if format == Format::Chat && provider.preset == "venice" {
        if let Some(own) = body.entry("venice_parameters").or_insert_with(|| json!({})).as_object_mut() {
            own.entry("include_venice_system_prompt").or_insert(json!(false));
        }
    }
    let busy = if format == Format::CountTokens { None } else { crate::room::make(&state, &target, format.service(), &name, context).await? };
    let mut request = state
        .client
        .post(format.url(provider))
        .headers(format.headers(&target, &incoming))
        .header(header::CONTENT_TYPE, "application/json")
        .header(header::ACCEPT, if stream { "text/event-stream" } else { "application/json" })
        .body(serde_json::to_vec(&body).unwrap_or_default());
    if let Some(purpose) = purpose_for(provider, &incoming) {
        request = request.header(HeaderName::from_static(PURPOSE_HEADER), purpose);
    }
    if !stream {
        request = request.timeout(TOTAL_TIMEOUT);
    }
    let upstream = send_retry(request).await.map_err(|e| connection_error(provider, &e))?;
    let status = upstream.status().as_u16();
    if status != 200 {
        let raw = read_limited(upstream, MAX_ERROR_BODY).await.unwrap_or_default();
        return Err(map_status(provider, status, &raw, &state.store.all_keys()));
    }
    let mut headers = HeaderMap::new();
    for name in PASS_HEADERS {
        if let Some(value) = upstream.headers().get(name) {
            headers.insert(name, value.clone());
        }
    }
    if stream {
        headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache"));
        return Ok(Answer::Stream(headers, upstream, hide, busy));
    }
    let raw = read_limited(upstream, MAX_ANSWER).await.map_err(|e| connection_error(provider, &e))?;
    if raw.len() >= MAX_ANSWER {
        return Err(UpstreamError::bad_answer(format!("{} sent an answer that is too long.", provider.name)));
    }
    Ok(Answer::Whole(headers, raw))
}

struct Streaming {
    upstream: futures_util::stream::BoxStream<'static, reqwest::Result<Bytes>>,
    tap: Tap,
    call: Call,
    over: bool,
    /// Until the last word its model is not unloaded.
    busy: Option<Busy>,
}

/// Chunk by chunk, as they arrive. Once it has begun it is never moved to another provider.
fn stream_body(upstream: reqwest::Response, hide: bool, mut call: Call, busy: Option<Busy>) -> Body {
    // Until the end is seen, a program that hangs up is what ended it.
    call.row.error = "stopped".into();
    let start = Streaming { upstream: upstream.bytes_stream().boxed(), tap: Tap { hide, ..Default::default() }, call, over: false, busy };
    Body::from_stream(futures_util::stream::unfold(start, |mut s| async move {
        if s.over {
            return None;
        }
        let unread = |s: &Streaming, yes| if let Some(busy) = &s.busy { busy.unread(yes) };
        unread(&s, false);
        let next = match s.call.here() {
            // Stopped by the person: it ends here, with what was said so far.
            Some(here) => here.run(s.upstream.next()).await?,
            None => s.upstream.next().await,
        };
        let item = match next {
            Some(Ok(chunk)) => {
                s.call.first_token();
                let out = s.tap.pass(chunk, &mut s.call.tokens);
                if s.tap.ended {
                    s.call.row.error.clear();
                }
                Ok(out)
            }
            Some(Err(error)) => {
                s.over = true;
                if !s.tap.ended {
                    s.call.row.error = "stream_cut".into();
                }
                Err(error)
            }
            None => {
                s.over = true;
                s.call.row.error.clear();
                Ok(s.tap.rest(&mut s.call.tokens))
            }
        };
        unread(&s, true);
        Some((item, s))
    }))
}

/// Which model answered, for a program that asked for an alias.
pub fn mark(headers: &mut HeaderMap, call: &Call) {
    if let Ok(value) = HeaderValue::from_str(&format!("{}/{}", call.row.provider, call.row.model)) {
        headers.insert("x-omni-model", value);
    }
    headers.insert("x-omni-attempts", HeaderValue::from(call.row.attempts));
}

async fn relay(format: Format, state: Shared, caller: Caller, incoming: HeaderMap, raw: Bytes) -> Response {
    let answer_error = |error: UpstreamError| {
        if format.agent() == Some("messages") {
            // Claude Code reads Anthropic's shape.
            let status = error_answer(&error).status();
            let kind = if error.status == 429 { "rate_limit_error" } else { error.err_type };
            return (status, Json(json!({"type": "error", "error": {"type": kind, "message": error.message}}))).into_response();
        }
        error_answer(&error)
    };
    let mut body = match parse_object(&raw) {
        Ok(body) => body,
        Err(error) => return answer_error(error),
    };
    let vision = ["messages", "input"].iter().any(|k| body.get(*k).is_some_and(has_pictures));
    let need = Need { service: format.service(), vision, agent: format.agent() };
    let route = match find(&state, &caller, body.get("model").and_then(Value::as_str), need) {
        Ok(route) => route,
        Err(error) => return answer_error(error),
    };
    // The formats of Codex and Claude Code have other names, and these programs always say what they want.
    if format.agent().is_none() {
        if vision {
            remembered::fill(caller.app(), "vision", &mut body);
        }
        remembered::fill(caller.app(), format.service(), &mut body);
    }
    // Our own word: no provider knows it.
    let context = if state.pal() || format != Format::Chat { None } else { body.remove("context_length").and_then(|n| n.as_f64()).filter(|n| (512.0..=2e6).contains(n)).map(|n| n as u64) };
    let mut call = Call::new(&state, &caller, format.service(), route.alias.clone());
    call.silent = format == Format::CountTokens;
    let answer = try_targets(&state, &route, &mut call, |target| {
        ask(state.clone(), format, context, body.clone(), incoming.clone(), target)
    })
    .await;
    let (mut headers, body) = match answer {
        Err(error) => return answer_error(error),
        Ok(Answer::Whole(headers, raw)) => {
            if let Ok(data) = serde_json::from_slice::<Value>(&raw) {
                call.tokens.observe(&data);
            }
            (headers, Err(raw))
        }
        Ok(Answer::Stream(headers, upstream, hide, busy)) => (headers, Ok((upstream, hide, busy))),
    };
    mark(&mut headers, &call);
    let body = match body {
        Ok((upstream, hide, busy)) => stream_body(upstream, hide, call, busy),
        Err(raw) => Body::from(raw),
    };
    (headers, body).into_response()
}

macro_rules! route {
    ($name:ident, $format:expr) => {
        pub async fn $name(State(state): State<Shared>, Extension(caller): Extension<Caller>, headers: HeaderMap, raw: Bytes) -> Response {
            relay($format, state, caller, headers, raw).await
        }
    };
}
route!(chat, Format::Chat);
route!(responses, Format::Responses);
route!(messages, Format::Messages);
route!(count_tokens, Format::CountTokens);
route!(embeddings, Format::Embeddings);
route!(rerank, Format::Rerank);
route!(decisions, Format::Decision("decisions"));
route!(systemone, Format::Decision("systemone"));

#[cfg(test)]
mod tests {
    use super::*;

    fn run(hide: bool, chunks: &[&str]) -> (String, Tokens, bool) {
        let mut tap = Tap { hide, ..Default::default() };
        let mut tokens = Tokens::default();
        let mut out = Vec::new();
        for chunk in chunks {
            out.extend_from_slice(&tap.pass(Bytes::from(chunk.to_string()), &mut tokens));
        }
        out.extend_from_slice(&tap.rest(&mut tokens));
        (String::from_utf8(out).unwrap(), tokens, tap.ended)
    }

    #[test]
    fn the_usage_we_asked_for_is_taken_out_wherever_the_chunks_break() {
        let text = "data: {\"choices\":[{\"delta\":{\"content\":\"ж\"}}],\"usage\":null}\n\ndata: {\"choices\":[],\"usage\":{\"prompt_tokens\":3,\"completion_tokens\":1}}\n\ndata: [DONE]\n\n";
        let want = "data: {\"choices\":[{\"delta\":{\"content\":\"ж\"}}],\"usage\":null}\n\ndata: [DONE]\n\n";
        for size in [1, 2, 7, 50, 1000] {
            let mut tap = Tap { hide: true, ..Default::default() };
            let mut tokens = Tokens::default();
            let mut out = Vec::new();
            for chunk in text.as_bytes().chunks(size) {
                out.extend_from_slice(&tap.pass(Bytes::copy_from_slice(chunk), &mut tokens));
            }
            assert_eq!(String::from_utf8(out).unwrap(), want, "chunks of {size}");
            assert_eq!((tokens.input, tokens.output, tap.ended), (Some(3), Some(1), true));
        }
        let (whole, tokens, _) = run(false, &[text]);
        assert_eq!((whole.as_str(), tokens.input), (text, Some(3)));
        // The last line without an end still counts.
        assert_eq!(run(true, &["data: [DONE]"]), ("data: [DONE]".into(), Tokens::default(), true));
    }

    #[test]
    fn pictures_are_found_in_every_format() {
        assert!(has_pictures(&json!([{"role": "user", "content": [{"type": "text"}, {"type": "image_url"}]}])));
        assert!(has_pictures(&json!([{"role": "user", "content": [{"type": "tool_result", "content": [{"type": "image"}]}]}])));
        assert!(!has_pictures(&json!([{"role": "user", "content": "type image_url"}])));
    }
}
