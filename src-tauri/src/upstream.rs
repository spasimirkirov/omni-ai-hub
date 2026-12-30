//! Talking to the user's provider: request headers, the model list, error mapping.

use std::time::Duration;

use bytes::Bytes;
use reqwest::header::{HeaderMap, HeaderName, HeaderValue, RETRY_AFTER};
use serde::Serialize;
use serde_json::{json, Value};

use crate::catalog;
use crate::config::{Price, Provider};
use crate::logging::redact;
use crate::warn;

pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
/// Non-streaming completions can take minutes on reasoning models.
pub const TOTAL_TIMEOUT: Duration = Duration::from_secs(300);
/// A silent socket is a dead one, also while streaming. It also counts while waiting for the first
/// byte, so it may not be shorter than TOTAL_TIMEOUT: a model that thinks for minutes is not dead.
pub const READ_TIMEOUT: Duration = TOTAL_TIMEOUT;
pub const MAX_ERROR_BODY: usize = 64 * 1024;
pub const MAX_MODELS_BODY: usize = 16 * 1024 * 1024;
/// Tries after the first one when the provider is busy (429, 503).
pub const RETRIES: u32 = 2;
/// A longer Retry-After is not waited for: the error goes back to the program at once.
pub const MAX_RETRY_WAIT: Duration = Duration::from_secs(8);

/// May the same request go to another provider after this error?
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failover {
    /// The request itself is wrong: it would fail anywhere.
    No,
    /// This provider surely did no work (busy, no access, no connection).
    Safe,
    /// It may have run, and been billed, before it failed.
    MayHaveRun,
}

#[derive(Debug, Clone)]
pub struct UpstreamError {
    pub status: u16,
    pub message: String,
    pub code: &'static str,
    pub err_type: &'static str,
    pub failover: Failover,
}

/// As the statistics write it too.
pub const STOPPED: &str = "stopped";

impl UpstreamError {
    /// The person pressed Stop. Not a status that programs try again by themselves.
    pub fn stopped() -> Self {
        Self::new(400, "It was stopped in Omni AI Hub.", STOPPED, "invalid_request_error")
    }

    pub fn new(status: u16, message: impl Into<String>, code: &'static str, err_type: &'static str) -> Self {
        UpstreamError { status, message: message.into(), code, err_type, failover: Failover::No }
    }

    pub fn failover(mut self, failover: Failover) -> Self {
        self.failover = failover;
        self
    }

    /// The provider answered, but not with what was asked for.
    pub fn bad_answer(message: String) -> Self {
        Self::new(502, message, "upstream_bad_response", "api_error").failover(Failover::MayHaveRun)
    }

    pub fn body(&self) -> Value {
        json!({"error": {"message": self.message, "type": self.err_type, "code": self.code}})
    }

    pub fn missing_key(provider: &Provider) -> Self {
        Self::new(401, format!("{} has no API key yet.", provider.name), "missing_api_key", "authentication_error").failover(Failover::Safe)
    }
}

/// The client for provider APIs. Redirects are not followed: a redirect could carry a key
/// header (x-api-key, xi-api-key) to another host. No cookies are kept.
pub fn api_client() -> reqwest::Client {
    reqwest::Client::builder()
        .no_gzip() // only the price list is packed (prices.rs)
        .connect_timeout(CONNECT_TIMEOUT)
        .read_timeout(READ_TIMEOUT)
        .redirect(reqwest::redirect::Policy::none())
        .user_agent(concat!("OmniAiHub/", env!("CARGO_PKG_VERSION")))
        .build()
        .expect("http client")
}

/// For picture addresses a provider answers with: https only, a few redirects, no key ever.
pub fn download_client() -> reqwest::Client {
    reqwest::Client::builder()
        .no_gzip() // only the price list is packed (prices.rs)
        .connect_timeout(CONNECT_TIMEOUT)
        .timeout(Duration::from_secs(60))
        .redirect(reqwest::redirect::Policy::custom(|attempt| {
            if attempt.url().scheme() == "https" && attempt.previous().len() < 5 {
                attempt.follow()
            } else {
                attempt.stop()
            }
        }))
        .build()
        .expect("http client")
}

