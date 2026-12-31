//! The gateway end to end: a fake provider on 127.0.0.1, the real router in front of it.

use std::sync::{Arc, Mutex};

use axum::body::Bytes;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde_json::{json, Value};

use crate::config::{Config, ModelEntry, Provider};
use crate::store::{save_config, Store};
use crate::server::{router, AppState};
use crate::vault::{MemoryVault, Vault};

const TOKEN: &str = "0123456789abcdef0123456789abcdef";
const KEY_A: &str = "sk-aaaaaaaaaaaaaaaa";
const KEY_B: &str = "sk-bbbbbbbbbbbbbbbb";

#[derive(Clone, Default)]
struct Seen(Arc<Mutex<Vec<(String, HeaderMap, Bytes)>>>);

impl Seen {
    fn last(&self) -> (String, HeaderMap, Bytes) {
        self.0.lock().unwrap().last().cloned().expect("a request reached the provider")
    }
    fn count(&self) -> usize {
        self.0.lock().unwrap().len()
    }
}

async fn fake(State(seen): State<Seen>, uri: Uri, headers: HeaderMap, body: Bytes) -> Response {
    seen.0.lock().unwrap().push((uri.path().to_string(), headers.clone(), body.clone()));
    let request: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
    match uri.path() {
        "/v1/models" => Json(json!({"data": [{"id": "m1"}, {"id": "m2:free"}, {"id": "img"}]})).into_response(),
        "/v1/chat/completions" if request["model"] == "fail401" => {
            (StatusCode::UNAUTHORIZED, Json(json!({"error": {"message": format!("bad key {KEY_A}")}}))).into_response()
        }
        // Busy once (429), then answers: the gateway tries again.
        "/v1/chat/completions" if request["model"] == "busy" => {
            let tries = seen.0.lock().unwrap().iter().filter(|(_, _, b)| b.windows(6).any(|w| w == b"\"busy\"")).count();
            if tries == 1 {
                (StatusCode::TOO_MANY_REQUESTS, [("retry-after", "0")], Json(json!({"error": {"message": "slow down"}}))).into_response()
            } else {
                Json(json!({"ok": true, "tries": tries})).into_response()
            }
        }
        "/v1/chat/completions" if request["model"] == "writer" => Json(json!({"choices": [{"message": {"content": "Make the car red"}, "finish_reason": "stop"}]})).into_response(),
        "/v1/chat/completions" if request["model"] == "broken" => {
            (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({"error": {"message": "oops"}}))).into_response()
        }
        "/v1/chat/completions" if request["stream"] == true => (
            [("content-type", "text/event-stream"), ("set-cookie", "a=b")],
            "data: {\"x\":1}\n\ndata: [DONE]\n\n",
        )
            .into_response(),
        "/v1/chat/completions" => Json(json!({"ok": true, "model": request["model"]})).into_response(),
        "/v1/images/generations" | "/v1/images/edits" => Json(json!({"data": [{"b64_json": "aGk="}]})).into_response(),
        // The second part never comes by itself: only who has the first one lets go.
        "/v1/slow/audio/speech" => {
            let parts = futures_util::stream::unfold(0, |n| async move {
                if n == 1 {
                    std::future::pending::<()>().await;
                }
                Some((Ok::<_, std::io::Error>("first"), n + 1))
            });
            ([("content-type", "audio/mpeg")], axum::body::Body::from_stream(parts)).into_response()
        }
        "/v1/audio/speech" => ([("content-type", "audio/mpeg")], "ID3audio").into_response(),
        "/api/generation" if request["voice"] == "en_us_gone" => Json(json!({"success": false, "error": "No such voice"})).into_response(),
        // Each piece of the text comes back as its own base64, with its own padding.
        "/api/generation" => {
            use base64::Engine;
            let audio = base64::engine::general_purpose::STANDARD.encode(format!("[{}]", request["text"].as_str().unwrap()));
            Json(json!({"success": true, "data": audio})).into_response()
        }
        "/v1/audio/transcriptions" => Json(json!({"text": " szia, hogy vagy? "})).into_response(),
        path if path.starts_with("/v1/text-to-speech/") => ([("content-type", "audio/mpeg")], "ID3eleven").into_response(),
        _ => StatusCode::NOT_FOUND.into_response(),
    }
}

