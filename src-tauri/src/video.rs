//! Videos take minutes: a request starts a job, and the program asks for it until it is done.
//! usage.db remembers which provider has the job and which app started it, also after a restart.

use std::future::Future;
use std::sync::{Arc, Mutex};

use axum::body::{Body, Bytes};
use axum::extract::{Path, State};
use axum::http::{header, HeaderMap};
use axum::response::{IntoResponse, Response};
use axum::{Extension, Json};
use base64::Engine;
use reqwest::Url;
use serde_json::{json, Map, Value};

use crate::calls::Call;
use crate::comfy_recipes::{Wish, FPS};
use crate::relay::mark;
use crate::routing::{find, try_targets, Need};
use crate::server::{error_answer, parse_object, Caller, Shared};
use crate::upstream::{
    auth_headers, connection_error, map_status, read_limited, send_retry, upstream_url, Failover, UpstreamError, MAX_ERROR_BODY, TOTAL_TIMEOUT,
};
use crate::usage::{Job, Usage};
use crate::config::Provider;

const MAX_ANSWER: usize = 1024 * 1024;

/// Videos made on this computer. They stay in the memory until ten newer ones are there.
#[derive(Default)]
pub struct Films(Mutex<Vec<Film>>);

struct Film {
    id: String,
    task: tokio::task::AbortHandle,
    here: Option<crate::doings::Here>,
    state: Arc<Mutex<FilmState>>,
}

enum FilmState {
    Working,
    Ready(Vec<u8>),
    Failed(String),
}

const KEPT: usize = 10;

fn is_here(provider: &Provider) -> bool {
    provider.adapter() == "comfyui"
}

impl Films {
    fn start<F: Future<Output = Result<String, UpstreamError>> + Send + 'static>(&self, work: F) -> Result<String, UpstreamError> {
        let mut films = self.0.lock().unwrap();
        while films.len() >= KEPT {
            let Some(old) = films.iter().position(|f| !matches!(*f.state.lock().unwrap(), FilmState::Working)) else {
                return Err(UpstreamError::new(429, "Ten videos are already waiting on this computer.", "rate_limited", "rate_limit_error").failover(Failover::Safe));
            };
            films.remove(old);
        }
        let id = format!("{:032x}", rand::random::<u128>());
        let state = Arc::new(Mutex::new(FilmState::Working));
        let shared = state.clone();
        let here = crate::doings::here();
        let step = here.clone().map(|h| h.longer());
        let task = tokio::spawn(async move {
            let made = match &step {
                Some(step) => step.here().run(work).await.unwrap_or_else(|| Err(UpstreamError::stopped())),
                None => work.await,
            };
            let stopped = made.as_ref().is_err_and(|e| e.code == crate::upstream::STOPPED);
            let made = made.and_then(|b64| base64::engine::general_purpose::STANDARD.decode(b64).map_err(|_| UpstreamError::bad_answer("The video could not be read.".into())));
            match step {
                Some(step) if stopped => step.stopped(),
                Some(step) => step.end(made.is_ok()),
                None => {}
            }
            *shared.lock().unwrap() = made.map_or_else(|e| FilmState::Failed(e.message), FilmState::Ready);
        });
        films.push(Film { id: id.clone(), task: task.abort_handle(), here, state });
        Ok(id)
    }

    fn view(&self, id: &str) -> Value {
        let films = self.0.lock().unwrap();
        let Some(film) = films.iter().find(|f| f.id == id) else { return json!({"status": "expired", "error": "The video is not in the memory any more. Make it again."}) };
        let state = film.state.lock().unwrap();
        match &*state {
            FilmState::Working => {
                let mut said = json!({"status": "in_progress"});
                if let Some(now) = film.here.as_ref().and_then(|h| h.progress()) {
                    // A number, as OpenAI gives it; the rest beside it.
                    said["progress"] = json!(now.percent);
                    said["progress_details"] = json!(now);
                }
                said
            }
            FilmState::Ready(_) => json!({"status": "completed", "usage": {"cost": 0}}),
            FilmState::Failed(why) => json!({"status": "failed", "error": why}),
        }
    }

    fn content(&self, id: &str) -> Option<Vec<u8>> {
        let films = self.0.lock().unwrap();
        let state = films.iter().find(|f| f.id == id)?.state.lock().unwrap();
        if let FilmState::Ready(raw) = &*state { Some(raw.clone()) } else { None }
    }

    /// Ending the task takes the work back from the engine too.
    fn cancel(&self, id: &str) {
        if let Some(film) = self.0.lock().unwrap().iter().find(|f| f.id == id) {
            let mut state = film.state.lock().unwrap();
            if matches!(*state, FilmState::Working) {
                film.task.abort();
                *state = FilmState::Failed("It was stopped.".into());
            }
        }
    }
}

