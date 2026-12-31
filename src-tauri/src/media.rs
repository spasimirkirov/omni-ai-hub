//! Pictures, voices and speech recognition: each provider's answer is brought to one shape.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use axum::body::Bytes;
use axum::extract::{FromRequest, Multipart, Path, Query, Request, State};
use axum::http::{header, HeaderMap, HeaderName};
use axum::response::{IntoResponse, Response};
use axum::{Extension, Json};
use base64::Engine;
use serde_json::{json, Map, Value};

use crate::calls::Call;
use crate::config::Provider;
use crate::elevenlabs;
use crate::improve::{self, Purpose};
use crate::tiktok;
use crate::relay::mark;
use crate::remembered::{self, Chosen};
use crate::sound::Sound;
use crate::routing::{find, or_spare, split_model, try_targets, Need, Target};
use crate::server::{bad_request, error_answer, parse_object, purpose_for, AppState, Caller, Shared, PURPOSE_HEADER};
use crate::upstream::{
    auth_headers, connection_error, map_status, read_limited, send_retry, upstream_url, UpstreamError, MAX_ERROR_BODY,
};
use crate::usage::Tokens;

const IMAGES_TIMEOUT: Duration = Duration::from_secs(180);
const SPEECH_TIMEOUT: Duration = Duration::from_secs(120);
const TRANSCRIBE_TIMEOUT: Duration = Duration::from_secs(90);
/// The longest recording to transcribe (OpenAI's own limit is 25 MB).
pub const MAX_TRANSCRIBE_BYTES: usize = 25 * 1024 * 1024;
const MAX_IMAGE_BYTES: usize = 40 * 1024 * 1024;
const MAX_AUDIO_BYTES: usize = 64 * 1024 * 1024;

fn need(service: &'static str) -> Need {
    Need { service, ..Default::default() }
}

/// The body of a good answer, or the provider's error in our words.
async fn read_ok(state: &AppState, provider: &Provider, response: reqwest::Response, limit: usize) -> Result<Bytes, UpstreamError> {
    let status = response.status().as_u16();
    let raw = read_limited(response, limit).await.map_err(|e| connection_error(provider, &e))?;
    if status != 200 {
        return Err(map_status(provider, status, &raw[..raw.len().min(MAX_ERROR_BODY)], &state.store.all_keys()));
    }
    Ok(raw)
}

fn parse_size(size: &str) -> (u32, u32) {
    size.to_lowercase()
        .split_once('x')
        .and_then(|(w, h)| Some((w.trim().parse().ok()?, h.trim().parse().ok()?)))
        .unwrap_or((1024, 1024))
}

/// A provider that answers with a picture address: fetch it (https only, no key) as base64.
async fn download_image(state: &AppState, provider: &Provider, url: &str) -> Result<String, UpstreamError> {
    if !url.starts_with("https://") {
        return Err(UpstreamError::bad_answer(format!("{} sent an image address that is not https.", provider.name)));
    }
    // The picture is made and paid for: whatever fails here, no other provider is asked for it.
    let failed = || UpstreamError::bad_answer(format!("Could not download the image from {}.", provider.name));
    let response = state.download.get(url).send().await.map_err(|_| failed())?;
    if response.status() != 200 {
        return Err(failed());
    }
    let raw = read_limited(response, MAX_IMAGE_BYTES).await.map_err(|_| failed())?;
    Ok(base64::engine::general_purpose::STANDARD.encode(raw))
}

/// Passed on as they are to providers that speak OpenAI's words for them.
const IMAGE_OPTIONS: [&str; 6] = ["quality", "background", "style", "output_format", "output_compression", "moderation"];

/// The request in the words of this provider: (path, body).
fn image_request(target: &Target, prompt: &str, n: u64, size: Option<&str>, asked: &Map<String, Value>) -> (&'static str, Value) {
    let style = target.provider.preset().map(|p| p.images_style);
    let mut body = json!({"model": target.model, "prompt": prompt, "n": n});
    if !matches!(style, Some("together" | "venice")) {
        for name in IMAGE_OPTIONS {
            if let Some(value) = asked.get(name) {
                body[name] = value.clone();
            }
        }
    }
    match style {
        Some("together") => {
            let (width, height) = parse_size(size.unwrap_or("1024x1024"));
            body["width"] = json!(width);
            body["height"] = json!(height);
            body["response_format"] = json!("base64");
            ("images/generations", body)
        }
        Some("venice") => {
            // One at a time, and it refuses what it does not know.
            let (width, height) = parse_size(size.unwrap_or("1024x1024"));
            let ratio = f64::from(width) / f64::from(height.max(1));
            let size = match () {
                _ if ratio > 1.6 => "1792x1024",
                _ if ratio > 1.2 => "1536x1024",
                _ if ratio < 0.625 => "1024x1792",
                _ if ratio < 0.83 => "1024x1536",
                _ => "1024x1024",
            };
            ("images/generations", json!({"model": target.model, "prompt": prompt, "size": size, "response_format": "b64_json"}))
        }
        Some("openrouter") => {
            // Not every model there takes a size in pixels: only what the program asked for.
            if let Some(size) = size {
                body["size"] = json!(size);
            }
            ("images", body)
        }
        _ => {
            body["size"] = json!(size.unwrap_or("1024x1024"));
            // gpt-image models always answer b64_json and refuse the parameter.
            if !target.model.to_lowercase().starts_with("gpt-image") {
                body["response_format"] = json!("b64_json");
            }
            ("images/generations", body)
        }
    }
}

pub async fn images(State(state): State<Shared>, Extension(caller): Extension<Caller>, raw: Bytes) -> Response {
    match parse_object(&raw) {
        Ok(body) => make_pictures(state, caller, body, vec![]).await,
        Err(error) => error_answer(&error),
    }
}