async fn start_fake() -> (String, Seen) {
    let seen = Seen::default();
    let app = Router::new()
        .route("/v1/models", get(fake))
        .route("/v1/{*rest}", post(fake))
        .route("/api/generation", post(fake))
        .with_state(seen.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (address, seen)
}

fn provider(id: &str, preset: &str, base_url: &str, models: &[(&str, &[&str])]) -> Provider {
    Provider {
        id: id.into(),
        name: id.to_uppercase(),
        base_url: base_url.into(),
        kind: "llm".into(),
        preset: preset.into(),
        models: models
            .iter()
            .map(|(id, services)| ModelEntry { id: id.to_string(), services: services.iter().map(|s| s.to_string()).collect(), ..Default::default() })
            .collect(),
        ..Default::default()
    }
}

struct Gateway {
    url: String,
    client: reqwest::Client,
}

impl Gateway {
    fn post(&self, path: &str, body: Value) -> reqwest::RequestBuilder {
        self.client.post(format!("{}{path}", self.url)).bearer_auth(TOKEN).json(&body)
    }
    fn get(&self, path: &str) -> reqwest::RequestBuilder {
        self.client.get(format!("{}{path}", self.url)).bearer_auth(TOKEN)
    }
}

async fn start_gateway(providers: Vec<Provider>, keys: &[(&str, &str)]) -> Gateway {
    gateway(providers, keys, true).await
}

/// `pal`: as Pal Engine starts it.
async fn gateway(providers: Vec<Provider>, keys: &[(&str, &str)], pal: bool) -> Gateway {
    gateway_of(Config { providers, ..Config::default() }, keys, pal).await
}

async fn gateway_of(config: Config, keys: &[(&str, &str)], pal: bool) -> Gateway {
    let path = std::env::temp_dir().join(format!("omni-gw-{}", rand::random::<u64>())).join("config.json");
    save_config(&config, &path).unwrap();
    let vault: Arc<dyn Vault> = Arc::new(MemoryVault::with(keys));
    let state = AppState::new(Arc::new(Store::new(vault, path, vec![])), None, TOKEN.into(), pal).unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port());
    tokio::spawn(async move { axum::serve(listener, router(state)).await.unwrap() });
    Gateway { url, client: reqwest::Client::new() }
}

#[tokio::test]
async fn the_token_is_required_and_browsers_are_refused() {
    let gw = start_gateway(vec![], &[]).await;
    let none = gw.client.get(format!("{}/health", gw.url)).send().await.unwrap();
    assert_eq!(none.status(), 401);
    let wrong = gw.client.get(format!("{}/health", gw.url)).bearer_auth("x".repeat(32)).send().await.unwrap();
    assert_eq!(wrong.status(), 401);
    let browser = gw.get("/health").header("Origin", "https://evil.example").send().await.unwrap();
    assert_eq!(browser.status(), 403);
    assert!(browser.headers().get("access-control-allow-origin").is_none());
    let ok: Value = gw.get("/health").send().await.unwrap().json().await.unwrap();
    assert_eq!(ok["status"], "ok");
    assert!(AppState::new(Arc::new(Store::new(Arc::new(MemoryVault::default()), "x".into(), vec![])), None, "short".into(), true).is_err());
}

#[tokio::test]
async fn models_are_only_the_ticked_ones_with_the_prefix() {
    let (fake_url, _) = start_fake().await;
    let base = format!("{fake_url}/v1");
    let gw = start_gateway(
        vec![
            provider("a", "custom", &base, &[("m2:free", &["chat", "vision"]), ("img", &["images"])]),
            provider("b", "custom", &base, &[]),
            provider("down", "custom", "http://127.0.0.1:1/v1", &[("x", &["chat"])]),
        ],
        &[("a", KEY_A), ("b", KEY_B)],
    )
    .await;
    let list: Value = gw.get("/v1/models").send().await.unwrap().json().await.unwrap();
    let ids: Vec<&str> = list["data"].as_array().unwrap().iter().map(|m| m["id"].as_str().unwrap()).collect();
    // "down" cannot be asked, but its ticks still count.
    assert_eq!(ids, vec!["a/img", "a/m2:free", "down/x"]);
    assert_eq!(list["data"][1]["free"], true);
    assert_eq!(list["data"][1]["services"], json!(["chat", "vision"]));
    assert_eq!(list["data"][0]["owned_by"], "A");
}