/// How long to wait before trying again, or None to give up and pass on what came back.
/// Only where the provider surely did no work, so nothing is run (and billed) twice: it answered
/// 429 or 503 (busy), or the connection could not be made (tried once more: a server that is
/// off stays off). Never after 500, 502, 504 or a timeout: the request may have run.
pub fn retry_wait(attempt: u32, status: Option<u16>, retry_after: Option<&str>) -> Option<Duration> {
    match status {
        None => (attempt == 0).then_some(Duration::from_millis(500)),
        Some(429 | 503) if attempt < RETRIES => {
            let wait = match retry_after.and_then(|v| v.trim().parse::<f64>().ok()) {
                Some(seconds) if seconds.is_finite() && seconds >= 0.0 => Duration::from_secs_f64(seconds),
                _ => Duration::from_secs(1 << attempt),
            };
            (wait <= MAX_RETRY_WAIT).then_some(wait)
        }
        _ => None,
    }
}

/// `request.send()`, trying again as `retry_wait` allows. Every request here has a body in memory,
/// so it can be cloned; one that cannot is sent once.
pub async fn send_retry(request: reqwest::RequestBuilder) -> Result<reqwest::Response, reqwest::Error> {
    let mut attempt = 0;
    loop {
        let Some(this) = request.try_clone() else {
            return request.send().await;
        };
        let result = this.send().await;
        let wait = match &result {
            Ok(response) => retry_wait(
                attempt,
                Some(response.status().as_u16()),
                response.headers().get(RETRY_AFTER).and_then(|v| v.to_str().ok()),
            ),
            Err(error) if error.is_connect() => retry_wait(attempt, None, None),
            Err(_) => None,
        };
        let Some(wait) = wait else {
            return result;
        };
        match &result {
            Ok(response) => warn!("Provider busy (HTTP {}), trying again in {:.1} s", response.status().as_u16(), wait.as_secs_f64()),
            Err(_) => warn!("Could not connect, trying again in {:.1} s", wait.as_secs_f64()),
        }
        tokio::time::sleep(wait).await;
        attempt += 1;
    }
}

pub async fn read_limited(mut response: reqwest::Response, limit: usize) -> Result<Bytes, reqwest::Error> {
    let mut out: Vec<u8> = Vec::new();
    while let Some(chunk) = response.chunk().await? {
        out.extend_from_slice(&chunk);
        if out.len() >= limit {
            out.truncate(limit);
            break;
        }
    }
    Ok(Bytes::from(out))
}

/// The key goes only to its own provider; a server of your own without a key gets none.
pub fn auth_headers(provider: &Provider, key: &str) -> HeaderMap {
    let mut headers = HeaderMap::new();
    let preset = provider.preset();
    if let Some(preset) = preset {
        for (name, value) in preset.headers {
            headers.insert(HeaderName::from_static(name), HeaderValue::from_static(value));
        }
    }
    if key.is_empty() {
        return headers;
    }
    if let Ok(mut value) = HeaderValue::from_str(&format!("Bearer {key}")) {
        value.set_sensitive(true);
        headers.insert(reqwest::header::AUTHORIZATION, value);
    }
    if let Some(name) = preset.map(|p| p.key_header).filter(|h| !h.is_empty()) {
        if let Ok(mut value) = HeaderValue::from_str(key) {
            value.set_sensitive(true);
            headers.insert(HeaderName::from_static(name), value);
        }
    }
    headers
}

pub fn upstream_url(provider: &Provider, path: &str) -> String {
    format!("{}/{}", provider.base_url, path.trim_start_matches('/'))
}