/// A picture inside a request: a data address or bare base64. Never an address to fetch: it could
/// lead into the home network.
fn picture_in(value: &Value) -> Result<Vec<u8>, UpstreamError> {
    let text = [&value["image_url"]["url"], &value["image_url"], &value["b64_json"], value].into_iter().find_map(Value::as_str);
    let text = text.ok_or_else(|| bad_request("A picture is missing.", "invalid_image"))?;
    let base64 = if text.starts_with("data:") { text.split_once(',').map_or("", |(_, b)| b) } else { text };
    let raw = base64::engine::general_purpose::STANDARD.decode(base64).ok().filter(|r| !r.is_empty());
    raw.ok_or_else(|| bad_request("Send the picture itself (base64 or a data: address), not a link to it.", "invalid_image"))
}

/// The form of OpenAI (image or image[], prompt, ...), or JSON with "images".
async fn edit_request(state: &AppState, caller: &Caller, request: Request) -> Result<(Map<String, Value>, Vec<Vec<u8>>), UpstreamError> {
    let kind = request.headers().get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).unwrap_or("").to_ascii_lowercase();
    let broken = || bad_request("The request could not be read, or it is too big.", "invalid_input");
    let (mut body, mut pictures) = (Map::new(), Vec::new());
    if kind.starts_with("multipart/form-data") {
        let mut form = Multipart::from_request(request, &()).await.map_err(|_| broken())?;
        while let Some(field) = form.next_field().await.map_err(|_| broken())? {
            let name = field.name().unwrap_or("").to_string();
            match name.trim_end_matches("[]") {
                "image" => pictures.push(field.bytes().await.map_err(|_| broken())?.to_vec()),
                "mask" => return Err(bad_request("A mask is not supported: say in words what to change.", "unsupported_parameter")),
                _ => {
                    let text = field.text().await.map_err(|_| broken())?;
                    let number = ["n", "seed", "steps", "cfg"].contains(&name.as_str()).then(|| serde_json::from_str::<Value>(&text).ok()).flatten();
                    body.insert(name, number.unwrap_or(Value::String(text)));
                }
            }
        }
    } else {
        body = parse_object(&Bytes::from_request(request, &()).await.map_err(|_| broken())?)?;
        let picture_of = |value: &Value| crate::improve::named(state, caller, value).unwrap_or_else(|| picture_in(value));
        for name in ["images", "image"] {
            match body.remove(name) {
                Some(Value::Array(list)) => pictures.extend(list.iter().map(picture_of).collect::<Result<Vec<_>, _>>()?),
                Some(one) => pictures.push(picture_of(&one)?),
                None => {}
            }
        }
    }
    if pictures.is_empty() || pictures.iter().any(Vec::is_empty) {
        return Err(bad_request("The picture to change is missing.", "invalid_image"));
    }
    if pictures.len() > 10 {
        return Err(bad_request("Ten pictures at most.", "invalid_image"));
    }
    Ok((body, pictures))
}

pub async fn edits(State(state): State<Shared>, Extension(caller): Extension<Caller>, request: Request) -> Response {
    match edit_request(&state, &caller, request).await {
        Ok((body, pictures)) => make_pictures(state, caller, body, pictures).await,
        Err(error) => error_answer(&error),
    }
}

/// OpenAI's form for changing pictures.
fn edit_form(model: &str, prompt: &str, n: u64, size: Option<&str>, asked: &Map<String, Value>, pictures: &[Vec<u8>]) -> reqwest::multipart::Form {
    let mut form = reqwest::multipart::Form::new().text("model", model.to_string()).text("prompt", prompt.to_string()).text("n", n.to_string());
    if let Some(size) = size {
        form = form.text("size", size.to_string());
    }
    for name in IMAGE_OPTIONS {
        if let Some(value) = asked.get(name) {
            form = form.text(name, value.as_str().map_or_else(|| value.to_string(), String::from));
        }
    }
    for (i, picture) in pictures.iter().enumerate() {
        let (kind, ending) = if picture.starts_with(b"\xff\xd8") { ("image/jpeg", "jpg") } else if picture.starts_with(b"RIFF") { ("image/webp", "webp") } else { ("image/png", "png") };
        let part = reqwest::multipart::Part::bytes(picture.clone()).file_name(format!("picture-{i}.{ending}")).mime_str(kind).expect("a known type");
        form = form.part(if pictures.len() > 1 { "image[]" } else { "image" }, part);
    }
    form
}

/// With the user's ComfyUI. Its own words beside OpenAI's: seed, steps, cfg, negative_prompt.
async fn with_comfy(state: &Shared, target: &Target, prompt: &str, n: u64, size: Option<&str>, asked: &Map<String, Value>, pictures: &[Vec<u8>]) -> Result<Vec<Value>, UpstreamError> {
    let comfy = comfy_ready(state, target).await?;
    let _card = crate::room::lend(state, &target.provider).await;
    let mut made = Vec::new();
    for wish in wishes(prompt, n, size, asked) {
        let seed = wish.seed;
        made.extend(comfy.make(&target.provider, &target.model, wish, pictures).await?.into_iter().map(|b64| json!({"b64_json": b64, "seed": seed})));
    }
    Ok(made)
}

/// A video made on this computer, as base64.
pub async fn film(state: &Shared, target: &Target, wish: crate::comfy_recipes::Wish, first: &[Vec<u8>]) -> Result<String, UpstreamError> {
    let comfy = comfy_ready(state, target).await?;
    let _card = crate::room::lend(state, &target.provider).await;
    let made = comfy.make(&target.provider, &target.model, wish, first).await?;
    made.into_iter().next().ok_or_else(|| UpstreamError::bad_answer("No video was made.".into()))
}

async fn comfy_ready<'a>(state: &'a AppState, target: &Target) -> Result<&'a crate::comfy::Comfy, UpstreamError> {
    let comfy = state.comfy.get().ok_or_else(|| {
        UpstreamError::new(503, "ComfyUI is used only while Omni AI Hub is open.", "comfyui_not_running", "api_error").failover(crate::upstream::Failover::Safe)
    })?;
    comfy.ready(&target.provider).await?;
    Ok(comfy)
}