#[tokio::test]
async fn chat_goes_to_the_prefix_provider_with_only_its_key() {
    let (fake_url, seen) = start_fake().await;
    let base = format!("{fake_url}/v1");
    let gw = start_gateway(
        vec![provider("a", "custom", &base, &[("m1", &["chat"])]), provider("b", "custom", &base, &[("m1", &["chat"])])],
        &[("a", KEY_A), ("b", KEY_B)],
    )
    .await;
    let answer: Value = gw.post("/v1/chat/completions", json!({"model": "b/m1", "messages": []})).send().await.unwrap().json().await.unwrap();
    assert_eq!(answer["model"], "m1");
    let (path, headers, body) = seen.last();
    assert_eq!(path, "/v1/chat/completions");
    assert_eq!(headers.get("authorization").unwrap(), &format!("Bearer {KEY_B}"));
    assert!(!String::from_utf8_lossy(&body).contains(KEY_A));
    // Not ticked, or ticked for something else: refused before the provider is asked.
    let before = seen.count();
    let missing = gw.post("/v1/chat/completions", json!({"model": "a/other"})).send().await.unwrap();
    assert_eq!(missing.status(), 404);
    let unknown = gw.post("/v1/chat/completions", json!({"model": "zzz/m1"})).send().await.unwrap();
    assert_eq!(unknown.status(), 404);
    let bad = gw.post("/v1/chat/completions", json!({"model": "nomodel"})).send().await.unwrap();
    assert_eq!(bad.status(), 400);
    assert_eq!(seen.count(), before);
}

#[tokio::test]
async fn a_stream_is_passed_through_without_cookies() {
    let (fake_url, _) = start_fake().await;
    let gw = start_gateway(vec![provider("a", "custom", &format!("{fake_url}/v1"), &[("m1", &["chat"])])], &[("a", KEY_A)]).await;
    let response = gw.post("/v1/chat/completions", json!({"model": "a/m1", "stream": true})).send().await.unwrap();
    assert_eq!(response.status(), 200);
    assert_eq!(response.headers().get("content-type").unwrap(), "text/event-stream");
    assert_eq!(response.headers().get("cache-control").unwrap(), "no-cache");
    assert!(response.headers().get("set-cookie").is_none());
    assert_eq!(response.text().await.unwrap(), "data: {\"x\":1}\n\ndata: [DONE]\n\n");
}

#[tokio::test]
async fn provider_errors_are_mapped_and_never_carry_the_key() {
    let (fake_url, _) = start_fake().await;
    let base = format!("{fake_url}/v1");
    let gw = start_gateway(
        vec![
            provider("a", "custom", &base, &[("fail401", &["chat"])]),
            provider("down", "custom", "http://127.0.0.1:1/v1", &[("m1", &["chat"])]),
            provider("ds", "deepseek", "https://api.deepseek.com/v1", &[("m1", &["chat"])]),
        ],
        &[("a", KEY_A)],
    )
    .await;
    let response = gw.post("/v1/chat/completions", json!({"model": "a/fail401"})).send().await.unwrap();
    assert_eq!(response.status(), 401);
    let text = response.text().await.unwrap();
    assert!(text.contains("invalid_api_key") && !text.contains(KEY_A), "{text}");
    let down: Value = gw.post("/v1/chat/completions", json!({"model": "down/m1"})).send().await.unwrap().json().await.unwrap();
    assert_eq!(down["error"]["code"], "upstream_unreachable");
    let no_key: Value = gw.post("/v1/chat/completions", json!({"model": "ds/m1"})).send().await.unwrap().json().await.unwrap();
    assert_eq!(no_key["error"]["code"], "missing_api_key");
}

#[tokio::test]
async fn a_network_server_needs_no_key_and_a_key_never_goes_over_plain_http_unasked() {
    let (fake_url, seen) = start_fake().await;
    let gw = start_gateway(
        vec![
            provider("laptop", "lmstudio-network", &format!("{fake_url}/v1"), &[("m1", &["chat"])]),
            provider("lan", "ollama-network", "http://192.168.250.250:11434/v1", &[("m1", &["chat"])]),
        ],
        &[("lan", KEY_A)],
    )
    .await;
    let ok = gw.post("/v1/chat/completions", json!({"model": "laptop/m1"})).send().await.unwrap();
    assert_eq!(ok.status(), 200);
    assert!(seen.last().1.get("authorization").is_none());
    let refused: Value = gw.post("/v1/chat/completions", json!({"model": "lan/m1"})).send().await.unwrap().json().await.unwrap();
    assert_eq!(refused["error"]["code"], "insecure_key");
}