/// `size` as "1280x704", else the shape of the first picture; `quick` = a small one of two seconds; `seconds` (or `duration`), `image` = the first picture as a data: address, or `images` = all that a workflow needs, in order; seed, steps, cfg, negative_prompt.
fn wish_of(model: &str, body: &Map<String, Value>) -> Result<(Wish, Vec<Vec<u8>>), UpstreamError> {
    let wrong = |message: &str| UpstreamError::new(400, message, "invalid_request", "invalid_request_error");
    let prompt = body.get("prompt").and_then(Value::as_str).map(str::trim).filter(|p| !p.is_empty()).ok_or_else(|| wrong("'prompt' is missing"))?;
    let number = |name: &str| body.get(name).and_then(|v| v.as_f64().or_else(|| v.as_str()?.parse().ok()));
    let quick = body.get("quick").and_then(Value::as_bool).unwrap_or(false);
    let seconds = number("seconds").or_else(|| number("duration")).unwrap_or(if quick { 2.0 } else { 3.0 }).clamp(1.0, 10.0);
    let given = given(body);
    if given.len() > 10 {
        return Err(wrong("Ten pictures at most."));
    }
    let pictures = given.into_iter().map(|image| {
        let text = image.as_str().or_else(|| image["image_url"].as_str()).unwrap_or("");
        let raw = text.split_once(";base64,").map_or(text, |(_, raw)| raw);
        base64::engine::general_purpose::STANDARD.decode(raw).ok().filter(|r| !r.is_empty()).ok_or_else(|| wrong("A picture must be a data: address, in 'image' or 'images'"))
    }).collect::<Result<Vec<Vec<u8>>, _>>()?;
    let like = pictures.first().and_then(|p| picture_size(p));
    let (wide, high) = if quick { (640, 384) } else if crate::comfy_recipes::made_for(model, "").is_some_and(|b| b.small) { (832, 480) } else { (1280, 704) };
    let size = body.get("size").and_then(Value::as_str).map_or_else(|| { let (w, h) = crate::comfy_recipes::like_size(like.unwrap_or((wide, high)), wide * high); format!("{w}x{h}") }, String::from);
    let mut wish = crate::media::wishes(prompt, 1, Some(&size), body).remove(0);
    let side = |n: u32| (n.clamp(256, 1280) + 16) / 32 * 32;
    (wish.width, wish.height) = (side(wish.width), side(wish.height));
    // The model works in steps of four pictures.
    wish.frames = (seconds * f64::from(FPS) / 4.0).round() as u32 * 4 + 1;
    wish.loose = !quick && !body.contains_key("size");
    wish.fps = number("fps").map(|f| f.clamp(4.0, 60.0).round() as u32);
    Ok((wish, pictures))
}

/// Read from the first bytes of a PNG, a JPEG or a WebP.
fn picture_size(raw: &[u8]) -> Option<(u32, u32)> {
    let big = |at: usize, n: usize| raw.get(at..at + n).map(|b| b.iter().fold(0u32, |all, b| all << 8 | u32::from(*b)));
    let little = |at: usize, n: usize| raw.get(at..at + n).map(|b| b.iter().rev().fold(0u32, |all, b| all << 8 | u32::from(*b)));
    let found = if raw.starts_with(b"\x89PNG") {
        (big(16, 4)?, big(20, 4)?)
    } else if raw.starts_with(b"RIFF") {
        match raw.get(12..16)? {
            b"VP8X" => (little(24, 3)? + 1, little(27, 3)? + 1),
            b"VP8L" => { let bits = little(21, 4)?; ((bits & 0x3fff) + 1, (bits >> 14 & 0x3fff) + 1) }
            _ => (little(26, 2)? & 0x3fff, little(28, 2)? & 0x3fff),
        }
    } else if raw.starts_with(&[0xff, 0xd8]) {
        let mut at = 2;
        loop {
            let mark = big(at, 2)?;
            // Where the picture itself is described; c4, c8 and cc are something else.
            if (0xffc0..=0xffcf).contains(&mark) && !matches!(mark, 0xffc4 | 0xffc8 | 0xffcc) {
                break (big(at + 7, 2)?, big(at + 5, 2)?);
            }
            at += if mark == 0xffff { 1 } else { 2 + big(at + 2, 2)?.max(2) as usize };
        }
    } else {
        return None;
    };
    (found.0 > 0 && found.1 > 0).then_some(found)
}