/// One for each picture, with another seed.
pub fn wishes(prompt: &str, n: u64, size: Option<&str>, asked: &Map<String, Value>) -> Vec<crate::comfy_recipes::Wish> {
    let (width, height) = parse_size(size.unwrap_or("1024x1024"));
    let whole = |side: u32| side.clamp(256, 4096) / 16 * 16;
    let first = asked.get("seed").and_then(Value::as_u64).unwrap_or_else(|| rand::random::<u32>().into());
    (0..n).map(|i| crate::comfy_recipes::Wish {
            prompt: prompt.into(), negative: asked.get("negative_prompt").and_then(Value::as_str).map(String::from), width: whole(width), height: whole(height),
            seed: first.wrapping_add(i), steps: asked.get("steps").and_then(Value::as_u64), cfg: asked.get("cfg").and_then(Value::as_f64), pictures: vec![], frames: 0, fps: None, loose: false,
            loras: crate::comfy_loras::asked(asked),
    }).collect()
}

async fn make_pictures(state: Shared, caller: Caller, mut body: Map<String, Value>, sources: Vec<Vec<u8>>) -> Response {
    remembered::fill(caller.app(), "images", &mut body);
    let route = match find(&state, &caller, body.get("model").and_then(Value::as_str), need("images")) {
        Ok(route) => route,
        Err(error) => return error_answer(&error),
    };
    if body.get("prompt").and_then(Value::as_str).is_none_or(|p| p.trim().is_empty()) {
        return error_answer(&bad_request("The prompt is missing.", "invalid_prompt"));
    }
    let better = improve::on_the_way(&state, &caller, &mut body, route.targets.first(), if sources.is_empty() { Purpose::Picture } else { Purpose::Change }).await;
    let prompt = better.as_deref().or(body.get("prompt").and_then(Value::as_str)).unwrap_or_default();
    let n = body.get("n").and_then(Value::as_u64).filter(|n| (1..=10).contains(n)).unwrap_or(1);
    let size = body.get("size").and_then(Value::as_str);
    let mut call = Call::new(&state, &caller, "images", route.alias.clone());
    let (state_ref, body, sources): (&Arc<AppState>, _, _) = (&state, &body, &sources);
    let result = try_targets(&state, &route, &mut call, |target| async move {
        let provider = &target.provider;
        if provider.adapter() == "comfyui" {
            return Ok((with_comfy(state_ref, &target, prompt, n, size, body, sources).await?, Tokens::default()));
        }
        if provider.adapter() == "elevenlabs" {
            let message = format!("{} does not make pictures.", provider.name);
            return Err(bad_request(message, "unsupported_service"));
        }
        if n > 1 && provider.preset().is_some_and(|p| p.images_style == "venice") {
            return Err(bad_request(format!("{} makes one picture at a time: ask for n = 1.", provider.name), "invalid_request"));
        }
        let response = if sources.is_empty() {
            let (path, upstream) = image_request(&target, prompt, n, size, body);
            let request = state_ref.client.post(upstream_url(provider, path)).headers(auth_headers(provider, &target.key));
            send_retry(request.json(&upstream).timeout(IMAGES_TIMEOUT)).await
        } else {
            if provider.preset().is_some_and(|p| p.images_style != "openai") {
                return Err(bad_request(format!("Changing pictures with {} is not supported yet.", provider.name), "unsupported_service"));
            }
            let form = edit_form(&target.model, prompt, n, size, body, sources);
            state_ref.client.post(upstream_url(provider, "images/edits")).headers(auth_headers(provider, &target.key)).multipart(form).timeout(IMAGES_TIMEOUT).send().await
        };
        let response = response.map_err(|e| connection_error(provider, &e))?;
        let raw = read_ok(state_ref, provider, response, MAX_IMAGE_BYTES * 2).await?;
        let data: Value = serde_json::from_slice(&raw)
            .map_err(|_| UpstreamError::bad_answer(format!("{} sent an answer that is not JSON.", provider.name)))?;
        let mut pictures = Vec::new();
        for item in data.get("data").and_then(Value::as_array).map(|a| a.as_slice()).unwrap_or(&[]) {
            if let Some(b64) = item.get("b64_json").and_then(Value::as_str).filter(|s| !s.is_empty()) {
                pictures.push(json!({"b64_json": b64}));
            } else if let Some(url) = item.get("url").and_then(Value::as_str) {
                pictures.push(json!({"b64_json": download_image(state_ref, provider, url).await?}));
            }
        }
        if pictures.is_empty() {
            return Err(UpstreamError::bad_answer(format!("{} sent no picture.", provider.name)));
        }
        let mut tokens = Tokens::default();
        tokens.observe(&data);
        Ok((pictures, tokens))
    })
    .await;
    match result {
        Ok((mut pictures, tokens)) => {
            call.tokens = tokens;
            for picture in &mut pictures {
                if let Some(better) = &better {
                    picture["revised_prompt"] = json!(better);
                }
                let raw = picture["b64_json"].as_str().and_then(|b64| base64::engine::general_purpose::STANDARD.decode(b64).ok());
                if let Some(raw) = raw.filter(|_| !state.pal()) {
                    picture["id"] = json!(state.pictures.keep(&caller.id, raw));
                }
            }
            call.units(pictures.len() as u64, "pictures");
            let created = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
            let mut headers = HeaderMap::new();
            mark(&mut headers, &call);
            (headers, Json(json!({"created": created, "data": pictures}))).into_response()
        }
        Err(error) => error_answer(&error),
    }
}

/// Some providers wrap the audio in JSON as base64: take it, or fail clearly.
fn audio_from_json(provider: &Provider, raw: &[u8]) -> Result<Bytes, UpstreamError> {
    let fail = || UpstreamError::bad_answer(format!("{} did not send audio.", provider.name));
    let data: Value = serde_json::from_slice(raw).map_err(|_| fail())?;
    let value = data.get("audio").or_else(|| data.get("b64_json")).and_then(Value::as_str).filter(|s| !s.is_empty()).ok_or_else(fail)?;
    let encoded = value.split_once(',').map(|(_, b)| b).unwrap_or(value);
    base64::engine::general_purpose::STANDARD.decode(encoded).map(Bytes::from).map_err(|_| fail())
}

