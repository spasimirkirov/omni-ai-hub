//! Short ways in: /chat, /vision, /image, /tts, /stt, /decision, /embed and /generate. The same requests as at
//! /v1/..., for programs that do not want to know those addresses. Without a model the one in use answers.

use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, State};
use axum::http::HeaderMap;
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use axum::{Extension, Json, Router};
use serde_json::{json, Value};

use crate::server::{bad_request, error_answer, parse_object, Caller, Shared};
use crate::upstream::UpstreamError;
use crate::{media, relay};

pub fn routes(recordings: DefaultBodyLimit) -> Router<Shared> {
    Router::new()
        .route("/chat", post(relay::chat))
        .route("/vision", post(vision))
        .route("/image", post(media::images))
        .route("/tts", post(media::speech))
        .route("/stt", post(media::transcriptions).layer(recordings))
        .route("/decision", post(decision))
        .route("/embed", post(relay::embeddings))
        .route("/generate", post(generate))
        .route("/v1/generate", post(generate))
}

/// The request with this ability's name where it names no model.
fn meant_for(ability: &str, raw: Bytes) -> Bytes {
    let Ok(mut body) = parse_object(&raw) else { return raw };
    if body.get("model").and_then(Value::as_str).is_none_or(|m| m.trim().is_empty()) {
        body.insert("model".into(), json!(ability));
        return Value::Object(body).to_string().into();
    }
    raw
}

async fn vision(state: State<Shared>, caller: Extension<Caller>, headers: HeaderMap, raw: Bytes) -> Response {
    relay::chat(state, caller, headers, meant_for("vision", raw)).await
}

/// Questions about a text go to a decision model, a conversation to the model chosen for decisions.
async fn decision(state: State<Shared>, caller: Extension<Caller>, headers: HeaderMap, raw: Bytes) -> Response {
    if parse_object(&raw).is_ok_and(|body| body.contains_key("questions")) {
        return relay::decisions(state, caller, headers, raw).await;
    }
    relay::chat(state, caller, headers, meant_for("decision", raw)).await
}

/// {"prompt", "system"?, "model"?, ...} -> {"text", "model"}
async fn generate(state: State<Shared>, caller: Extension<Caller>, headers: HeaderMap, raw: Bytes) -> Response {
    let mut body = match parse_object(&raw) {
        Ok(body) => body,
        Err(error) => return error_answer(&error),
    };
    let mut take = |key: &str| body.remove(key).and_then(|v| v.as_str().map(String::from)).filter(|text| !text.trim().is_empty());
    let (prompt, system) = (take("prompt"), take("system"));
    let Some(prompt) = prompt else {
        return error_answer(&bad_request("Give a text in \"prompt\".", "invalid_input"));
    };
    if body.get("stream").and_then(Value::as_bool) == Some(true) {
        return error_answer(&bad_request("/generate answers with the whole text. For a stream use /chat.", "invalid_input"));
    }
    let system = system.map(|text| json!({"role": "system", "content": text}));
    body.insert("messages".into(), system.into_iter().chain([json!({"role": "user", "content": prompt})]).collect());
    let answer = relay::chat(state, caller, headers, Value::Object(body).to_string().into()).await;
    if !answer.status().is_success() {
        return answer;
    }
    let model = answer.headers().get("x-omni-model").and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
    let raw = axum::body::to_bytes(answer.into_body(), usize::MAX).await.unwrap_or_default();
    let data: Value = serde_json::from_slice(&raw).unwrap_or(Value::Null);
    match data["choices"][0]["message"]["content"].as_str() {
        Some(text) => Json(json!({"text": text, "model": model})).into_response(),
        None => error_answer(&UpstreamError::bad_answer(format!("{model} answered without a text."))),
    }
}
