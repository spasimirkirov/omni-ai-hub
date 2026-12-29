//! Videos take minutes: a request starts a job, and the program asks for it until it is done.
//! usage.db remembers which provider has the job and which app started it, also after a restart.

use axum::body::{Body, Bytes};
use axum::extract::{Path, State};
use axum::http::{header, HeaderMap};
use axum::response::{IntoResponse, Response};
use axum::{Extension, Json};
use base64::Engine;
use reqwest::Url;
use serde_json::{json, Value};

use crate::calls::Call;
use crate::relay::mark;
use crate::routing::{find, try_targets, Need};
use crate::server::{error_answer, parse_object, Caller, Shared};
use crate::upstream::{
    auth_headers, connection_error, map_status, read_limited, send_retry, upstream_url, UpstreamError, MAX_ERROR_BODY, TOTAL_TIMEOUT,
};
use crate::usage::{Job, Usage};
use crate::config::Provider;

const MAX_ANSWER: usize = 1024 * 1024;

fn no_store(detail: Option<String>) -> UpstreamError {
    if let Some(detail) = detail {
        crate::warn!("Video jobs: {detail}");
    }
    UpstreamError::new(503, "The list of video jobs cannot be used right now.", "storage_unavailable", "api_error")
}

/// The address the provider gave for the job, only when it is the provider's own (the key goes there).
fn poll_url(provider: &Provider, given: Option<&str>, upstream_id: &str) -> String {
    let own = || upstream_url(provider, &format!("videos/{}", url::form_urlencoded::byte_serialize(upstream_id.as_bytes()).collect::<String>()));
    let same_site = |given: &str| {
        let (given, base) = (Url::parse(given).ok()?, Url::parse(&provider.base_url).ok()?);
        let (host, own) = (given.host_str()?, base.host_str()?);
        let ports = given.port_or_known_default() == base.port_or_known_default();
        (given.scheme() == base.scheme() && ports && (host == own || host.ends_with(&format!(".{own}")))).then_some(())
    };
    match given {
        Some(url) if same_site(url).is_some() => url.trim_end_matches('/').to_string(),
        _ => own(),
    }
}

fn view(job: &Job, data: &Value) -> Value {
    let mut out = json!({"id": job.id, "object": "video", "model": job.model, "status": data.get("status").and_then(Value::as_str).unwrap_or("pending")});
    for field in ["progress", "error", "usage", "created_at"] {
        if let Some(value) = data.get(field).filter(|v| !v.is_null()) {
            out[field] = value.clone();
        }
    }
    out
}

pub async fn create(State(state): State<Shared>, Extension(caller): Extension<Caller>, raw: Bytes) -> Response {
    let need = Need { service: "video", ..Default::default() };
    let (body, route) = match parse_object(&raw)
        .and_then(|body| find(&state, &caller, body.get("model").and_then(Value::as_str), need).map(|route| (body, route)))
    {
        Ok(found) => found,
        Err(error) => return error_answer(&error),
    };
    let Some(usage) = &state.usage else { return error_answer(&no_store(None)) };
    let mut call = Call::new(&state, &caller, "video", route.alias.clone());
    let (state_ref, body) = (&state, &body);
    let result = try_targets(&state, &route, &mut call, |target| async move {
        let provider = &target.provider;
        let mut body = body.clone();
        body.insert("model".into(), json!(target.model));
        let request = state_ref.client.post(upstream_url(provider, "videos")).headers(auth_headers(provider, &target.key)).json(&body);
        let response = send_retry(request.timeout(TOTAL_TIMEOUT)).await.map_err(|e| connection_error(provider, &e))?;
        let status = response.status().as_u16();
        let raw = read_limited(response, MAX_ANSWER).await.map_err(|e| connection_error(provider, &e))?;
        if !(200..300).contains(&status) {
            return Err(map_status(provider, status, &raw[..raw.len().min(MAX_ERROR_BODY)], &state_ref.store.all_keys()));
        }
        let data: Value = serde_json::from_slice(&raw).unwrap_or(Value::Null);
        let Some(upstream_id) = data.get("id").and_then(Value::as_str).filter(|id| !id.is_empty()) else {
            return Err(UpstreamError::bad_answer(format!("{} did not start the video.", provider.name)));
        };
        let poll = poll_url(provider, data.get("polling_url").and_then(Value::as_str), upstream_id);
        Ok((provider.id.clone(), target.id(), upstream_id.to_string(), poll, data))
    })
    .await;
    let (provider, model, upstream_id, poll_url, data) = match result {
        Ok(found) => found,
        Err(error) => return error_answer(&error),
    };
    let id = format!("vid_{}", base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(rand::random::<[u8; 18]>()));
    let job = Job { id: id.clone(), app: caller.id.clone(), provider, upstream_id, poll_url, model };
    call.row.job = Some(id);
    call.units(1, "videos");
    if let Err(error) = usage.save_job(&job) {
        return error_answer(&no_store(Some(error)));
    }
    let mut headers = HeaderMap::new();
    mark(&mut headers, &call);
    (headers, Json(view(&job, &data))).into_response()
}