const AUDIO_FORMATS: [(&str, &str); 6] = [
    ("mp3", "audio/mpeg"), ("wav", "audio/wav"), ("opus", "audio/ogg"), ("aac", "audio/aac"), ("flac", "audio/flac"), ("pcm", "audio/pcm"),
];

pub async fn speech(State(state): State<Shared>, Extension(caller): Extension<Caller>, raw: Bytes) -> Response {
    let (body, mut route) = match parse_object(&raw).and_then(|mut body| {
        remembered::fill(caller.app(), "tts", &mut body);
        let route = find(&state, &caller, body.get("model").and_then(Value::as_str), need("tts"));
        let said = |name: &str| body.get(name).and_then(Value::as_str);
        let language = said("language").filter(|l| crate::language::is_code(l));
        let route = or_spare(&state, &caller, route, language, said("input").unwrap_or(""))?;
        Ok((body, route))
    }) {
        Ok(found) => found,
        Err(error) => return error_answer(&error),
    };
    let Some(text) = body.get("input").and_then(Value::as_str).filter(|t| !t.trim().is_empty()) else {
        return error_answer(&bad_request("The input text is missing.", "invalid_input"));
    };
    let named = body.get("voice").and_then(Value::as_str).filter(|v| *v != "auto").unwrap_or("");
    let language = body.get("language").and_then(Value::as_str).filter(|l| crate::language::is_code(l));
    // A voice that cannot say it leaves it to a backup that can: Kokoro for English, another for Bulgarian.
    if named.is_empty() && !state.pal() && route.targets.len() > 1 {
        let can: Vec<_> = route.targets.iter().map(|t| languages(&t.provider, "tts")).collect();
        let among: Vec<String> = can.iter().flatten().flatten().cloned().collect();
        let spoken = language.map(crate::language::short).or_else(|| if among.is_empty() { None } else { crate::language::of(text, &[], &among) });
        if let Some(spoken) = spoken {
            route.targets.sort_by_key(|t| languages(&t.provider, "tts").is_some_and(|l| !l.contains(&spoken)));
        }
    }
    let asked = body.get("response_format").and_then(Value::as_str).unwrap_or("mp3");
    let Some((asked, asked_type)) = AUDIO_FORMATS.iter().find(|(name, _)| *name == asked) else {
        return error_answer(&bad_request("The format is one of mp3, wav, opus, aac, flac and pcm.", "invalid_format"));
    };
    let instructions = body.get("instructions").and_then(Value::as_str);
    let speed = body.get("speed").and_then(Value::as_f64);
    let mut call = Call::new(&state, &caller, "tts", route.alias.clone());
    let (state_ref, caller_ref): (&Arc<AppState>, _) = (&state, &caller);
    // Several may speak: a voice that one of them does not have is no reason to be silent.
    let several = route.targets.len() > 1 || route.last.is_some() || route.alias.is_some();
    let alone = &(route.targets.first().map(Target::id).filter(|_| route.alias.is_none() && route.targets.len() == 1));
    let result = try_targets(&state, &route, &mut call, |target| async move {
        let provider = &target.provider;
        let any = several && alone.as_ref() != Some(&target.id());
        let (voice, language) = speaker(state_ref, caller_ref, provider, named, language, text, any).await;
        let voice = voice.as_str();
        // OpenRouter makes no wav.
        let (format, content_type) = if *asked == "wav" && provider.preset == "openrouter" { ("mp3", "audio/mpeg") } else { (*asked, *asked_type) };
        if provider.adapter() == "elevenlabs" {
            if !["mp3", "wav", "pcm"].contains(&format) {
                return Err(bad_request("ElevenLabs voices come as mp3, wav or pcm here.", "invalid_format"));
            }
            if voice.is_empty() {
                return Err(bad_request("ElevenLabs needs a voice id.", "invalid_voice"));
            }
            return elevenlabs::speech(&state_ref.client, provider, &target.key, &target.model, text, voice, format, speed).await;
        }
        if provider.adapter() == "edge" {
            if !["mp3", "wav"].contains(&format) {
                return Err(bad_request("Edge voices come as mp3.", "invalid_format"));
            }
            return Ok((edge(state_ref)?.speech(text, voice, speed).await?, "audio/mpeg"));
        }
        if provider.adapter() == "speech" {
            return Ok((speech_here(state_ref)?.speech(&provider.preset, text, voice, language.as_deref(), speed, format).await?, content_type));
        }
        if provider.adapter() == "tiktok" {
            if !["mp3", "wav"].contains(&format) {
                return Err(bad_request("TikTok voices come as mp3.", "invalid_format"));
            }
            if voice.is_empty() {
                return Err(bad_request("TikTok voices need the id of a voice, such as en_us_001.", "invalid_voice"));
            }
            return Ok((Sound::whole(tiktok::speech(&state_ref.client, provider, text, voice).await?), "audio/mpeg"));
        }
        let mut upstream = json!({"model": target.model, "input": text, "response_format": format});
        if !voice.is_empty() {
            upstream["voice"] = json!(voice);
        }
        if let Some(instructions) = instructions {
            upstream["instructions"] = json!(instructions);
        }
        if let Some(speed) = speed {
            upstream["speed"] = json!(speed);
        }
        let request = state_ref.client.post(upstream_url(provider, "audio/speech")).headers(auth_headers(provider, &target.key));
        let response = send_retry(request.json(&upstream).timeout(SPEECH_TIMEOUT)).await.map_err(|e| connection_error(provider, &e))?;
        let is_json = response
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .is_some_and(|v| v.to_ascii_lowercase().contains("json"));
        let none = || UpstreamError::bad_answer(format!("{} did not send audio.", provider.name));
        if response.status() == 200 && !is_json {
            return Ok((Sound::begin(Sound::of_response(response, MAX_AUDIO_BYTES)).await.map_err(|_| none())?, content_type));
        }
        let audio = audio_from_json(provider, &read_ok(state_ref, provider, response, MAX_AUDIO_BYTES).await?)?;
        if audio.is_empty() { Err(none()) } else { Ok((Sound::whole(audio), content_type)) }
    })
    .await;
    match result {
        Ok((mut sound, content_type)) => {
            // Pal Engine gets it whole, with its length, as always.
            if state.pal() {
                sound = match sound.all().await {
                    Ok(all) => Sound::whole(all),
                    Err(why) => {
                        let error = UpstreamError::bad_answer(why);
                        call.failed(&error);
                        return error_answer(&error);
                    }
                };
            }
            call.units(text.chars().count() as u64, "characters");
            let mut headers = HeaderMap::new();
            mark(&mut headers, &call);
            headers.insert(header::CONTENT_TYPE, header::HeaderValue::from_static(content_type));
            (headers, sound.body(call)).into_response()
        }
        Err(error) => error_answer(&error),
    }
}