/// The pictures a video is made from.
fn given(body: &Map<String, Value>) -> Vec<Value> {
    match (body.get("images").and_then(Value::as_array), body.get("image").filter(|i| !i.is_null())) {
        (Some(many), _) if !many.is_empty() => many.clone(),
        (_, Some(one)) => vec![one.clone()],
        _ => vec![],
    }
}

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
    for field in ["progress", "progress_details", "error", "usage", "created_at", "seed"] {
        if let Some(value) = data.get(field).filter(|v| !v.is_null()) {
            out[field] = value.clone();
        }
    }
    out
}

pub async fn create(State(state): State<Shared>, Extension(caller): Extension<Caller>, raw: Bytes) -> Response {
    let need = Need { service: "video", ..Default::default() };
    let (body, route) = match parse_object(&raw)
        .and_then(|mut body| {
            crate::remembered::fill(caller.app(), "video", &mut body);
            find(&state, &caller, body.get("model").and_then(Value::as_str), need).map(|route| (body, route))
        })
    {
        Ok(found) => found,
        Err(error) => return error_answer(&error),
    };
    let Some(usage) = &state.usage else { return error_answer(&no_store(None)) };
    let mut body = body;
    // A picture made here before, by its name.
    for image in body.iter_mut().filter(|(name, _)| *name == "image" || *name == "images").flat_map(|(_, v)| match v { Value::Array(many) => many.iter_mut().collect(), one => vec![one] }) {
        match crate::improve::named(&state, &caller, image) {
            Some(Ok(raw)) => *image = json!(format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(raw))),
            Some(Err(error)) => return error_answer(&error),
            None => {}
        }
    }
    let from_picture = !given(&body).is_empty();
    let better = crate::improve::on_the_way(&state, &caller, &mut body, route.targets.first(), if from_picture { crate::improve::Purpose::VideoFromPicture } else { crate::improve::Purpose::Video }).await;
    body.remove("improve");
    if let Some(better) = &better {
        body.insert("prompt".into(), json!(better));
    }
    let mut call = Call::new(&state, &caller, "video", route.alias.clone());
    let (state_ref, body) = (&state, &body);
    let result = try_targets(&state, &route, &mut call, |target| async move {
        let provider = &target.provider;
        if is_here(provider) {
            let (wish, first) = wish_of(&target.model, body)?;
            let (state, target) = (state_ref.clone(), target.clone());
            let (name, model, seed) = (provider.id.clone(), target.id(), wish.seed);
            let id = state_ref.films.start(async move { crate::media::film(&state, &target, wish, &first).await })?;
            return Ok((name, model, id, String::new(), json!({"status": "queued", "seed": seed})));
        }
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
    // A film that is made here is its own task until it is ready.
    if poll_url.is_empty() {
        call.goes_on();
    }
    let id = format!("vid_{}", base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(rand::random::<[u8; 18]>()));
    let job = Job { id: id.clone(), app: caller.id.clone(), provider, upstream_id, poll_url, model };
    call.row.job = Some(id);
    call.units(1, "videos");
    if let Err(error) = usage.save_job(&job) {
        return error_answer(&no_store(Some(error)));
    }
    let mut headers = HeaderMap::new();
    mark(&mut headers, &call);
    let mut said = view(&job, &data);
    if let Some(better) = better {
        said["revised_prompt"] = json!(better);
    }
    (headers, Json(said)).into_response()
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
        if is_here(&provider) {
            return Ok(state.films.view(&job.upstream_id));
        }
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

/// Only what is made on this computer can be stopped: a provider goes on, and is paid.
pub async fn cancel(State(state): State<Shared>, Extension(caller): Extension<Caller>, Path(id): Path<String>) -> Response {
    match job_of(&state, &caller, &id) {
        Ok((job, provider, _)) if is_here(&provider) => {
            state.films.cancel(&job.upstream_id);
            Json(view(&job, &state.films.view(&job.upstream_id))).into_response()
        }
        Ok(_) => error_answer(&UpstreamError::new(400, "A video at an online provider cannot be stopped.", "unsupported_parameter", "invalid_request_error")),
        Err(error) => error_answer(&error),
    }
}

pub async fn content(State(state): State<Shared>, Extension(caller): Extension<Caller>, Path(id): Path<String>) -> Response {
    let (job, provider, key) = match job_of(&state, &caller, &id) {
        Ok(found) => found,
        Err(error) => return error_answer(&error),
    };
    if is_here(&provider) {
        let Some(raw) = state.films.content(&job.upstream_id) else {
            return error_answer(&UpstreamError::new(404, "This video is not ready, or not in the memory any more.", "video_not_found", "invalid_request_error"));
        };
        let kind = if raw.starts_with(&[0x1a, 0x45, 0xdf, 0xa3]) { "video/webm" } else { "video/mp4" };
        return ([(header::CONTENT_TYPE, kind)], raw).into_response();
    }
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
    fn a_wish_for_a_video_is_read_in_the_ways_programs_write_it() {
        let of = |v: Value| wish_of("wan", v.as_object().unwrap());
        let (wish, first) = of(json!({"prompt": "a cat", "seconds": "4", "size": "1000x700", "image": "data:image/png;base64,aGk="})).ok().unwrap();
        assert_eq!((wish.frames, wish.width, wish.height, first), (97, 992, 704, vec![b"hi".to_vec()]));
        assert_eq!(of(json!({"prompt": "a cat", "duration": 500})).ok().unwrap().0.frames, 241);
        assert_eq!(of(json!({"prompt": "a", "images": ["data:image/png;base64,aGk=", {"image_url": "data:image/png;base64,aG8="}]})).ok().unwrap().1, [b"hi", b"ho"]);
        // A small one of two seconds, standing like its picture; a chosen size is kept.
        let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
        png.extend([0, 0, 3, 0, 0, 0, 4, 0]);
        let png = format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(&png));
        let quick = of(json!({"prompt": "she waves", "quick": true, "image": png})).ok().unwrap().0;
        assert_eq!((quick.width, quick.height, quick.frames, quick.loose), (416, 576, 49, false));
        let usual = wish_of("wan2.2_i2v_high_noise_14B", json!({"prompt": "she waves", "image": png, "fps": 24}).as_object().unwrap()).ok().unwrap().0;
        assert_eq!((usual.width, usual.height, usual.fps, usual.loose), (544, 736, Some(24), true));
        assert_eq!(picture_size(&[0xff, 0xd8, 0xff, 0xe0, 0, 4, 1, 1, 0xff, 0xc0, 0, 17, 8, 2, 88, 3, 32]), Some((800, 600)));
        assert_eq!(picture_size(b"nothing"), None);
        assert!(of(json!({"prompt": " "})).is_err() && of(json!({"prompt": "a", "image": "https://a.b/c.png"})).is_err());
    }

    #[tokio::test]
    async fn a_video_made_here_is_kept_failed_or_stopped() {
        let films = Films::default();
        let good = films.start(async { Ok("aGk=".into()) }).ok().unwrap();
        let bad = films.start(async { Err(UpstreamError::bad_answer("no room".into())) }).ok().unwrap();
        let long = films.start(std::future::pending()).ok().unwrap();
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        assert_eq!((films.view(&good)["status"].as_str(), films.content(&good)), (Some("completed"), Some(b"hi".to_vec())));
        assert_eq!((films.view(&bad)["status"].as_str(), films.view(&bad)["error"].as_str()), (Some("failed"), Some("no room")));
        assert_eq!(films.view(&long)["status"], "in_progress");
        films.cancel(&long);
        assert_eq!(films.view(&long)["error"], "It was stopped.");
        let waiting: Vec<_> = (0..KEPT).map(|_| films.start(std::future::pending()).ok().unwrap()).collect();
        assert_eq!(films.view(&good)["status"], "expired");
        assert!(films.start(std::future::pending()).is_err(), "only so many wait");
        waiting.iter().for_each(|w| films.cancel(w));
    }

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