#[tokio::test]
async fn pictures_and_speech() {
    let (fake_url, seen) = start_fake().await;
    let base = format!("{fake_url}/v1");
    let gw = start_gateway(
        vec![
            provider("a", "openai", &base, &[("gpt-image-1", &["images"]), ("dall-e-3", &["images"]), ("tts-1", &["tts"])]),
            provider("el", "elevenlabs", &fake_url, &[("eleven_v3", &["tts"])]),
        ],
        &[("a", KEY_A), ("el", KEY_B)],
    )
    .await;
    let image: Value = gw.post("/v1/images/generations", json!({"model": "a/gpt-image-1", "prompt": "cat"})).send().await.unwrap().json().await.unwrap();
    assert_eq!(image["data"][0]["b64_json"], "aGk=");
    let sent: Value = serde_json::from_slice(&seen.last().2).unwrap();
    assert!(sent.get("response_format").is_none());
    gw.post("/v1/images/generations", json!({"model": "a/dall-e-3", "prompt": "cat"})).send().await.unwrap();
    let sent: Value = serde_json::from_slice(&seen.last().2).unwrap();
    assert_eq!(sent["response_format"], "b64_json");
    // Changing a picture: as JSON or as OpenAI's form, it reaches the provider as the form.
    let png = b"\x89PNG-picture";
    let encoded = format!("data:image/png;base64,{}", base64::Engine::encode(&base64::engine::general_purpose::STANDARD, png));
    let asked = json!({"model": "a/gpt-image-1", "prompt": "make it blue", "images": [{"image_url": encoded}]});
    let form = reqwest::multipart::Form::new().text("model", "a/gpt-image-1").text("prompt", "make it blue")
        .part("image[]", reqwest::multipart::Part::bytes(png.to_vec()).file_name("x.png"));
    for request in [gw.post("/v1/images/edits", asked), gw.client.post(format!("{}/v1/images/edits", gw.url)).bearer_auth(TOKEN).multipart(form)] {
        let changed: Value = request.send().await.unwrap().json().await.unwrap();
        assert_eq!(changed["data"][0]["b64_json"], "aGk=", "{changed}");
        let (path, _, body) = seen.last();
        let text = String::from_utf8_lossy(&body).into_owned();
        assert!(path.contains("/v1/images/edits") && text.contains("PNG-picture") && text.contains("make it blue") && text.contains("name=\"image\""));
    }
    for wrong in [json!({"model": "a/gpt-image-1", "prompt": "x"}), json!({"model": "a/gpt-image-1", "prompt": "x", "images": ["http://192.168.1.1/a.png"]})] {
        let refused: Value = gw.post("/v1/images/edits", wrong).send().await.unwrap().json().await.unwrap();
        assert_eq!(refused["error"]["code"], "invalid_image");
    }
    // A chat model cannot make pictures; a picture model cannot chat.
    let wrong = gw.post("/v1/chat/completions", json!({"model": "a/dall-e-3"})).send().await.unwrap();
    assert_eq!(wrong.status(), 404);

    let speech = gw.post("/v1/audio/speech", json!({"model": "a/tts-1", "input": "hi", "voice": "nova"})).send().await.unwrap();
    assert_eq!(speech.headers().get("content-type").unwrap(), "audio/mpeg");
    assert_eq!(speech.bytes().await.unwrap(), "ID3audio");
    let voices: Value = gw.get("/v1/audio/voices?model=a/tts-1").send().await.unwrap().json().await.unwrap();
    assert!(voices["data"].as_array().unwrap().iter().any(|v| v["id"] == "nova"));

    let eleven = gw.post("/v1/audio/speech", json!({"model": "el/eleven_v3", "input": "hi", "voice": "v 1"})).send().await.unwrap();
    assert_eq!(eleven.bytes().await.unwrap(), "ID3eleven");
    let (path, headers, _) = seen.last();
    assert_eq!(path, "/v1/text-to-speech/v%201/stream");
    assert_eq!(headers.get("xi-api-key").unwrap(), KEY_B);
    assert!(headers.get("authorization").is_none());
}

#[tokio::test]
async fn sound_is_heard_before_all_of_it_is_made() {
    let (fake_url, _) = start_fake().await;
    let gw = gateway(vec![provider("s", "openai", &format!("{fake_url}/v1/slow"), &[("tts-1", &["tts"])])], &[("s", KEY_A)], false).await;
    let mut speech = gw.post("/v1/audio/speech", json!({"model": "s/tts-1", "input": "hi", "voice": "nova"})).send().await.unwrap();
    assert_eq!(speech.headers().get("content-type").unwrap(), "audio/mpeg");
    let first = tokio::time::timeout(std::time::Duration::from_secs(5), speech.chunk()).await.expect("the first part comes at once");
    assert_eq!(first.unwrap().unwrap(), "first");
    // Pal Engine gets it whole, with its length.
    let gw = start_gateway(vec![provider("a", "openai", &format!("{fake_url}/v1"), &[("tts-1", &["tts"])])], &[("a", KEY_A)]).await;
    let speech = gw.post("/v1/audio/speech", json!({"model": "a/tts-1", "input": "hi", "voice": "nova"})).send().await.unwrap();
    assert_eq!(speech.headers().get("content-length").unwrap(), "8");
}