/// What a transcription request sends upstream: the language and prompt only when set, short.
pub fn transcription_fields(query: &HashMap<String, String>) -> Vec<(&'static str, String)> {
    let mut fields = Vec::new();
    if let Some(language) = query.get("language").map(|l| l.trim().to_ascii_lowercase()) {
        if !language.is_empty() && language.len() <= 8 && language.chars().all(|c| c.is_ascii_alphabetic() || c == '-') {
            fields.push(("language", language));
        }
    }
    if let Some(prompt) = query.get("prompt").map(|p| p.trim()) {
        if !prompt.is_empty() {
            fields.push(("prompt", prompt.chars().take(1000).collect()));
        }
    }
    fields
}

/// The text of a transcription reply ({"text": ...}, or plain text from a server that ignores
/// response_format).
pub fn transcription_text(raw: &[u8]) -> Option<String> {
    let text = match serde_json::from_slice::<Value>(raw) {
        Ok(data) => data.get("text").and_then(Value::as_str)?.to_string(),
        Err(_) => String::from_utf8(raw.to_vec()).ok()?,
    };
    Some(text.trim().to_string())
}

/// A recording and what to do with it.
struct Recording {
    audio: Bytes,
    content_type: String,
    file_name: String,
    /// model, language, prompt
    fields: HashMap<String, String>,
    /// "text", "srt", "vtt" or "verbose_json": passed on as the provider sends it.
    format: Option<String>,
}

/// The languages an engine of this computer speaks or hears; None when it is not known here.
pub fn languages(provider: &Provider, ability: &str) -> Option<Vec<String>> {
    match (provider.adapter(), ability) {
        ("speech", "tts" | "stt") => crate::speech::languages(&provider.preset),
        ("tiktok", "tts") => Some(spoken_in(&tiktok::voices())),
        _ => None,
    }
}

/// The short codes of all these voices.
pub fn spoken_in(voices: &[Value]) -> Vec<String> {
    let all = voices.iter().flat_map(|v| v["languages"].as_array().into_iter().flatten().chain([&v["language"]])).filter_map(Value::as_str).map(crate::language::short);
    all.collect::<std::collections::BTreeSet<_>>().into_iter().collect()
}

/// Who says this text, and in which language: what the request names, else what the program has set, what the user has
/// set for the language, and a voice that speaks it. `any`: a named voice it does not have was meant for another model.
async fn speaker(state: &AppState, caller: &Caller, provider: &Provider, named: &str, language: Option<&str>, text: &str, any: bool) -> (String, Option<String>) {
    if state.pal() {
        return (named.into(), None);
    }
    let config = state.store.config();
    let chosen = Chosen::of(caller.app(), &config, &provider.id);
    let known = match provider.adapter() {
        "speech" => state.speech.get().map(|s| s.voices(&provider.preset, caller.app().map(|a| a.id.as_str()))),
        "tiktok" => Some(tiktok::voices()),
        "edge" if named.is_empty() || any => match state.edge.get() {
            Some(edge) => edge.voices().await.ok(),
            None => None,
        },
        _ => None,
    };
    let named = if any && known.as_ref().is_some_and(|all| !all.iter().any(|v| v["id"] == named)) { "" } else { named };
    let likely = chosen.languages();
    let among = known.as_ref().map(|list| spoken_in(list)).unwrap_or_default();
    // Nobody has a use for it when there is no choice by it.
    let spoken = language.map(String::from).or_else(|| (!among.is_empty() || !likely.is_empty()).then(|| crate::language::of(text, &among, &likely)).flatten());
    // Each voice of these is a download: as a spare one takes one that is here (or_spare has seen that there is one).
    let mine = |model: &String| model.starts_with(&format!("{}/", provider.id));
    let spare = any && crate::speech::SPARES.contains(&provider.preset.as_str()) && !caller.chosen(&config, "tts").first().is_some_and(mine);
    let (spoken, known) = match state.speech.get().filter(|_| spare) {
        Some(speech) => {
            let spoken = language.map(crate::language::short).or_else(|| crate::language::one_of(text, &spoken_in(&speech.here(&provider.preset, None)))).or(spoken);
            let here = speech.here(&provider.preset, spoken.as_deref());
            (spoken, if here.is_empty() { known } else { Some(here) })
        }
        None => (spoken, known),
    };
    let voice = if named.is_empty() { chosen.voice(spoken.as_deref(), known.as_deref()) } else { named.into() };
    (voice, spoken)
}