/// The job, if this app started it, and its provider.
fn job_of(state: &Shared, caller: &Caller, id: &str) -> Result<(Job, Provider, String), UpstreamError> {
    let missing = || UpstreamError::new(404, "There is no such video.", "video_not_found", "invalid_request_error");
    let usage: &Usage = state.usage.as_ref().ok_or_else(|| no_store(None))?;
    let mut job = usage.job(id, &caller.id).map_err(|e| no_store(Some(e)))?.ok_or_else(missing)?;
    let provider = state.store.provider(&job.provider).ok_or_else(missing)?;
    let key = state.store.key(&provider.id);
    // The provider may have another address or key by now: its key goes only where it lives today.
    job.poll_url = poll_url(&provider, Some(&job.poll_url), &job.upstream_id);
    if !key.is_empty() && provider.is_http_remote() && !provider.allow_key_over_http {
        let message = format!("{} uses plain http to another computer, so its key is not sent.", provider.name);
        return Err(UpstreamError::new(403, message, "insecure_key", "permission_error"));
    }
    Ok((job, provider, key))
}

pub async fn status(State(state): State<Shared>, Extension(caller): Extension<Caller>, Path(id): Path<String>) -> Response {
    let (job, provider, key) = match job_of(&state, &caller, &id) {
        Ok(found) => found,
        Err(error) => return error_answer(&error),
    };
    let answer = async {
        let request = state.client.get(&job.poll_url).headers(auth_headers(&provider, &key));
        let response = send_retry(request.timeout(std::time::Duration::from_secs(30))).await.map_err(|e| connection_error(&provider, &e))?;
        let status = response.status().as_u16();
        let raw = read_limited(response, MAX_ANSWER).await.map_err(|e| connection_error(&provider, &e))?;
        if status != 200 {
            return Err(map_status(&provider, status, &raw[..raw.len().min(MAX_ERROR_BODY)], &state.store.all_keys()));
        }
        serde_json::from_slice::<Value>(&raw)
            .map_err(|_| UpstreamError::bad_answer(format!("{} sent an answer that is not JSON.", provider.name)))
    }
    .await;
    match answer {
        Ok(data) => {
            let cost = data.pointer("/usage/cost").and_then(Value::as_f64).filter(|c| c.is_finite() && *c >= 0.0);
            if let (Some("completed"), Some(cost), Some(usage)) = (data["status"].as_str(), cost, &state.usage) {
                usage.settle(&job.id, (cost * 1e9).round() as i64);
            }
            Json(view(&job, &data)).into_response()
        }
        Err(error) => error_answer(&error),
    }
}

pub async fn content(State(state): State<Shared>, Extension(caller): Extension<Caller>, Path(id): Path<String>) -> Response {
    let (job, provider, key) = match job_of(&state, &caller, &id) {
        Ok(found) => found,
        Err(error) => return error_answer(&error),
    };
    let request = state.client.get(format!("{}/content", job.poll_url)).headers(auth_headers(&provider, &key));
    let response = match send_retry(request).await {
        Ok(response) => response,
        Err(error) => return error_answer(&connection_error(&provider, &error)),
    };
    let status = response.status().as_u16();
    if status != 200 {
        let raw = read_limited(response, MAX_ERROR_BODY).await.unwrap_or_default();
        return error_answer(&map_status(&provider, status, &raw, &state.store.all_keys()));
    }
    let mut headers = HeaderMap::new();
    for name in [header::CONTENT_TYPE, header::CONTENT_LENGTH] {
        if let Some(value) = response.headers().get(&name) {
            headers.insert(name, value.clone());
        }
    }
    (headers, Body::from_stream(response.bytes_stream())).into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_key_goes_only_to_the_providers_own_address() {
        let p = Provider { base_url: "https://openrouter.ai/api/v1".into(), ..Default::default() };
        let own = "https://openrouter.ai/api/v1/videos/a%2Fb";
        assert_eq!(poll_url(&p, None, "a/b"), own);
        for bad in ["https://evil.ai/x", "https://openrouter.ai.evil.ai/x", "http://openrouter.ai/x", "https://openrouter.ai:444/x", "nope"] {
            assert_eq!(poll_url(&p, Some(bad), "a/b"), own, "{bad}");
        }
        assert_eq!(poll_url(&p, Some("https://eu.openrouter.ai/api/v1/videos/1"), "1"), "https://eu.openrouter.ai/api/v1/videos/1");
    }
}