#[tokio::test]
async fn tiktok_voices_speak_long_texts_in_pieces() {
    let (fake_url, seen) = start_fake().await;
    let gw = start_gateway(vec![provider("tt", "tiktok", &fake_url, &[("tiktok", &["tts"])])], &[]).await;
    let say = |text: &str, voice: &str, format: &str| {
        gw.post("/v1/audio/speech", json!({"model": "tt/tiktok", "input": text, "voice": voice, "response_format": format})).send()
    };

    let long = "One sentence of a story. ".repeat(30);
    let answer = say(&long, "en_us_001", "mp3").await.unwrap();
    assert_eq!(answer.status(), 200);
    assert_eq!(answer.headers().get("content-type").unwrap(), "audio/mpeg");
    let audio = answer.text().await.unwrap();
    assert!(seen.count() > 1, "one request holds 300 bytes at most");
    assert_eq!(audio.replace("][", " ").trim_matches(['[', ']']).trim(), long.trim(), "whole and in order");
    let (_, headers, body) = seen.last();
    assert!(headers.get("authorization").is_none());
    assert_eq!(serde_json::from_slice::<Value>(&body).unwrap()["voice"], "en_us_001");

    // It makes mp3 only: a program that wants wav gets that, marked as what it is.
    assert_eq!(say("hi", "en_us_001", "wav").await.unwrap().headers().get("content-type").unwrap(), "audio/mpeg");
    assert_eq!(say("hi", "en_us_001", "pcm").await.unwrap().status(), 400);
    assert_eq!(say("hi", "", "mp3").await.unwrap().status(), 400);
    let gone: Value = say("hi", "en_us_gone", "mp3").await.unwrap().json().await.unwrap();
    assert!(gone["error"]["message"].as_str().unwrap().contains("No such voice"), "{gone}");

    let before = seen.count();
    let voices: Value = gw.get("/v1/audio/voices?model=tt/tiktok").send().await.unwrap().json().await.unwrap();
    let voices = voices["data"].as_array().unwrap();
    assert!(voices.iter().any(|v| v["id"] == "en_us_001" && v["language"] == "en-US" && v["gender"] == "female"));
    let models: Value = gw.get("/v1/models").send().await.unwrap().json().await.unwrap();
    assert!(models["data"].as_array().unwrap().iter().any(|m| m["id"] == "tt/tiktok"));
    assert_eq!(seen.count(), before, "lists cost the service nothing");
}

#[tokio::test]
async fn the_voices_of_every_model_are_listed_by_language() {
    let (fake_url, _) = start_fake().await;
    let nobody = "http://127.0.0.1:9/v1";
    let gw = gateway(vec![
        provider("tt", "tiktok", &fake_url, &[("tiktok", &["tts"])]),
        provider("a", "openai", &format!("{fake_url}/v1"), &[("tts-1", &["tts"]), ("tts-1-hd", &["tts"]), ("gpt-9", &["chat"])]),
        provider("el", "elevenlabs", nobody, &[("eleven_v3", &["tts"])]),
        provider("off", "tiktok", &fake_url, &[("tiktok", &[])]),
    ], &[("a", KEY_A), ("el", KEY_B)], false).await;
    let ask = |path: &'static str| { let request = gw.get(path).send(); async { request.await.unwrap().json::<Value>().await.unwrap() } };
    let german = ask("/v1/hub/voices?language=de-DE").await;
    let list = german["data"].as_array().unwrap();
    let of = |model: &str| list.iter().filter(|v| v["model"] == model).collect::<Vec<_>>();
    assert!(!of("tt/tiktok").is_empty() && of("tt/tiktok").iter().all(|v| v["languages"] == json!(["de"]) && v["free"] == true), "{german}");
    // OpenAI does not say what its voices speak: they stay, once for the account.
    assert!(of("a/tts-1").iter().any(|v| v["id"] == "nova" && v["languages"].is_null()));
    assert!(of("a/tts-1-hd").is_empty() && of("off/tiktok").is_empty());
    // One that does not answer takes nothing from the others.
    assert_eq!(german["silent"][0]["model"], "el/eleven_v3");
    assert!(ask("/v1/hub/voices").await["data"].as_array().unwrap().len() > list.len());
}