/// Two ways in: the usual OpenAI form (file, model, ...), or the recording itself as the body with
/// ?model=&language=&prompt= (Pal Engine).
async fn recording(request: Request) -> Result<Recording, UpstreamError> {
    let content_type =
        request.headers().get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).unwrap_or("").to_ascii_lowercase();
    let too_long = || UpstreamError::new(413, "The recording is too long (25 MB at most).", "too_large", "invalid_request_error");
    if !content_type.starts_with("multipart/form-data") {
        let Query(fields) = Query::<HashMap<String, String>>::try_from_uri(request.uri()).unwrap_or_default();
        let audio = axum::body::to_bytes(request.into_body(), MAX_TRANSCRIBE_BYTES).await.map_err(|_| too_long())?;
        let content_type = if content_type.starts_with("audio/") { content_type } else { "audio/wav".into() };
        let file_name = if content_type.contains("mpeg") { "speech.mp3" } else { "speech.wav" }.to_string();
        return Ok(Recording { audio, content_type, file_name, fields, format: None });
    }
    let broken = || bad_request("The form could not be read.", "invalid_input");
    let mut form = Multipart::from_request(request, &()).await.map_err(|_| broken())?;
    let mut out = Recording { audio: Bytes::new(), content_type: "audio/wav".into(), file_name: "speech.wav".into(), fields: HashMap::new(), format: None };
    while let Some(field) = form.next_field().await.map_err(|_| broken())? {
        let name = field.name().unwrap_or("").to_string();
        if name == "file" {
            if let Some(name) = field.file_name() {
                out.file_name = name.chars().filter(|c| !c.is_control() && *c != '"').take(120).collect();
            }
            out.content_type = field.content_type().unwrap_or("application/octet-stream").to_string();
            out.audio = field.bytes().await.map_err(|_| too_long())?;
        } else {
            out.fields.insert(name, field.text().await.map_err(|_| broken())?);
        }
    }
    out.format = out.fields.get("response_format").filter(|f| ["text", "srt", "vtt", "verbose_json"].contains(&f.as_str())).cloned();
    Ok(out)
}

pub async fn transcriptions(State(state): State<Shared>, Extension(caller): Extension<Caller>, request: Request) -> Response {
    let incoming = request.headers().clone();
    let mut recording = match recording(request).await {
        Ok(recording) => recording,
        Err(error) => return error_answer(&error),
    };
    for (name, value) in remembered::shown(caller.app(), "stt") {
        let said = recording.fields.entry(name).or_default();
        if said.trim().is_empty() {
            *said = value.as_str().unwrap_or_default().into();
        }
    }
    let route = match find(&state, &caller, recording.fields.get("model").map(String::as_str), need("stt")) {
        Ok(route) => route,
        Err(error) => return error_answer(&error),
    };
    if recording.audio.is_empty() {
        return error_answer(&bad_request("The recording is missing.", "invalid_input"));
    }
    let mut call = Call::new(&state, &caller, "stt", route.alias.clone());
    let (state_ref, recording, incoming): (&Arc<AppState>, _, _) = (&state, &recording, &incoming);
    let result = try_targets(&state, &route, &mut call, |target| async move {
        let provider = &target.provider;
        if provider.adapter() == "speech" {
            let language = transcription_fields(&recording.fields).into_iter().find(|(name, _)| *name == "language").map(|(_, l)| l);
            let text = match recording.format.as_deref() {
                None | Some("text") => speech_here(state_ref)?.hear(&provider.preset, &recording.audio, language.as_deref()).await?,
                Some(_) => return Err(bad_request("Hearing on this computer gives text or json, without times.", "invalid_format")),
            };
            return Ok(match recording.format {
                None => (Some(header::HeaderValue::from_static("application/json")), Bytes::from(json!({ "text": text }).to_string())),
                Some(_) => (Some(header::HeaderValue::from_static("text/plain; charset=utf-8")), Bytes::from(text)),
            });
        }
        let part = reqwest::multipart::Part::bytes(recording.audio.to_vec())
            .file_name(recording.file_name.clone())
            .mime_str(&recording.content_type)
            .map_err(|_| bad_request("The recording type is not supported.", "invalid_input"))?;
        let mut form = reqwest::multipart::Form::new()
            .part("file", part)
            .text("model", target.model.clone())
            .text("response_format", recording.format.clone().unwrap_or_else(|| "json".into()));
        for (name, value) in transcription_fields(&recording.fields) {
            form = form.text(name, value);
        }
        let mut request = state_ref
            .client
            .post(upstream_url(provider, "audio/transcriptions"))
            .headers(auth_headers(provider, &target.key))
            .multipart(form)
            .timeout(TRANSCRIBE_TIMEOUT);
        if let Some(purpose) = purpose_for(provider, incoming) {
            request = request.header(HeaderName::from_static(PURPOSE_HEADER), purpose);
        }
        let response = request.send().await.map_err(|e| connection_error(provider, &e))?;
        let content_type = response.headers().get(header::CONTENT_TYPE).cloned();
        let raw = read_ok(state_ref, provider, response, MAX_ERROR_BODY * 64).await?;
        if recording.format.is_some() {
            return Ok((content_type, raw));
        }
        let text = transcription_text(&raw).ok_or_else(|| UpstreamError::bad_answer(format!("{} did not send text.", provider.name)))?;
        let mut answer = json!({ "text": text });
        if let Some(usage) = serde_json::from_slice::<Value>(&raw).ok().and_then(|d| d.get("usage").cloned()) {
            answer["usage"] = usage;
        }
        Ok((Some(header::HeaderValue::from_static("application/json")), Bytes::from(answer.to_string())))
    })
    .await;
    match result {
        Ok((content_type, mut body)) => {
            if let Ok(mut data) = serde_json::from_slice::<Value>(&body) {
                call.tokens.observe(&data);
                // In which language it was: said beforehand, or seen in the text.
                if recording.format.is_none() && !state.pal() && data["language"].is_null() {
                    let named = transcription_fields(&recording.fields).into_iter().find(|(name, _)| *name == "language").map(|(_, l)| crate::language::short(&l));
                    let among = state.store.provider(&call.row.provider).and_then(|p| languages(&p, "stt")).unwrap_or_default();
                    if let Some(language) = named.or_else(|| crate::language::of(data["text"].as_str()?, &among, &[])) {
                        data["language"] = json!(language);
                        body = Bytes::from(data.to_string());
                    }
                }
            }
            let mut headers = HeaderMap::new();
            mark(&mut headers, &call);
            if let Some(value) = content_type {
                headers.insert(header::CONTENT_TYPE, value);
            }
            (headers, body).into_response()
        }
        Err(error) => error_answer(&error),
    }
}

fn speech_here(state: &AppState) -> Result<&crate::speech::Speech, UpstreamError> {
    state.speech.get().ok_or_else(|| {
        UpstreamError::new(503, "Voices and hearing on this computer work only while Omni AI Hub is open.", "local_not_running", "api_error").failover(crate::upstream::Failover::Safe)
    })
}