fn upstream_message(raw: &[u8], keys: &[String]) -> String {
    let Ok(data) = serde_json::from_slice::<Value>(raw) else { return String::new() };
    let error = data.get("error");
    let message = match error.or_else(|| data.get("detail")) {
        Some(Value::Object(map)) => map.get("message").and_then(Value::as_str).unwrap_or("").to_string(),
        Some(Value::String(text)) => text.clone(),
        _ => data.get("message").and_then(Value::as_str).unwrap_or("").to_string(),
    };
    let cut: String = message.chars().take(500).collect();
    redact(&cut, keys)
}

/// Upstream status to a clear error. Auth failures never quote the upstream text: some
/// providers echo part of the key in it.
pub fn map_status(provider: &Provider, status: u16, raw: &[u8], keys: &[String]) -> UpstreamError {
    let failover = match status {
        401 | 402 | 403 | 404 | 429 | 503 => Failover::Safe,
        500..=599 => Failover::MayHaveRun,
        _ => Failover::No,
    };
    status_error(provider, status, raw, keys).failover(failover)
}

fn status_error(provider: &Provider, status: u16, raw: &[u8], keys: &[String]) -> UpstreamError {
    let name = &provider.name;
    match status {
        401 => UpstreamError::new(
            401,
            format!("{name} rejected the API key. Check it in Omni AI Hub."),
            "invalid_api_key",
            "authentication_error",
        ),
        402 => UpstreamError::new(
            402,
            format!("{name} needs payment: check the balance or billing of your account."),
            "insufficient_quota",
            "billing_error",
        ),
        403 => UpstreamError::new(
            403,
            format!("{name} refused the request: the key has no access to this model or endpoint."),
            "permission_denied",
            "permission_error",
        ),
        429 => {
            let detail = upstream_message(raw, keys);
            let suffix = if detail.is_empty() { String::new() } else { format!(" {detail}") };
            UpstreamError::new(429, format!("Rate limited by {name}.{suffix}"), "rate_limited", "rate_limit_error")
        }
        500..=599 => {
            // Why a model of this computer does not load, only its own program knows.
            let detail = if provider.is_local() { upstream_message(raw, keys) } else { String::new() };
            let text = if detail.is_empty() { format!("{name} is unavailable right now (HTTP {status}). Try again later.") } else { format!("{name}: {detail}") };
            UpstreamError::new(502, text, "upstream_unavailable", "api_error")
        }
        _ => {
            let detail = upstream_message(raw, keys);
            let detail = if detail.is_empty() { format!("HTTP {status}") } else { detail };
            let status = if (400..600).contains(&status) { status } else { 502 };
            UpstreamError::new(status, format!("{name}: {detail}"), "upstream_error", "invalid_request_error")
        }
    }
}

pub fn connection_error(provider: &Provider, error: &reqwest::Error) -> UpstreamError {
    let failover = if error.is_connect() { Failover::Safe } else { Failover::MayHaveRun };
    let (status, message, code) = if error.is_timeout() {
        (504, format!("{} did not answer in time.", provider.name), "upstream_timeout")
    } else if error.is_redirect() || error.status().is_some_and(|s| s.is_redirection()) {
        (502, format!("{} answered with a redirect. Check the address.", provider.name), "upstream_bad_response")
    } else {
        (502, format!("Could not reach {}. Check the address and the connection.", provider.name), "upstream_unreachable")
    };
    UpstreamError::new(status, message, code, "api_error").failover(failover)
}

/// True only when the provider itself says so: a ":free" model id, or a price of zero for both
/// input and output (OpenRouter's "pricing" field). Nothing is guessed.
pub fn is_free(entry: &Value) -> bool {
    if entry.get("id").and_then(Value::as_str).is_some_and(|id| id.ends_with(":free")) {
        return true;
    }
    let Some(pricing) = entry.get("pricing").and_then(Value::as_object) else { return false };
    let price = |key: &str| -> Option<f64> {
        match pricing.get(key)? {
            Value::Number(n) => n.as_f64(),
            Value::String(s) => s.trim().parse().ok(),
            _ => None,
        }
    };
    matches!((price("prompt"), price("completion")), (Some(a), Some(b)) if a == 0.0 && b == 0.0)
}