#[tokio::test]
async fn a_busy_provider_is_tried_again_but_a_failed_request_is_not() {
    let (fake_url, seen) = start_fake().await;
    let gw = start_gateway(
        vec![provider("a", "custom", &format!("{fake_url}/v1"), &[("busy", &["chat"]), ("broken", &["chat"])])],
        &[],
    )
    .await;
    let answer: Value = gw.post("/v1/chat/completions", json!({"model": "a/busy"})).send().await.unwrap().json().await.unwrap();
    assert_eq!(answer["tries"], 2);
    let before = seen.count();
    let failed = gw.post("/v1/chat/completions", json!({"model": "a/broken"})).send().await.unwrap();
    assert_eq!(failed.status(), 502);
    assert_eq!(seen.count(), before + 1, "a 500 may have run the request: never sent twice");
}

#[tokio::test]
async fn the_purpose_goes_to_own_servers_only() {
    let (fake_url, seen) = start_fake().await;
    let base = format!("{fake_url}/v1");
    let gw = start_gateway(
        vec![
            provider("own", "lmstudio-local", &base, &[("m1", &["chat"])]),
            provider("cloud", "openai", &base, &[("m1", &["chat"])]),
        ],
        &[("cloud", KEY_B)],
    )
    .await;
    let send = |model: &str, purpose: &str| {
        gw.post("/v1/chat/completions", json!({"model": model, "messages": []})).header("X-Pal-Purpose", purpose.to_string()).send()
    };

    assert_eq!(send("own/m1", "summary").await.unwrap().status(), 200);
    assert_eq!(seen.last().1.get("x-pal-purpose").unwrap(), "summary");

    assert_eq!(send("cloud/m1", "summary").await.unwrap().status(), 200);
    assert!(seen.last().1.get("x-pal-purpose").is_none());

    // Anything but a short lowercase word is dropped.
    assert_eq!(send("own/m1", "Summary; x=1").await.unwrap().status(), 200);
    assert!(seen.last().1.get("x-pal-purpose").is_none());
}

#[tokio::test]
async fn a_recording_goes_to_the_hearing_model_as_multipart() {
    let (fake_url, seen) = start_fake().await;
    let base = format!("{fake_url}/v1");
    let gw = start_gateway(
        vec![
            provider("own", "tts-server", &base, &[("whisper-large-v3", &["stt"]), ("kokoro", &["tts"])]),
            provider("cloud", "openai", &base, &[("whisper-1", &["stt"])]),
        ],
        &[("cloud", KEY_B)],
    )
    .await;
    let send = |model: &str| {
        gw.client
            .post(format!("{}/v1/audio/transcriptions?model={model}&language=HU&prompt=Suki", gw.url))
            .bearer_auth(TOKEN)
            .header("content-type", "audio/wav")
            .header("X-Pal-Purpose", "transcription")
            .body(b"RIFFfakewav".to_vec())
            .send()
    };

    let reply: Value = send("own/whisper-large-v3").await.unwrap().json().await.unwrap();
    assert_eq!(reply["text"], "szia, hogy vagy?");
    let (path, headers, body) = seen.last();
    assert_eq!(path, "/v1/audio/transcriptions");
    assert!(headers.get("content-type").unwrap().to_str().unwrap().starts_with("multipart/form-data"));
    assert_eq!(headers.get("x-pal-purpose").unwrap(), "transcription");
    let text = String::from_utf8_lossy(&body);
    assert!(text.contains("RIFFfakewav"));
    assert!(text.contains("name=\"model\"\r\n\r\nwhisper-large-v3"));
    assert!(text.contains("name=\"language\"\r\n\r\nhu"));
    assert!(text.contains("name=\"prompt\"\r\n\r\nSuki"));

    // An online account gets its key, not the purpose.
    send("cloud/whisper-1").await.unwrap();
    let (_, headers, _) = seen.last();
    assert_eq!(headers.get("authorization").unwrap(), &format!("Bearer {KEY_B}"));
    assert!(headers.get("x-pal-purpose").is_none());

    // A model not ticked for Hearing is refused.
    let before = seen.count();
    assert_eq!(send("own/kokoro").await.unwrap().status(), 404);
    assert_eq!(seen.count(), before);
}