fn edge(state: &AppState) -> Result<&crate::edge::Edge, UpstreamError> {
    state.edge.get().ok_or_else(|| {
        UpstreamError::new(503, "The Edge voices speak only while Omni AI Hub is open.", "local_not_running", "api_error").failover(crate::upstream::Failover::Safe)
    })
}

pub async fn voices(State(state): State<Shared>, Extension(caller): Extension<Caller>, Query(query): Query<HashMap<String, String>>) -> Response {
    let route = match find(&state, &caller, query.get("model").map(String::as_str), need("tts")) {
        Ok(route) => route,
        Err(error) => return error_answer(&error),
    };
    let target = &route.targets[0];
    match list_voices(&state, &caller, target).await {
        Ok(voices) => Json(json!({ "data": voices, "auto": finds_a_voice(&target.provider) })).into_response(),
        Err(error) => error_answer(&error),
    }
}

/// Without a voice in the request the Hub finds one for the language.
fn finds_a_voice(provider: &Provider) -> bool {
    matches!(provider.adapter(), "speech" | "edge" | "tiktok")
}

async fn list_voices(state: &AppState, caller: &Caller, Target { provider, model, key }: &Target) -> Result<Vec<Value>, UpstreamError> {
    match provider.adapter() {
        "elevenlabs" => return elevenlabs::list_voices(&state.client, provider, key).await,
        "edge" => return edge(state)?.voices().await,
        "speech" => return Ok(speech_here(state).map(|s| s.voices(&provider.preset, caller.app().map(|a| a.id.as_str()))).unwrap_or_else(|_| crate::speech::voices(&provider.preset))),
        "tiktok" => return Ok(tiktok::voices()),
        _ => {}
    }
    if provider.preset == "venice" {
        let own = venice_voices(state, provider, key, model).await;
        if !own.is_empty() {
            return Ok(own);
        }
    }
    let fixed = provider.preset().map(|p| p.voices).unwrap_or(&[]);
    if fixed.is_empty() && provider.preset().is_none_or(|p| p.category != "cloud") {
        // A server of your own (a TTS server, LM Studio on the laptop) may list its voices.
        return Ok(server_voices(state, provider, key, &format!("{}/{model}", provider.id)).await);
    }
    Ok(fixed.iter().map(|name| json!({"id": name, "name": name})).collect())
}

/// How long one provider may hold up the list of all voices.
const VOICES_SOON: Duration = Duration::from_secs(8);

/// GET /v1/hub/voices?language=bg: the voices of every voice model that is on, whoever makes them. A voice whose language
/// is not known stays in the list, with `languages` null.
pub async fn all_voices(State(state): State<Shared>, Extension(caller): Extension<Caller>, Query(query): Query<HashMap<String, String>>) -> Response {
    if !caller.allows_service("tts") {
        return error_answer(&UpstreamError::new(403, format!("{} may not use voices. Change it in Omni AI Hub, Connections.", caller.name), "not_allowed", "permission_error"));
    }
    let config = state.store.config();
    let wanted = query.get("language").map(|l| crate::language::short(l.trim())).filter(|l| !l.is_empty());
    let targets: Vec<Target> = config.providers.iter().flat_map(|p| {
        let on = p.models.iter().filter(|m| m.services.iter().any(|s| s == "tts") && caller.allows_model(&format!("{}/{}", p.id, m.id)));
        on.map(|m| Target { provider: p.clone(), model: m.id.clone(), key: state.store.key(&p.id) })
    }).collect();
    let lists = targets.iter().map(|t| tokio::time::timeout(VOICES_SOON, list_voices(&state, &caller, t)));
    let lists = futures_util::future::join_all(lists).await;
    let (mut data, mut silent, mut seen) = (vec![], vec![], std::collections::HashSet::new());
    for (target, list) in targets.iter().zip(lists) {
        let provider = &target.provider;
        let voices = match list {
            Ok(Ok(voices)) => voices,
            Ok(Err(error)) => { silent.push(json!({"model": target.id(), "message": error.message})); continue }
            Err(_) => { silent.push(json!({"model": target.id(), "message": format!("{} did not answer in time.", provider.name)})); continue }
        };
        // The voices of such an account are the same with each of its models: once is enough.
        let once = matches!(provider.adapter(), "elevenlabs" | "edge" | "tiktok") || provider.preset().is_some_and(|p| !p.voices.is_empty() && p.id != "venice");
        let speech = if provider.adapter() == "speech" { state.speech.get() } else { None };
        for mut voice in voices {
            let id = voice["id"].as_str().unwrap_or_default().to_string();
            if id.is_empty() || (once && !seen.insert((provider.id.clone(), id.clone()))) {
                continue;
            }
            let known = spoken_in(std::slice::from_ref(&voice));
            if wanted.as_ref().is_some_and(|w| !known.is_empty() && !known.iter().any(|k| k == w)) {
                continue;
            }
            voice["languages"] = if known.is_empty() { Value::Null } else { json!(known) };
            voice["model"] = json!(target.id());
            voice["provider"] = json!(provider.name);
            voice["local"] = json!(provider.is_local());
            voice["free"] = json!(provider.is_local() || provider.preset().is_some_and(|p| p.key_optional));
            voice["installed"] = json!(provider.adapter() != "speech" || speech.is_some_and(|s| s.has(&provider.preset, &id)));
            data.push(voice);
        }
    }
    Json(json!({ "object": "list", "data": data, "silent": silent })).into_response()
}