#[derive(Debug, Clone, Default, Serialize, PartialEq)]
pub struct OfferedModel {
    pub id: String,
    pub free: bool,
    /// What it can do: from the provider, else the catalog, else guessed from its name.
    pub services: Vec<String>,
    pub price: Option<Price>,
    /// Turned on by itself for a new connection.
    pub recommended: bool,
    /// "2026-11-09", where known.
    pub released: String,
    /// As in `ModelEntry`.
    pub privacy: String,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct GivenModel {
    pub id: String,
    pub free: bool,
    pub services: Vec<String>,
}

/// How many tokens a model reads, as its provider's list says it: each calls it something else.
fn reads(entry: &Value) -> Option<u64> {
    let spec = ["context_length", "context_window", "max_context_length", "max_model_len"].iter().map(|k| &entry[*k]);
    spec.chain([&entry["model_spec"]["availableContextTokens"]]).find_map(Value::as_u64).filter(|n| *n >= 512)
}

/// What the lists said, by "<provider>/<model>". 0 = its provider does not say.
static SIZES: std::sync::Mutex<std::collections::BTreeMap<String, u64>> = std::sync::Mutex::new(std::collections::BTreeMap::new());

/// How many tokens a model reads, for one the catalog does not know. Its provider is asked once.
pub async fn context(client: &reqwest::Client, provider: &Provider, key: &str, model: &str) -> Option<u64> {
    let id = format!("{}/{model}", provider.id);
    let known = || SIZES.lock().unwrap().get(&id).copied();
    if known().is_none() {
        tokio::time::timeout(Duration::from_secs(8), list_models(client, provider, key)).await.ok()?.ok()?;
        SIZES.lock().unwrap().entry(id.clone()).or_insert(0);
    }
    known().filter(|n| *n > 0)
}

pub fn parse_model_list(raw: &[u8], provider: &Provider) -> Result<Vec<OfferedModel>, UpstreamError> {
    let data: Value = serde_json::from_slice(raw).map_err(|_| {
        UpstreamError::new(502, format!("{} sent a model list that is not JSON.", provider.name), "upstream_bad_response", "api_error")
    })?;
    let entries = match &data {
        Value::Array(items) => items.as_slice(),
        Value::Object(_) => data
            .get("data")
            .or_else(|| data.get("models"))
            .and_then(Value::as_array)
            .map(|a| a.as_slice())
            .unwrap_or(&[]),
        _ => &[],
    };
    let mut models: std::collections::BTreeMap<String, OfferedModel> = std::collections::BTreeMap::new();
    for entry in entries {
        let id = match entry {
            Value::String(id) => Some(id.as_str()),
            Value::Object(_) => entry.get("id").or_else(|| entry.get("name")).and_then(Value::as_str),
            _ => None,
        };
        let Some(id) = id.filter(|id| !id.is_empty()) else { continue };
        let Some(mut model) = catalog::describe(provider, id, entry) else { continue };
        if let Some(size) = reads(entry) {
            SIZES.lock().unwrap().insert(format!("{}/{id}", provider.id), size);
        }
        model.free = is_free(entry) || models.get(id).is_some_and(|m| m.free);
        models.insert(id.to_string(), model);
    }
    let mut models: Vec<OfferedModel> = models.into_values().collect();
    catalog::recommend(provider, &mut models);
    Ok(models)
}

/// Ollama's own list says what a model can do; the OpenAI-compatible one has only names.
fn ollama_list(provider: &Provider) -> Option<String> {
    let root = provider.base_url.strip_suffix("/v1")?;
    matches!(provider.preset.as_str(), "ollama-local" | "ollama-network").then(|| format!("{root}/api/tags"))
}

fn models_url(provider: &Provider) -> String {
    match provider.preset.as_str() {
        // Without this it lists only the models that write text.
        "openrouter" => upstream_url(provider, "models?output_modalities=all"),
        "cohere" => format!("{}/v1/models?page_size=1000", cohere_root(provider)),
        "venice" => upstream_url(provider, "models?type=all"),
        _ => upstream_url(provider, "models"),
    }
}

/// Cohere's rerank and model list are not under its OpenAI-compatible address.
pub fn cohere_root(provider: &Provider) -> &str {
    provider.base_url.trim_end_matches("/compatibility/v1")
}

/// OpenRouter and Venice show their model list to anyone, so a wrong key must be found another way. The TikTok
/// voices have no list to ask for: one word tells whether the service is still there.
pub async fn check_key(client: &reqwest::Client, provider: &Provider, key: &str) -> Result<(), UpstreamError> {
    if provider.adapter() == "tiktok" {
        return crate::tiktok::speech(client, provider, "Hello", "en_us_001").await.map(drop);
    }
    let path = match provider.preset.as_str() {
        "openrouter" => "key",
        "venice" => "api_keys/rate_limits",
        _ => return Ok(()),
    };
    let request = client.get(upstream_url(provider, path)).headers(auth_headers(provider, key)).timeout(Duration::from_secs(30));
    let response = send_retry(request).await.map_err(|e| connection_error(provider, &e))?;
    match response.status().as_u16() {
        status @ (401 | 403) => Err(map_status(provider, status, b"", &[])),
        _ => Ok(()),
    }
}

/// The models the provider offers (ids without the prefix), sorted.
pub async fn list_models(client: &reqwest::Client, provider: &Provider, key: &str) -> Result<Vec<OfferedModel>, UpstreamError> {
    if key.is_empty() && !provider.key_optional() {
        return Err(UpstreamError::missing_key(provider));
    }
    if provider.adapter() == "elevenlabs" {
        return crate::elevenlabs::list_models(client, provider, key).await;
    }
    if provider.adapter() == "tiktok" {
        return Ok(crate::tiktok::models());
    }
    if provider.adapter() == "edge" {
        return Ok(crate::edge::models());
    }
    if provider.adapter() == "speech" {
        return Ok(crate::speech::models(&provider.preset));
    }
    if provider.adapter() == "comfyui" {
        return crate::comfy::list_models(client, provider).await;
    }
    let ask = |url: String| send_retry(client.get(url).headers(auth_headers(provider, key)).timeout(Duration::from_secs(30)));
    let mut response = ask(ollama_list(provider).unwrap_or_else(|| models_url(provider))).await.map_err(|e| connection_error(provider, &e))?;
    // Something in between may let only /v1 through.
    if ollama_list(provider).is_some() && !response.status().is_success() {
        response = ask(models_url(provider)).await.map_err(|e| connection_error(provider, &e))?;
    }
    let status = response.status().as_u16();
    let raw = read_limited(response, MAX_MODELS_BODY).await.map_err(|e| connection_error(provider, &e))?;
    if status != 200 {
        let keys = vec![key.to_string()];
        return Err(map_status(provider, status, &raw[..raw.len().min(MAX_ERROR_BODY)], &keys));
    }
    let mut models = parse_model_list(&raw, provider)?;
    models.retain(|m| !m.id.starts_with(crate::control::SIZED));
    Ok(models)
}

/// The models apps may use: exactly the ticked ones (the provider's list only adds the
/// "free" mark, and when it cannot be asked the ticks alone still work). Nothing ticked: nothing
/// is given, except a provider saved before 0.3.1, whose models are all chat until migrated.
pub async fn provider_models(client: &reqwest::Client, provider: &Provider, key: &str) -> Result<Vec<GivenModel>, UpstreamError> {
    if provider.models.is_empty() {
        if !provider.legacy_all_chat {
            return Ok(Vec::new());
        }
        let offered = list_models(client, provider, key).await?;
        return Ok(offered.into_iter().map(|m| GivenModel { id: m.id, free: m.free, services: vec!["chat".into()] }).collect());
    }
    let offered = list_models(client, provider, key).await.unwrap_or_default();
    let mut ticked: Vec<_> = provider.models.iter().filter(|m| !m.services.is_empty()).cloned().collect();
    ticked.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(ticked
        .into_iter()
        .map(|entry| GivenModel {
            free: offered.iter().any(|m| m.id == entry.id && m.free) || entry.id.ends_with(":free"),
            id: entry.id,
            services: entry.services,
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn provider(preset: &str) -> Provider {
        Provider {
            id: "p".into(),
            name: "P".into(),
            base_url: "https://p.example/v1".into(),
            kind: "llm".into(),
            preset: preset.into(),
            ..Default::default()
        }
    }

    #[test]
    fn a_list_says_how_much_a_model_reads() {
        let of = |v: Value| reads(&v);
        assert_eq!(of(json!({"context_length": 1000000, "model_spec": {"availableContextTokens": 5000}})), Some(1000000));
        assert_eq!(of(json!({"model_spec": {"availableContextTokens": 128000}})), Some(128000));
        assert_eq!((of(json!({"context_window": 131072})), of(json!({"id": "x"})), of(json!({"context_length": 0}))), (Some(131072), None, None));
    }

    #[test]
    fn tries_again_only_when_nothing_ran() {
        assert_eq!(retry_wait(0, Some(429), None), Some(Duration::from_secs(1)));
        assert_eq!(retry_wait(1, Some(503), None), Some(Duration::from_secs(2)));
        assert_eq!(retry_wait(2, Some(429), None), None);
        assert_eq!(retry_wait(0, Some(429), Some("3")), Some(Duration::from_secs(3)));
        assert_eq!(retry_wait(0, Some(429), Some("60")), None);
        for status in [200, 400, 401, 500, 502, 504] {
            assert_eq!(retry_wait(0, Some(status), None), None, "{status}");
        }
        assert_eq!(retry_wait(0, None, None), Some(Duration::from_millis(500)));
        assert_eq!(retry_wait(1, None, None), None);
    }

    #[test]
    fn free_only_when_the_provider_says_so() {
        assert!(is_free(&json!({"id": "x:free"})));
        assert!(is_free(&json!({"id": "x", "pricing": {"prompt": "0", "completion": "0"}})));
        assert!(!is_free(&json!({"id": "x", "pricing": {"prompt": "0", "completion": "0.1"}})));
        assert!(!is_free(&json!({"id": "x"})));
    }

    #[test]
    fn auth_errors_never_quote_the_upstream_text() {
        let raw = br#"{"error": {"message": "bad key sk-abcdefghijklmnop"}}"#;
        let error = map_status(&provider("custom"), 401, raw, &[]);
        assert_eq!(error.code, "invalid_api_key");
        assert!(!error.message.contains("sk-"));
        let error = map_status(&provider("custom"), 400, raw, &[]);
        assert!(error.message.contains("[redacted]") && !error.message.contains("sk-abc"));
        assert_eq!(map_status(&provider("custom"), 503, b"", &[]).status, 502);
    }

    #[test]
    fn no_key_no_auth_header_and_anthropic_gets_its_own() {
        assert!(auth_headers(&provider("custom"), "").get("authorization").is_none());
        let headers = auth_headers(&provider("anthropic"), "sk-ant-123456789");
        assert_eq!(headers.get("x-api-key").unwrap(), "sk-ant-123456789");
        assert_eq!(headers.get("anthropic-version").unwrap(), "2023-06-01");
        assert!(headers.get("authorization").unwrap().is_sensitive());
    }

    #[test]
    fn model_lists_in_every_shape() {
        let p = provider("custom");
        let list = parse_model_list(br#"{"data": [{"id": "b"}, {"id": "a:free"}, "c", {"id": "b"}]}"#, &p).unwrap();
        assert_eq!(list.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(), vec!["a:free", "b", "c"]);
        assert!(list[0].free);
        assert!(parse_model_list(b"nope", &p).is_err());
    }
}