#[tokio::test]
async fn another_chat_model_takes_the_place_of_the_one_before_it() {
    let seen: Arc<Mutex<Vec<String>>> = Arc::default();
    let note = |State(seen): State<Arc<Mutex<Vec<String>>>>, uri: Uri, Json(body): Json<Value>| async move {
        let what = if uri.path() == "/api/generate" { format!("{} {}", if body["keep_alive"] == 0 { "unload" } else { "load" }, body["model"]) } else { format!("ask {}", body["model"]) };
        seen.lock().unwrap().push(what.replace('"', ""));
        Json(json!({"ok": true}))
    };
    let app = Router::new()
        .route("/api/ps", get(|| async { Json(json!({"models": []})) }))
        .route("/api/tags", get(|| async { Json(json!({"models": [{"name": "a", "size": 1}, {"name": "b", "size": 1}]})) }))
        .route("/api/generate", post(note))
        .route("/v1/{*rest}", post(note))
        .with_state(seen.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = format!("http://127.0.0.1:{}/v1", listener.local_addr().unwrap().port());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

    for on in [true, false] {
        let ollama = provider("o", "ollama-local", &address, &[("a", &["chat"]), ("b", &["chat"]), ("small", &["decision"])]);
        let far = provider("far", "ollama-local", "http://omni-no-such-pc:1/v1", &[("a", &["chat"])]);
        let mut config = Config { providers: vec![far, ollama], ..Config::default() };
        config.settings.make_room = on;
        let path = std::env::temp_dir().join(format!("omni-gw-{}", rand::random::<u64>())).join("config.json");
        save_config(&config, &path).unwrap();
        let state = AppState::new(Arc::new(Store::new(Arc::new(MemoryVault::default()), path, vec![])), None, TOKEN.into(), false).unwrap();
        let gateway = {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let url = format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port());
            tokio::spawn(async move { axum::serve(listener, router(state)).await.unwrap() });
            Gateway { url, client: reqwest::Client::new() }
        };
        seen.lock().unwrap().clear();
        for (path, model) in [("/v1/chat/completions", "o/a"), ("/v1/systemone", "o/small"), ("/v1/chat/completions", "o/b"), ("/v1/chat/completions", "o/b")] {
            let answer = gateway.post(path, json!({"model": model, "messages": []})).send().await.unwrap();
            assert_eq!(answer.status(), 200, "{path} {}", answer.text().await.unwrap());
        }
        // The one on another computer has its own card: nothing here leaves or is loaded for it.
        let _ = gateway.post("/v1/chat/completions", json!({"model": "far/a", "messages": []})).send().await.unwrap();
        let list = seen.lock().unwrap().join(", ");
        assert_eq!(list, if on { "load a, ask a, load small, ask small, unload a, load b, ask b, ask b" } else { "ask a, ask small, ask b, ask b" });
    }
}

#[tokio::test]
async fn while_comfyui_makes_something_the_others_leave_and_then_they_come_back() {
    #[derive(Default)]
    struct Card { loaded: Vec<String>, log: Vec<String> }
    type Fake = Arc<Mutex<Card>>;
    let app = Router::new()
        .route("/api/ps", get(|State(s): State<Fake>| async move { Json(json!({"models": s.lock().unwrap().loaded.iter().map(|m| json!({"name": m, "size_vram": 5})).collect::<Vec<_>>()})) }))
        .route("/api/tags", get(|| async { Json(json!({"models": [{"name": "a", "size": 1}, {"name": "b", "size": 1}, {"name": "small", "size": 1}]})) }))
        .route("/api/generate", post(|State(s): State<Fake>, Json(body): Json<Value>| async move {
            let (mut s, model, out) = (s.lock().unwrap(), body["model"].as_str().unwrap().to_string(), body["keep_alive"] == 0);
            s.loaded.retain(|m| *m != model);
            if !out { s.loaded.push(model.clone()); }
            s.log.push(format!("{} {model}", if out { "unload" } else { "load" }));
            Json(json!({"ok": true}))
        }))
        .route("/v1/{*rest}", post(|| async { Json(json!({"ok": true})) }));
    let fake = Fake::default();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = format!("http://127.0.0.1:{}/v1", listener.local_addr().unwrap().port());
    let app = app.with_state(fake.clone());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let ollama = provider("o", "ollama-local", &address, &[("a", &["chat"]), ("b", &["chat"]), ("small", &["decision"])]);
    let (comfy, far) = (provider("c", "comfyui", "http://127.0.0.1:1", &[]), provider("c2", "comfyui", "http://omni-no-such-pc:1", &[]));
    let path = std::env::temp_dir().join(format!("omni-gw-{}", rand::random::<u64>())).join("config.json");
    save_config(&Config { providers: vec![ollama, comfy.clone(), far.clone()], ..Config::default() }, &path).unwrap();
    let state = AppState::new(Arc::new(Store::new(Arc::new(MemoryVault::default()), path, vec![])), None, TOKEN.into(), false).unwrap();
    let gateway = {
        let (listener, state) = (tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap(), state.clone());
        let url = format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port());
        tokio::spawn(async move { axum::serve(listener, router(state)).await.unwrap() });
        Gateway { url, client: reqwest::Client::new() }
    };
    let ask = |path: &'static str, model: &'static str| { let q = gateway.post(path, json!({"model": model, "messages": []})); async move { assert_eq!(q.send().await.unwrap().status(), 200) } };
    let log = || std::mem::take(&mut fake.lock().unwrap().log).join(", ");
    ask("/v1/chat/completions", "o/a").await;
    ask("/v1/systemone", "o/small").await;
    assert_eq!(log(), "load a, load small");

    // One that draws on another computer needs nothing from this card.
    assert!(crate::room::lend(&state, &far).await.is_none());
    let first = crate::room::lend(&state, &comfy).await;
    let second = crate::room::lend(&state, &comfy).await;
    assert_eq!(log(), "unload a, unload small");
    drop(first);
    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    assert_eq!(log(), "", "another one is still being made");
    drop(second);
    // A question right after it does not load it a second time.
    ask("/v1/chat/completions", "o/a").await;
    assert_eq!(log(), "load a, load small");

    // Somebody went on with another model meanwhile: the room is theirs.
    let card = crate::room::lend(&state, &comfy).await;
    ask("/v1/chat/completions", "o/b").await;
    log();
    drop(card);
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    assert_eq!(log(), "");
}