/// POST /v1/audio/voices, a form with `name`, `file` and `consent=true`: a new voice for this program alone.
pub async fn make_voice(State(state): State<Shared>, Extension(caller): Extension<Caller>, request: Request) -> Response {
    let made = async {
        let Some(app) = caller.app() else { return Err(bad_request("Only a program with a key of its own can make a voice.", "not_a_program")) };
        if !caller.allows_service("tts") {
            return Err(UpstreamError::new(403, format!("{} may not use voices. Change it in Omni AI Hub, Connections.", caller.name), "not_allowed", "permission_error"));
        }
        if !state.store.config().providers.iter().any(|p| p.preset == "moss") {
            return Err(UpstreamError::new(409, "MOSS is not there yet. Ask for it: POST /v1/hub/requests {\"model\": \"moss/moss-tts-nano\"}.", "not_installed", "api_error"));
        }
        let form = recording(request).await?;
        if form.fields.get("consent").map(|c| c.trim()) != Some("true") {
            return Err(bad_request("Send consent=true when the person who speaks has agreed, or when it is nobody's voice.", "consent_required"));
        }
        speech_here(&state)?.learn(form.fields.get("name").map_or("", String::as_str), &app.id, &form.audio).await
    };
    match made.await {
        Ok(own) => Json(json!({"id": own.id, "object": "audio.voice", "name": own.name})).into_response(),
        Err(error) => error_answer(&error),
    }
}

/// Only one this program has made.
pub async fn delete_voice(State(state): State<Shared>, Extension(caller): Extension<Caller>, Path(id): Path<String>) -> Response {
    let gone = caller.app().is_some_and(|a| speech_here(&state).is_ok_and(|s| s.forget(&id, Some(&a.id))));
    if gone { Json(json!({"id": id, "deleted": true})).into_response() } else { error_answer(&UpstreamError::new(404, format!("There is no voice \"{id}\" of yours."), "voice_not_found", "invalid_request_error")) }
}

/// Each voice model of Venice has its own, in the list of models.
async fn venice_voices(state: &AppState, provider: &Provider, key: &str, model: &str) -> Vec<Value> {
    let request = state.client.get(upstream_url(provider, "models?type=tts")).headers(auth_headers(provider, key)).timeout(Duration::from_secs(15));
    let Ok(response) = request.send().await else { return vec![] };
    let Ok(raw) = read_limited(response, MAX_ERROR_BODY * 64).await else { return vec![] };
    voices_of(&serde_json::from_slice(&raw).unwrap_or_default(), model)
}

fn voices_of(list: &Value, model: &str) -> Vec<Value> {
    let found = list["data"].as_array().into_iter().flatten().find(|m| m["id"] == model);
    found.and_then(|m| m["model_spec"]["voices"].as_array()).into_iter().flatten().filter_map(Value::as_str).map(|v| json!({"id": v, "name": v})).collect()
}

/// GET <base>/audio/voices of an own server, in any of the usual shapes; nothing on failure
/// (many servers have no such list and take any voice name).
async fn server_voices(state: &AppState, provider: &Provider, key: &str, model: &str) -> Vec<Value> {
    let upstream_model = split_model(model).map(|(_, m)| m).unwrap_or("");
    let Ok(response) = state
        .client
        .get(upstream_url(provider, "audio/voices"))
        .query(&[("model", upstream_model)])
        .headers(auth_headers(provider, key))
        .timeout(Duration::from_secs(15))
        .send()
        .await
    else {
        return Vec::new();
    };
    if response.status() != 200 {
        return Vec::new();
    }
    let Ok(raw) = read_limited(response, MAX_ERROR_BODY * 16).await else { return Vec::new() };
    parse_voices(&raw)
}

pub fn parse_voices(raw: &[u8]) -> Vec<Value> {
    let Ok(data) = serde_json::from_slice::<Value>(raw) else { return Vec::new() };
    let list = match &data {
        Value::Array(items) => items.as_slice(),
        _ => data.get("data").or_else(|| data.get("voices")).and_then(Value::as_array).map(|a| a.as_slice()).unwrap_or(&[]),
    };
    let mut voices: Vec<Value> = Vec::new();
    for entry in list.iter().take(2000) {
        let id = match entry {
            Value::String(id) => Some(id.as_str()),
            Value::Object(_) => ["id", "voice_id", "name"].iter().find_map(|k| entry.get(*k).and_then(Value::as_str)),
            _ => None,
        };
        let Some(id) = id.map(str::trim).filter(|id| !id.is_empty() && id.len() <= 200) else { continue };
        if voices.iter().any(|v| v["id"] == id) {
            continue;
        }
        let name = entry.get("name").and_then(Value::as_str).unwrap_or(id);
        voices.push(json!({"id": id, "name": name}));
    }
    voices
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn own_server_voice_lists_in_every_shape() {
        assert_eq!(parse_voices(br#"["a", "b", "a"]"#), vec![json!({"id": "a", "name": "a"}), json!({"id": "b", "name": "b"})]);
        assert_eq!(parse_voices(br#"{"voices": [{"voice_id": "v1", "name": "Anna"}]}"#), vec![json!({"id": "v1", "name": "Anna"})]);
        assert_eq!(parse_voices(br#"{"data": [{"id": "x"}, 5, {"id": ""}]}"#), vec![json!({"id": "x", "name": "x"})]);
        assert!(parse_voices(b"not json").is_empty());
    }

    #[test]
    fn venice_gets_only_what_it_takes_and_each_model_has_its_voices() {
        let provider = Provider { id: "venice".into(), preset: "venice".into(), ..Default::default() };
        let target = Target { provider, model: "z".into(), key: String::new() };
        let asked = json!({"quality": "high", "steps": 9});
        let (path, body) = image_request(&target, "a fox", 1, Some("1344x768"), asked.as_object().unwrap());
        assert_eq!((path, body), ("images/generations", json!({"model": "z", "prompt": "a fox", "size": "1792x1024", "response_format": "b64_json"})));
        let list = json!({"data": [{"id": "a", "model_spec": {"voices": ["x"]}}, {"id": "b", "model_spec": {"voices": ["y", "z"]}}, {"id": "c", "model_spec": {}}]});
        assert_eq!(voices_of(&list, "b"), [json!({"id": "y", "name": "y"}), json!({"id": "z", "name": "z"})]);
        assert!(voices_of(&list, "c").is_empty() && voices_of(&Value::Null, "a").is_empty());
    }

    #[test]
    fn sizes_parse_or_fall_back() {
        assert_eq!(parse_size("512x768"), (512, 768));
        assert_eq!(parse_size("huge"), (1024, 1024));
    }
}