#[tokio::test]
async fn a_program_can_have_its_words_improved_and_go_on_from_its_last_picture() {
    let (fake_url, seen) = start_fake().await;
    let all = || vec![provider("a", "openai", &format!("{fake_url}/v1"), &[("gpt-image-1", &["images"]), ("writer", &["chat"])])];
    // Pal Engine gets what it always got.
    let pal = start_gateway(all(), &[("a", KEY_A)]).await;
    assert_eq!(pal.post("/v1/hub/improve", json!({"text": "x"})).send().await.unwrap().status(), 404);
    let old: Value = pal.post("/v1/images/generations", json!({"model": "a/gpt-image-1", "prompt": "a kar", "improve": true})).send().await.unwrap().json().await.unwrap();
    assert_eq!(old["data"], json!([{"b64_json": "aGk="}]));

    let uses = [("chat", "a/writer"), ("images", "a/gpt-image-1")].map(|(ability, model)| (ability.to_string(), vec![model.to_string()])).into();
    let gw = gateway_of(Config { providers: all(), uses, ..Config::default() }, &[("a", KEY_A)], false).await;
    let said: Value = gw.post("/v1/hub/improve", json!({"text": "mak the car red", "for": "change"})).send().await.unwrap().json().await.unwrap();
    assert_eq!((said["text"].as_str(), said["model"].as_str()), (Some("Make the car red"), Some("a/writer")), "{said}");
    assert_eq!(gw.post("/v1/hub/improve", json!({"text": "x", "for": "cake"})).send().await.unwrap().status(), 400);

    let ask = |path: &'static str, body: Value| { let request = gw.post(path, body); async move { let answer = request.send().await.unwrap(); (answer.status().as_u16(), answer.json::<Value>().await.unwrap()) } };
    let early = ask("/v1/images/edits", json!({"prompt": "x", "images": ["last"]})).await;
    assert_eq!((early.0, early.1["error"]["code"].as_str()), (404, Some("picture_not_found")));
    // Without a word the prompt reaches the model as it was written.
    let plain = ask("/v1/images/generations", json!({"prompt": "a kar"})).await.1;
    assert!(plain["data"][0].get("revised_prompt").is_none());
    assert!(String::from_utf8_lossy(&seen.last().2).contains("a kar"));

    let id = plain["data"][0]["id"].as_str().unwrap().to_string();
    for name in ["last", &id] {
        let (status, made) = ask("/v1/images/edits", json!({"prompt": "mak the car red", "images": [name], "improve": true})).await;
        assert_eq!((status, made["data"][0]["revised_prompt"].as_str()), (200, Some("Make the car red. Keep everything else exactly as it is in the picture.")));
        let sent = String::from_utf8_lossy(&seen.last().2).to_string();
        assert!(sent.contains("Make the car red. Keep") && !sent.contains("improve"), "{sent}");
    }
}
