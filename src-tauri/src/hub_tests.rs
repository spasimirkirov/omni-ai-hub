//! The gateway of the app end to end: apps with their own keys and permissions, names with several
//! models behind them, every kind of model, and statistics that never hold what was said.
//!
//! The fake provider does what the model's name says: "s503" answers 503, "cut" breaks off, …

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use axum::body::{Body, Bytes};
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use axum::routing::any;
use axum::{Json, Router};
use serde_json::{json, Value};

use crate::config::{sha256_hex, Alias, AliasTarget, AppEntry, Config, ModelEntry, Price, Provider};
use crate::server::{router, AppState, Shared};
use crate::store::{save_config, Store};
use crate::upstream::UpstreamError;
use crate::usage::{Filter, Row, Usage};
use crate::vault::MemoryVault;

const SECRET: &str = "zebra-secret-content";
const KEY: &str = "omni-test-key-of-the-first-app";

#[derive(Clone, Default)]
struct Seen(Arc<Mutex<Vec<(String, HeaderMap, Bytes)>>>);

impl Seen {
    fn models(&self) -> Vec<String> {
        let all = std::mem::take(&mut *self.0.lock().unwrap());
        all.iter().map(|(_, _, b)| serde_json::from_slice::<Value>(b).unwrap_or_default()["model"].as_str().unwrap_or("").into()).collect()
    }
    fn last(&self) -> (String, HeaderMap, Bytes) {
        self.0.lock().unwrap().last().cloned().unwrap()
    }
}

async fn fake(State(seen): State<Seen>, uri: Uri, headers: HeaderMap, body: Bytes) -> Response {
    seen.0.lock().unwrap().push((uri.path().to_string(), headers, body.clone()));
    let request: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
    let model = request["model"].as_str().unwrap_or("").to_string();
    if let Some(status) = model.strip_prefix('s').and_then(|s| s.parse::<u16>().ok()) {
        let wait = [("retry-after", "60")];
        return (StatusCode::from_u16(status).unwrap(), wait, Json(json!({"error": {"message": SECRET}}))).into_response();
    }
    let usage = json!({"prompt_tokens": 1000, "completion_tokens": 100});
    match uri.path() {
        "/v1/chat/completions" if model == "cut" => {
            let parts = futures_util::stream::unfold(0, |n| async move {
                match n {
                    0 => Some((Ok("data: {\"choices\":[{\"delta\":{\"content\":\"a\"}}]}\n\n"), 1)),
                    1 => {
                        tokio::time::sleep(std::time::Duration::from_millis(150)).await;
                        Some((Err(std::io::Error::other("cut")), 2))
                    }
                    _ => None,
                }
            });
            ([("content-type", "text/event-stream")], Body::from_stream(parts)).into_response()
        }
        "/v1/chat/completions" if request["stream"] == true => {
            let extra = if request["stream_options"]["include_usage"] == true {
                format!("data: {}\n\n", json!({"choices": [], "usage": usage}))
            } else {
                String::new()
            };
            let text = format!("data: {}\n\n{extra}data: [DONE]\n\n", json!({"choices": [{"delta": {"content": SECRET}}]}));
            ([("content-type", "text/event-stream")], text).into_response()
        }
        "/v1/chat/completions" => {
            Json(json!({"choices": [{"message": {"content": SECRET}}], "usage": usage, "answered": model})).into_response()
        }
        "/v1/images/generations" if model == "far" => Json(json!({"data": [{"url": "https://127.0.0.1:1/x.png"}]})).into_response(),
        "/v1/messages/count_tokens" if model == "own" => StatusCode::NOT_FOUND.into_response(),
        "/v1/audio/speech" => ([("content-type", "audio/pcm")], "pcm").into_response(),
        "/v1/images/generations" => Json(json!({"data": [{"b64_json": "aGk="}]})).into_response(),
        "/v1/audio/transcriptions" => {
            let form = String::from_utf8_lossy(&body);
            if form.contains("\r\n\r\nsrt\r\n") {
                ([("content-type", "text/plain")], "1\n00:00:00,000").into_response()
            } else {
                Json(json!({"text": SECRET})).into_response()
            }
        }
        "/v1/videos" => (StatusCode::ACCEPTED, Json(json!({"id": "up/1", "status": "pending", "polling_url": "https://evil.example/x"}))).into_response(),
        "/v1/videos/up%2F1" => Json(json!({"id": "up/1", "status": "completed", "usage": {"cost": 0.25}, "unsigned_urls": ["x"]})).into_response(),
        "/v1/videos/up%2F1/content" => ([("content-type", "video/mp4")], "mp4data").into_response(),
        path => Json(json!({"path": path, "sent": request, "usage": {"input_tokens": 7, "output_tokens": 3}})).into_response(),
    }
}

struct Hub {
    url: String,
    state: Shared,
    usage: Arc<Usage>,
    seen: Seen,
    dir: PathBuf,
    client: reqwest::Client,
}

fn provider(id: &str, preset: &str, base: &str, models: &[(&str, &str)]) -> Provider {
    let entry = |(id, services): &(&str, &str)| ModelEntry {
        id: id.to_string(),
        services: services.split(' ').map(String::from).collect(),
        // $1 in and $2 out per million tokens
        price: Some(Price { input: 1_000_000, output: 2_000_000, cached: None }),
        manual: false,
        off: vec![],
        privacy: String::new(),
    };
    Provider {
        id: id.into(),
        name: id.to_uppercase(),
        base_url: base.into(),
        kind: "llm".into(),
        preset: preset.into(),
        models: models.iter().map(entry).collect(),
        ..Default::default()
    }
}

fn alias(name: &str, targets: &[&str]) -> Alias {
    Alias { name: name.into(), spread: false, targets: targets.iter().map(|m| AliasTarget { model: m.to_string(), weight: 1 }).collect() }
}

fn app(id: &str, key: &str) -> AppEntry {
    AppEntry { id: id.into(), name: id.into(), key_sha256: sha256_hex(key), enabled: true, ..Default::default() }
}

async fn serve(app: Router) -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    url
}

const CHATS: &[(&str, &str)] = &[
    ("ok", "chat"), ("ok2", "chat"), ("eye", "chat vision"), ("cut", "chat"), ("s400", "chat"), ("s401", "chat"), ("s404", "chat"),
    ("s422", "chat"), ("s429", "chat"), ("s500", "chat"), ("s503", "chat"), ("img", "images"), ("img2", "images"), ("s502", "images"),
    ("s402", "images"), ("emb", "embeddings"), ("rank", "rerank"), ("jev", "decision"), ("whisper", "stt"), ("film", "video"),
];

async fn start(change: impl FnOnce(&mut Config, &str)) -> Hub {
    let seen = Seen::default();
    let fake_url = serve(Router::new().fallback(any(fake)).with_state(seen.clone())).await;
    let base = format!("{fake_url}/v1");
    let mut config = Config { providers: vec![provider("a", "openai", &base, CHATS)], apps: vec![app("first", KEY)], ..Default::default() };
    change(&mut config, &base);
    let dir = std::env::temp_dir().join(format!("omni-hub-{}", rand::random::<u64>()));
    save_config(&config, &dir.join("config.json")).unwrap();
    let keys: Vec<(&str, &str)> = config.providers.iter().map(|p| (p.id.as_str(), "sk-provider-key-1234")).collect();
    let store = Arc::new(Store::new(Arc::new(MemoryVault::with(&keys)), dir.join("config.json"), vec![]));
    let usage = Arc::new(Usage::new(dir.join("usage.db")));
    let state = AppState::new(store, Some(usage.clone()), "p".repeat(40), false).unwrap();
    Hub { url: serve(router(state.clone())).await, state, usage, seen, dir, client: reqwest::Client::new() }
}

impl Hub {
    async fn ask_as(&self, key: &str, path: &str, body: Value) -> (u16, HeaderMap, Value) {
        let r = self.client.post(format!("{}{path}", self.url)).bearer_auth(key).json(&body).send().await.unwrap();
        (r.status().as_u16(), r.headers().clone(), r.json().await.unwrap_or(Value::Null))
    }
    async fn ask(&self, path: &str, body: Value) -> (u16, HeaderMap, Value) {
        self.ask_as(KEY, path, body).await
    }
    async fn chat(&self, model: &str) -> (u16, HeaderMap, Value) {
        self.ask("/v1/chat/completions", json!({"model": model, "messages": [{"role": "user", "content": SECRET}]})).await
    }
    async fn ids(&self, key: &str) -> Vec<String> {
        let list: Value = self.client.get(format!("{}/v1/models", self.url)).bearer_auth(key).send().await.unwrap().json().await.unwrap();
        list["data"].as_array().unwrap().iter().map(|m| m["id"].as_str().unwrap().into()).collect()
    }
    fn rows(&self) -> Vec<Row> {
        self.usage.flush();
        self.usage.recent(100, "", "").unwrap()
    }
}

#[tokio::test]
async fn an_app_needs_its_own_key_and_gets_only_what_it_may_use() {
    let hub = start(|c, _| {
        c.aliases = vec![alias("fast", &["a/ok"]), alias("other", &["a/ok2"])];
        c.apps.push(AppEntry { services: Some(vec!["chat".into()]), ..app("chats", "omni-chats") });
        c.apps.push(AppEntry { models: Some(vec!["fast".into(), "a/ok2".into()]), ..app("two", "omni-two") });
        c.apps.push(AppEntry { enabled: false, ..app("off", "omni-off") });
    })
    .await;
    for wrong in ["", "omni-wrong", "sk-provider-key-1234"] {
        assert_eq!(hub.ask_as(wrong, "/v1/chat/completions", json!({"model": "a/ok"})).await.0, 401, "{wrong}");
    }
    assert_eq!(hub.ask_as("omni-off", "/v1/chat/completions", json!({"model": "a/ok"})).await.2["error"]["code"], "app_disabled");
    // Claude Code sends x-api-key.
    let header = hub.client.get(format!("{}/v1/models", hub.url)).header("x-api-key", KEY).send().await.unwrap();
    assert_eq!(header.status(), 200);
    let page = hub.client.get(format!("{}/v1/models", hub.url)).bearer_auth(KEY).header("Origin", "http://localhost:3000").send().await.unwrap();
    assert_eq!(page.status(), 403);

    let picture = json!({"model": "a/img", "prompt": "x"});
    assert_eq!(hub.ask("/v1/images/generations", picture.clone()).await.0, 200);
    let (status, _, body) = hub.ask_as("omni-chats", "/v1/images/generations", picture).await;
    assert_eq!((status, &body["error"]["code"]), (403, &json!("not_allowed")));
    assert!(!hub.ids("omni-chats").await.contains(&"a/img".to_string()));

    assert_eq!(hub.ids("omni-two").await, ["fast", "a/ok2"]);
    assert_eq!(hub.ask_as("omni-two", "/v1/chat/completions", json!({"model": "fast"})).await.0, 200);
    for denied in ["a/ok", "ok", "other"] {
        assert_eq!(hub.ask_as("omni-two", "/v1/chat/completions", json!({"model": denied})).await.0, 403, "{denied}");
    }
}

#[tokio::test]
async fn every_failure_goes_on_or_stops_as_the_table_says() {
    let hub = start(|c, _| {
        for status in ["s400", "s422", "s401", "s404", "s429", "s503", "s500"] {
            c.aliases.push(alias(&format!("x{status}"), &[&format!("a/{status}"), "a/ok"]));
        }
        c.providers.push(provider("down", "custom", "http://127.0.0.1:1/v1", &[("m", "chat")]));
        c.aliases.push(alias("xdown", &["down/m", "a/ok"]));
        c.aliases.push(alias("pay-twice", &["a/s502", "a/img"]));
        c.aliases.push(alias("no-money", &["a/s402", "a/img"]));
        c.aliases.push(alias("sees", &["a/ok", "a/eye"]));
        c.aliases.push(alias("blind", &["a/ok"]));
    })
    .await;
    for wrong in ["s400", "s422"] {
        assert_eq!(hub.chat(&format!("x{wrong}")).await.0, wrong[1..].parse::<u16>().unwrap());
        assert_eq!(hub.seen.models(), [wrong], "the request is wrong everywhere");
    }
    for fails in ["s401", "s404", "s429", "s503", "s500"] {
        let (status, headers, body) = hub.chat(&format!("x{fails}")).await;
        assert_eq!((status, body["answered"].as_str()), (200, Some("ok")), "{fails}");
        assert_eq!((headers["x-omni-model"].to_str().unwrap(), headers["x-omni-attempts"].to_str().unwrap()), ("a/ok", "2"));
        assert_eq!(hub.seen.models(), [fails, "ok"]);
        // The one that failed rests: the next request goes straight to the other.
        hub.chat(&format!("x{fails}")).await;
        assert_eq!(hub.seen.models(), ["ok"], "{fails}");
    }
    assert_eq!(hub.chat("xdown").await.0, 200);
    hub.seen.models();
    // A picture that may have been made is not paid for twice; one that surely was not goes on.
    assert_eq!(hub.ask("/v1/images/generations", json!({"model": "pay-twice", "prompt": "x"})).await.0, 502);
    assert_eq!(hub.seen.models(), ["s502"]);
    assert_eq!(hub.ask("/v1/images/generations", json!({"model": "no-money", "prompt": "x"})).await.0, 200);
    assert_eq!(hub.seen.models(), ["s402", "img"]);
    // A model named directly is never swapped, and keeps being asked.
    for _ in 0..2 {
        assert_eq!(hub.chat("a/s500").await.0, 502);
        assert_eq!(hub.seen.models(), ["s500"]);
    }
    let picture = json!([{"role": "user", "content": [{"type": "image_url", "image_url": {"url": "data:,"}}]}]);
    assert_eq!(hub.ask("/v1/chat/completions", json!({"model": "sees", "messages": picture})).await.0, 200);
    assert_eq!(hub.seen.models(), ["eye"]);
    let (status, _, body) = hub.ask("/v1/chat/completions", json!({"model": "blind", "messages": picture})).await;
    assert_eq!((status, &body["error"]["code"]), (400, &json!("unsupported_input")));
    assert!(hub.state.health.list().iter().any(|t| t.model == "a/s401" && t.code == "invalid_api_key"));
}

#[tokio::test]
async fn a_stream_that_has_begun_is_never_moved() {
    let hub = start(|c, _| c.aliases.push(alias("x", &["a/cut", "a/ok"]))).await;
    let r = hub.client.post(format!("{}/v1/chat/completions", hub.url)).bearer_auth(KEY).json(&json!({"model": "x", "stream": true})).send().await.unwrap();
    assert_eq!(r.status(), 200);
    assert!(r.text().await.is_err(), "the program must notice that the answer is not whole");
    assert_eq!(hub.seen.models(), ["cut"]);
    let row = &hub.rows()[0];
    assert_eq!((row.error.as_str(), row.cost_nano), ("stream_cut", None));
}

#[tokio::test]
async fn an_unknown_model_is_an_error_and_a_question() {
    let hub = start(|c, base| c.providers.push(provider("b", "custom", base, &[("ok2", "chat"), ("only/here", "chat")]))).await;
    for unknown in ["gpt-9", "zzz/m", "a/none"] {
        let (status, _, _) = hub.chat(unknown).await;
        assert!((400..=404).contains(&status), "{unknown}");
    }
    assert_eq!(hub.state.unknown().iter().map(|u| u.model.as_str()).collect::<Vec<_>>(), ["a/none", "zzz/m", "gpt-9"]);
    assert_eq!(hub.state.unknown()[0].app, "first");
    assert!(hub.seen.models().is_empty());
    // Without the provider: only when exactly one provider has a model of this name.
    assert_eq!(hub.chat("ok").await.0, 200);
    assert_eq!(hub.chat("only/here").await.0, 200);
    assert_ne!(hub.chat("ok2").await.0, 200);
    let one: Value = hub.client.get(format!("{}/v1/models/a/ok", hub.url)).bearer_auth(KEY).send().await.unwrap().json().await.unwrap();
    assert_eq!(one["id"], "a/ok");
}

#[tokio::test]
async fn embeddings_reranking_and_decisions_reach_the_right_address() {
    let hub = start(|c, base| {
        let root = base.trim_end_matches("/v1");
        c.providers.push(provider("co", "cohere", &format!("{root}/compatibility/v1"), &[("rank", "rerank")]));
        c.providers.push(provider("or", "openrouter", base, &[("jev", "decision"), ("pic", "images")]));
        c.providers.push(provider("ts", "typesafe", base, &[("jev", "decision")]));
        c.providers.push(provider("home", "ollama-local", base, &[("tev1", "decision")]));
    })
    .await;
    for (path, model, reached) in [
        ("/v1/embeddings", "a/emb", "/v1/embeddings"),
        ("/v1/rerank", "a/rank", "/v1/rerank"),
        ("/v1/rerank", "co/rank", "/v2/rerank"),
        ("/v1/decisions", "or/jev", "/v1/decisions"),
        ("/v1/systemone", "or/jev", "/v1/decisions"),
        ("/v1/decisions", "ts/jev", "/v1/systemone"),
        ("/v1/decisions", "home/tev1", "/v1/systemone"),
    ] {
        let (status, _, body) = hub.ask(path, json!({"model": model, "query": "q", "input": "i"})).await;
        assert_eq!((status, body["path"].as_str()), (200, Some(reached)), "{path} {model}");
        assert_eq!(body["sent"]["model"], model.split_once('/').unwrap().1);
        assert_eq!(body["sent"]["query"], "q");
    }
    assert_eq!(hub.ask("/v1/embeddings", json!({"model": "a/ok"})).await.0, 404, "a chat model makes no embeddings");
    hub.ask("/v1/images/generations", json!({"model": "or/pic", "prompt": "x"})).await;
    assert_eq!(hub.seen.last().0, "/v1/images");
}

#[tokio::test]
async fn codex_and_claude_code_get_their_own_formats() {
    let hub = start(|c, base| {
        c.providers.push(provider("claude", "anthropic", base, &[("opus", "chat"), ("s429", "chat")]));
        c.providers.push(provider("own", "custom", base, &[("m", "chat")]));
    })
    .await;
    let ask = |path: &'static str, model: &'static str| {
        hub.client.post(format!("{}{path}", hub.url)).header("x-api-key", KEY).header("anthropic-beta", "b1")
            .header("anthropic-version", "2024-01-01").json(&json!({"model": model, "messages": [], "input": []})).send()
    };
    assert_eq!(ask("/v1/messages", "claude/opus").await.unwrap().status(), 200);
    let (path, headers, _) = hub.seen.last();
    assert_eq!(path, "/v1/messages");
    assert_eq!(headers["x-api-key"], "sk-provider-key-1234", "the app's own key never leaves");
    assert!(headers.get("authorization").is_none());
    assert_eq!(headers["anthropic-beta"], "b1");
    assert_eq!(headers["anthropic-version"], "2024-01-01");
    assert_eq!(ask("/v1/messages/count_tokens", "claude/opus").await.unwrap().status(), 200);
    assert_eq!(ask("/v1/responses", "a/ok").await.unwrap().status(), 200);
    assert_eq!(hub.seen.last().0, "/v1/responses");
    assert_eq!(ask("/v1/messages", "own/m").await.unwrap().status(), 200);
    // A provider that has no such format says so, in the program's own shape.
    let refused: Value = ask("/v1/messages", "a/ok").await.unwrap().json().await.unwrap();
    assert_eq!((&refused["type"], &refused["error"]["type"]), (&json!("error"), &json!("invalid_request_error")));
    let busy = ask("/v1/messages", "claude/s429").await.unwrap();
    assert_eq!(busy.status(), 429);
    assert_eq!(busy.json::<Value>().await.unwrap()["error"]["type"], "rate_limit_error");
    let rows = hub.rows();
    assert_eq!(rows.len(), 4, "counting tokens is no request");
    assert_eq!((rows[3].input, rows[3].output), (Some(7), Some(3)));
}

#[tokio::test]
async fn costs_add_up_also_for_a_stream_and_the_limit_stops_the_app() {
    let hub = start(|c, _| c.apps[0].monthly_limit = Some(2_400)).await;
    assert_eq!(hub.chat("a/ok").await.0, 200);
    let stream = |options: Value| {
        let body = json!({"model": "a/ok", "stream": true, "stream_options": options});
        hub.client.post(format!("{}/v1/chat/completions", hub.url)).bearer_auth(KEY).json(&body).send()
    };
    let text = stream(Value::Null).await.unwrap().text().await.unwrap();
    assert!(text.contains(SECRET) && text.ends_with("data: [DONE]\n\n") && !text.contains("usage"), "{text}");
    let rows = hub.rows();
    // 1000 x $1 + 100 x $2 per million = $0.0012 each
    assert!(rows.iter().all(|r| r.cost_nano == Some(1_200_000) && r.input == Some(1000) && r.error.is_empty()), "{rows:?}");
    assert!(rows[0].first_ms.is_some());
    // $0.0024 is spent: the limit is reached.
    let (status, _, body) = hub.chat("a/ok").await;
    assert_eq!((status, &body["error"]["code"]), (402, &json!("monthly_limit")));
    assert_eq!(hub.ids(KEY).await.len(), CHATS.len(), "the list still works");
    let own = hub.ask_as(hub.state.token(), "/v1/chat/completions", json!({"model": "a/ok"})).await;
    assert_eq!(own.0, 200, "another app is not stopped");
    let asked = start(|_, _| {}).await;
    let body = json!({"model": "a/ok", "stream": true, "stream_options": {"include_usage": true}});
    let text = asked.client.post(format!("{}/v1/chat/completions", asked.url)).bearer_auth(KEY).json(&body).send().await.unwrap().text().await.unwrap();
    assert!(text.contains("\"usage\""), "a program that asked for it gets it");
}

#[tokio::test]
async fn nothing_that_was_said_reaches_the_disk() {
    let hub = start(|_, _| {}).await;
    hub.chat("a/ok").await;
    hub.chat("a/s400").await;
    hub.client.post(format!("{}/v1/chat/completions", hub.url)).bearer_auth(KEY)
        .json(&json!({"model": "a/ok", "stream": true, "messages": [{"content": SECRET}]})).send().await.unwrap().text().await.unwrap();
    hub.ask("/v1/images/generations", json!({"model": "a/img", "prompt": SECRET})).await;
    hub.ask("/v1/videos", json!({"model": "a/film", "prompt": SECRET})).await;
    assert_eq!(hub.rows().len(), 5);
    let mut read = 0;
    for file in std::fs::read_dir(&hub.dir).unwrap() {
        let raw = std::fs::read(file.unwrap().path()).unwrap();
        read += raw.len();
        for secret in [SECRET, KEY, "sk-provider-key-1234"] {
            assert!(!raw.windows(secret.len()).any(|w| w == secret.as_bytes()), "{secret}");
        }
    }
    assert!(read > 1000);
}

#[tokio::test]
async fn a_broken_statistics_file_stops_nothing() {
    let hub = start(|c, _| c.apps[0].monthly_limit = Some(1)).await;
    // A folder where the file should be: it can be neither opened nor set aside.
    std::fs::create_dir_all(hub.dir.join("usage.db").join("x")).unwrap();
    assert_eq!(hub.chat("a/ok").await.0, 200);
    assert_eq!(hub.chat("a/ok").await.0, 200);
}

#[tokio::test]
async fn a_video_job_survives_a_restart_and_belongs_to_its_app() {
    let hub = start(|c, _| c.apps.push(app("second", "omni-second"))).await;
    let (status, _, job) = hub.ask("/v1/videos", json!({"model": "a/film", "prompt": "a cat"})).await;
    assert_eq!((status, &job["status"]), (200, &json!("pending")));
    let id = job["id"].as_str().unwrap().to_string();
    assert!(id.starts_with("vid_") && !job.to_string().contains("evil"));
    // The same folder, a new program.
    let vault = Arc::new(MemoryVault::with(&[("a", "sk-provider-key-1234")]));
    let usage = Arc::new(Usage::new(hub.dir.join("usage.db")));
    let state = AppState::new(Arc::new(Store::new(vault, hub.dir.join("config.json"), vec![])), Some(usage), "q".repeat(40), false).unwrap();
    let url = serve(router(state)).await;
    let get = |path: String, key: &'static str| hub.client.get(format!("{url}/v1/videos/{path}")).bearer_auth(key).send();
    assert_eq!(get(id.clone(), "omni-second").await.unwrap().status(), 404);
    assert_eq!(get(format!("{id}/content"), "omni-second").await.unwrap().status(), 404);
    let done: Value = get(id.clone(), KEY).await.unwrap().json().await.unwrap();
    assert_eq!((&done["id"], &done["status"]), (&json!(id), &json!("completed")));
    let film = get(format!("{id}/content"), KEY).await.unwrap();
    assert_eq!(film.headers()["content-type"], "video/mp4");
    assert_eq!(film.bytes().await.unwrap(), "mp4data");
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    let total = hub.usage.report(&Filter { days: 1, ..Default::default() }).unwrap().total;
    assert_eq!((total.cost_nano, total.unknown), (250_000_000, 0));
}

#[tokio::test]
async fn a_recording_comes_as_the_usual_form_too() {
    let hub = start(|_, _| {}).await;
    let send = |format: &'static str, model: &'static str| {
        let file = reqwest::multipart::Part::bytes(b"OggSdata".to_vec()).file_name("a.ogg").mime_str("audio/ogg").unwrap();
        let form = reqwest::multipart::Form::new().text("model", model).text("language", "bg").text("response_format", format).part("file", file);
        hub.client.post(format!("{}/v1/audio/transcriptions", hub.url)).bearer_auth(KEY).multipart(form).send()
    };
    let text: Value = send("json", "a/whisper").await.unwrap().json().await.unwrap();
    assert_eq!(text["text"], SECRET);
    let sent = String::from_utf8_lossy(&hub.seen.last().2).into_owned();
    for part in ["OggSdata", "filename=\"a.ogg\"", "audio/ogg", "\r\n\r\nwhisper\r\n", "\r\n\r\nbg\r\n"] {
        assert!(sent.contains(part), "{part}");
    }
    assert!(send("srt", "a/whisper").await.unwrap().text().await.unwrap().starts_with("1\n00:00"));
    assert_eq!(send("json", "a/ok").await.unwrap().status(), 404);
}

#[tokio::test]
async fn pal_engine_sees_only_what_it_knows() {
    let hub = start(|c, _| c.aliases = vec![alias("fast", &["a/ok"])]).await;
    let vault = Arc::new(MemoryVault::with(&[("a", "sk-provider-key-1234")]));
    let store = Arc::new(Store::new(vault, hub.dir.join("config.json"), vec![]));
    let state = AppState::new(store, Some(hub.usage.clone()), "t".repeat(43), true).unwrap();
    let url = serve(router(state)).await;
    let list: Value = hub.client.get(format!("{url}/v1/models")).bearer_auth("t".repeat(43)).send().await.unwrap().json().await.unwrap();
    let models = list["data"].as_array().unwrap();
    assert!(models.iter().any(|m| m["id"] == "a/ok") && !models.iter().any(|m| m["id"] == "fast"));
    let known = ["chat", "vision", "tts", "images", "stt"];
    assert!(models.iter().all(|m| m["services"].as_array().unwrap().iter().all(|s| known.contains(&s.as_str().unwrap()))));
    assert!(!models.iter().any(|m| ["a/emb", "a/rank", "a/jev", "a/film"].contains(&m["id"].as_str().unwrap())));
    // An app's key opens the app's gateway, not Pal Engine's.
    assert_eq!(hub.client.get(format!("{url}/v1/models")).bearer_auth(KEY).send().await.unwrap().status(), 401);
}

#[tokio::test]
async fn a_picture_that_was_made_is_not_bought_again_when_its_download_fails() {
    let hub = start(|c, base| {
        c.providers.push(provider("b", "custom", base, &[("far", "images")]));
        c.aliases.push(alias("draw", &["b/far", "a/img"]));
    })
    .await;
    assert_eq!(hub.ask("/v1/images/generations", json!({"model": "draw", "prompt": "x"})).await.0, 502);
    assert_eq!(hub.seen.models(), ["far"]);
    assert_eq!(hub.rows()[0].cost_nano, None, "it may have been billed, so its cost is unknown, not 0");
}

#[tokio::test]
async fn a_server_that_cannot_count_tokens_still_gets_the_messages() {
    let hub = start(|c, base| {
        c.providers.push(provider("mine", "custom", base, &[("own", "chat")]));
        c.providers.push(provider("claude", "anthropic", base, &[("opus", "chat")]));
        c.aliases.push(alias("code", &["mine/own", "claude/opus"]));
    })
    .await;
    assert_eq!(hub.ask("/v1/messages/count_tokens", json!({"model": "code", "messages": []})).await.0, 200);
    assert_eq!(hub.seen.models(), ["own", "opus"]);
    assert_eq!(hub.ask("/v1/messages", json!({"model": "code", "messages": []})).await.0, 200);
    assert_eq!(hub.seen.models(), ["own"]);
    assert!(hub.state.health.list().is_empty());
}

#[tokio::test]
async fn an_app_without_vision_sends_no_pictures() {
    let hub = start(|c, _| c.apps.push(AppEntry { services: Some(vec!["chat".into()]), ..app("chats", "omni-chats") })).await;
    let ask = |content: Value| hub.ask_as("omni-chats", "/v1/chat/completions", json!({"model": "a/eye", "messages": [{"role": "user", "content": content}]}));
    assert_eq!(ask(json!("hi")).await.0, 200);
    assert_eq!(ask(json!([{"type": "image_url", "image_url": {"url": "data:,"}}])).await.0, 403);
}

#[tokio::test]
async fn a_request_goes_on_in_the_order_it_was_written() {
    let hub = start(|_, _| {}).await;
    let raw = r#"{"model":"a/ok","messages":[],"response_format":{"schema":{"zeta":1,"alpha":2,"mid":3}}}"#;
    hub.client.post(format!("{}/v1/chat/completions", hub.url)).bearer_auth(KEY).body(raw).send().await.unwrap();
    assert!(String::from_utf8_lossy(&hub.seen.last().2).contains(r#"{"zeta":1,"alpha":2,"mid":3}"#));
}

#[tokio::test]
async fn a_video_is_asked_for_only_where_its_provider_lives_now() {
    let hub = start(|_, _| {}).await;
    let (_, _, job) = hub.ask("/v1/videos", json!({"model": "a/film", "prompt": "x"})).await;
    let elsewhere = Seen::default();
    let moved = serve(Router::new().fallback(any(fake)).with_state(elsewhere.clone())).await;
    hub.state.store.update(|c| { c.providers[0].base_url = format!("{moved}/v1"); Ok(()) }).unwrap();
    let before = hub.seen.0.lock().unwrap().len();
    let status = hub.client.get(format!("{}/v1/videos/{}", hub.url, job["id"].as_str().unwrap())).bearer_auth(KEY).send().await.unwrap();
    assert_eq!(status.status(), 200);
    assert_eq!((hub.seen.0.lock().unwrap().len(), elsewhere.0.lock().unwrap().len()), (before, 1));
}

#[tokio::test]
async fn the_asked_audio_format_comes_back_or_an_error_does() {
    let hub = start(|c, base| c.providers.push(provider("v", "openai", base, &[("say", "tts")]))).await;
    let body = |format: &str| json!({"model": "v/say", "input": "x", "voice": "nova", "response_format": format, "instructions": "softly"});
    let (status, headers, _) = hub.ask("/v1/audio/speech", body("pcm")).await;
    assert_eq!((status, headers["content-type"].to_str().unwrap()), (200, "audio/pcm"));
    let sent: Value = serde_json::from_slice(&hub.seen.last().2).unwrap();
    assert_eq!((&sent["response_format"], &sent["instructions"]), (&json!("pcm"), &json!("softly")));
    assert_eq!(hub.ask("/v1/audio/speech", body("midi")).await.0, 400);
}

#[tokio::test]
async fn a_program_asks_for_a_key_without_one_and_a_web_page_cannot() {
    let hub = start(|_, _| {}).await;
    let url = format!("{}/connect", hub.url);
    let get = |url: String| async { hub.client.get(url).send().await.unwrap().json::<Value>().await.unwrap() };
    assert_eq!(get(url.clone()).await["app"], "Omni AI Hub");
    let body = json!({"id": "pal-engine", "name": "Something else"});
    let page = hub.client.post(&url).header("Origin", "https://evil.example").json(&body).send().await.unwrap();
    assert_eq!(page.status(), 403);
    assert_eq!(hub.ask_as("", "/connect", json!({"id": "Pal Engine", "name": "x"})).await.2["error"]["code"], "invalid_id");
    assert!(hub.state.requests.waiting().is_empty());

    let (status, _, made) = hub.ask_as("", "/connect", body).await;
    assert_eq!((status, &made["expires_in"]), (202, &json!(300)));
    let waiting = hub.state.requests.waiting();
    // A known program has our name for it, whatever it calls itself.
    assert_eq!((waiting.len(), waiting[0].name.as_str()), (1, "Pal Engine"));
    let mine = format!("{url}/{}", made["request"].as_str().unwrap());
    assert_eq!(get(mine.clone()).await, json!({"status": "waiting"}));
    hub.state.requests.allow(waiting[0].id, "pal-engine".into(), KEY.into());
    assert_eq!(get(mine.clone()).await["api_key"], KEY);
    assert_eq!(get(mine).await, json!({"status": "expired"}));

    // Everything else still needs a key.
    for path in ["/v1/models", "/health", "/connected", "/connect/../v1/models"] {
        assert_eq!(hub.client.get(format!("{}{path}", hub.url)).send().await.unwrap().status(), 401, "{path}");
    }
}

#[tokio::test]
async fn under_pal_engine_nobody_can_ask_to_connect() {
    let hub = start(|_, _| {}).await;
    let state = AppState::new(hub.state.store.clone(), None, "t".repeat(40), true).unwrap();
    let url = format!("{}/connect", serve(router(state.clone())).await);
    assert_eq!(hub.client.get(&url).send().await.unwrap().status(), 401);
    assert_eq!(hub.client.get(&url).bearer_auth("t".repeat(40)).send().await.unwrap().status(), 404);
}

fn uses(config: &mut Config, ability: &str, models: &[&str]) {
    config.uses.insert(ability.into(), models.iter().map(|m| m.to_string()).collect());
}

fn picture() -> Value {
    json!([{"type": "image_url", "image_url": {"url": "data:,"}}])
}

#[tokio::test]
async fn without_a_model_the_chosen_one_answers_and_a_named_one_overrides_it() {
    let hub = start(|c, _| {
        uses(c, "chat", &["a/ok"]);
        uses(c, "vision", &["a/eye"]);
        uses(c, "decision", &["a/ok2"]);
        uses(c, "embeddings", &["a/emb"]);
    })
    .await;
    let say = |model: Value, content: Value| hub.ask("/v1/chat/completions", json!({"model": model, "messages": [{"role": "user", "content": content}]}));
    let (status, headers, _) = hub.ask("/v1/chat/completions", json!({"messages": []})).await;
    assert_eq!((status, headers["x-omni-model"].to_str().unwrap()), (200, "a/ok"));
    for (model, content, status) in [
        (json!(""), json!("hi"), 200), (json!("chat"), json!("hi"), 200), (json!("decision"), json!("hi"), 200),
        (json!("chat"), picture(), 200), (json!("vision"), json!("hi"), 200), (json!("a/ok2"), json!("hi"), 200),
        (json!("gpt-9"), json!("hi"), 400), (json!("tts"), json!("hi"), 404),
    ] {
        assert_eq!(say(model.clone(), content).await.0, status, "{model}");
    }
    assert_eq!(hub.ask("/v1/embeddings", json!({"input": "x"})).await.0, 200);
    assert_eq!(hub.seen.models(), ["ok", "ok", "ok", "ok2", "eye", "eye", "ok2", "emb"]);
    let (status, _, error) = hub.ask("/v1/rerank", json!({"query": "x", "documents": ["y"]})).await;
    assert!(status == 404 && error["error"]["message"].as_str().unwrap().contains("No model is chosen for rerank"), "{error}");
}

#[tokio::test]
async fn a_picture_needs_a_model_that_sees() {
    let ask = json!({"messages": [{"role": "user", "content": picture()}]});
    let hub = start(|c, _| uses(c, "chat", &["a/ok"])).await;
    assert_eq!(hub.ask("/v1/chat/completions", ask.clone()).await.0, 400);
    assert!(hub.seen.models().is_empty());
    let hub = start(|c, _| uses(c, "chat", &["a/eye"])).await;
    assert_eq!(hub.ask("/v1/chat/completions", ask).await.0, 200);
}

#[tokio::test]
async fn a_backup_answers_only_when_it_was_chosen_and_only_what_the_program_may_use() {
    let limited = |c: &mut Config| c.apps.push(AppEntry { models: Some(vec!["a/ok2".into()]), ..app("some", "omni-some") });
    let hub = start(|c, _| {
        limited(c);
        uses(c, "chat", &["a/s503", "a/ok2"]);
    })
    .await;
    assert_eq!(hub.ask("/v1/chat/completions", json!({"messages": []})).await.0, 200);
    assert_eq!(hub.seen.models().last().unwrap(), "ok2");
    assert_eq!(hub.ask_as("omni-some", "/v1/chat/completions", json!({"messages": []})).await.0, 200);
    let hub = start(|c, _| {
        limited(c);
        uses(c, "chat", &["a/ok"]);
    })
    .await;
    assert_eq!(hub.ask_as("omni-some", "/v1/chat/completions", json!({"messages": []})).await.0, 403);
    let hub = start(|c, _| uses(c, "chat", &["a/s503"])).await;
    assert_ne!(hub.ask("/v1/chat/completions", json!({"messages": []})).await.0, 200);
    assert!(hub.seen.models().iter().all(|m| m == "s503"));
}

#[tokio::test]
async fn a_connected_program_that_remembers_a_model_that_is_gone_gets_the_one_in_use() {
    let hub = start(|c, _| {
        c.settings.one_choice = true;
        uses(c, "chat", &["a/s503", "a/ok2"]);
        uses(c, "vision", &["a/eye"]);
        uses(c, "embeddings", &["a/emb"]);
        c.apps.push(AppEntry { program: Some("pal".into()), ..app("pal", "omni-pal") });
        c.apps.push(AppEntry { program: Some("small".into()), models: Some(vec!["a/ok".into()]), ..app("small", "omni-small") });
    })
    .await;
    let say = |key: &'static str, model: &'static str, content: Value| hub.ask_as(key, "/v1/chat/completions", json!({"model": model, "messages": [{"role": "user", "content": content}]}));
    for gone in ["a/none", "zzz/m"] {
        let (status, headers, _) = say("omni-pal", gone, json!("hi")).await;
        assert_eq!((status, headers["x-omni-model"].to_str().unwrap()), (200, "a/ok2"), "{gone}");
    }
    assert_eq!(say("omni-pal", "a/none", picture()).await.1["x-omni-model"], "a/eye");
    assert_eq!(say("omni-pal", "a/ok", json!("hi")).await.1["x-omni-model"], "a/ok", "one that is there is never swapped");
    // A key without a program, what the program may not use, and vectors of another model: still an error.
    assert_eq!(say(KEY, "a/none", json!("hi")).await.0, 404);
    assert_eq!(say("omni-small", "a/none", json!("hi")).await.0, 404);
    assert_eq!(hub.ask_as("omni-pal", "/v1/embeddings", json!({"model": "a/none", "input": "x"})).await.0, 404);
}

#[tokio::test]
async fn a_name_of_the_users_own_wins_over_an_ability() {
    let hub = start(|c, _| {
        uses(c, "chat", &["a/ok"]);
        c.aliases.push(alias("chat", &["a/ok2"]));
    })
    .await;
    assert_eq!(hub.chat("chat").await.0, 200);
    assert_eq!(hub.seen.models(), ["ok2"]);
    assert_eq!(hub.ids(KEY).await.iter().filter(|id| *id == "chat").count(), 1);
}

#[tokio::test]
async fn providers_and_their_models_are_found_by_name() {
    let hub = start(|c, base| {
        c.providers.push(provider("home", "lmstudio-local", base, &[("Qwen4-35B", "chat vision")]));
        c.providers.push(provider("far", "openai", "https://api.example.com/v1", &[("cloudy", "chat")]));
        c.apps.push(AppEntry { models: Some(vec!["a/ok".into()]), ..app("some", "omni-some") });
        uses(c, "chat", &["home/Qwen4-35B"]);
    })
    .await;
    let get = |key: &'static str, path: &'static str| {
        let request = hub.client.get(format!("{}{path}", hub.url)).bearer_auth(key);
        async move { request.send().await.unwrap().json::<Value>().await.unwrap() }
    };
    let all = get(KEY, "/v1/providers").await;
    assert_eq!(all["data"].as_array().unwrap().iter().map(|p| p["id"].as_str().unwrap()).collect::<Vec<_>>(), ["a", "home", "far"]);
    assert_eq!(all["data"][1], json!({"id": "home", "object": "provider", "name": "HOME", "local": true, "services": ["chat", "vision"], "models": 1}));
    assert_eq!(all["data"][2]["local"], false);
    let models = get(KEY, "/v1/providers/home/models").await;
    let model = &models["data"][0];
    assert_eq!((&model["id"], &model["name"], &model["in_use"]), (&json!("home/Qwen4-35B"), &json!("Qwen4-35B"), &json!(["chat", "vision", "decision"])));
    // What is chosen in the Hub has a name for people beside its short id.
    let offered = get(KEY, "/v1/models").await;
    let named = |id: &str| offered["data"].as_array().unwrap().iter().find(|m| m["id"] == id).unwrap()["name"].clone();
    assert_eq!((named("chat"), named("vision")), (json!("Omni AI Hub Default"), json!("Omni AI Hub Default (vision)")));
    assert_eq!(get(KEY, "/v1/providers/a/models?service=image").await["data"].as_array().unwrap().len(), 4);
    assert_eq!(get(KEY, "/v1/providers/a/models?service=chat&search=EYE").await["data"][0]["id"], "a/eye");
    assert_eq!(get(KEY, "/v1/providers/none/models").await["error"]["code"], "provider_not_found");
    let text = format!("{all}{models}");
    assert!(!text.contains("127.0.0.1") && !text.contains("sk-provider"), "no address and no key");

    // Any capitals, every word, also the provider's name.
    for path in ["/v1/providers?search=qwen", "/v1/providers?search=HOME%2035b", "/v1/providers?search=qwen&service=vision"] {
        let found = get(KEY, path).await;
        assert_eq!((found["data"].as_array().unwrap().len(), &found["data"][0]["id"]), (1, &json!("home")), "{path}");
    }
    assert_eq!(get(KEY, "/v1/providers?search=nothing-like-it").await["data"], json!([]));
    assert_eq!(get(KEY, "/v1/providers?search=qwen&service=tts").await["data"], json!([]));
    let models = get(KEY, "/v1/models?search=qwen").await;
    assert_eq!((models["data"].as_array().unwrap().len(), &models["data"][0]["id"]), (1, &json!("home/Qwen4-35B")));
    // A program sees only what it may use.
    let some = get("omni-some", "/v1/providers").await;
    assert_eq!((some["data"].as_array().unwrap().len(), &some["data"][0]["id"]), (1, &json!("a")));
    assert_eq!(get("omni-some", "/v1/providers/home/models").await["error"]["code"], "provider_not_found");
    assert!(hub.ids(KEY).await.contains(&"chat".to_string()) && !hub.ids("omni-some").await.contains(&"chat".to_string()));
}

#[tokio::test]
async fn the_short_addresses_do_the_same_as_the_long_ones() {
    let hub = start(|c, _| {
        for (ability, model) in [("chat", "a/ok"), ("vision", "a/eye"), ("decision", "a/ok2"), ("images", "a/img"), ("stt", "a/whisper"), ("embeddings", "a/emb")] {
            uses(c, ability, &[model]);
        }
    })
    .await;
    let words = json!({"messages": [{"role": "user", "content": "hi"}]});
    for (path, body) in [("/chat", words.clone()), ("/vision", words.clone()), ("/decision", words.clone()), ("/image", json!({"prompt": "a cat"})), ("/embed", json!({"input": "a cat"}))] {
        assert_eq!(hub.ask(path, body).await.0, 200, "{path}");
    }
    assert_eq!(hub.ask("/vision", json!({"model": "a/ok2", "messages": []})).await.0, 200, "a named model overrides it");
    assert_eq!(hub.ask("/decision", json!({"model": "a/jev", "state": "x", "questions": {}})).await.0, 200);
    assert_eq!(hub.seen.last().0, "/v1/decisions");
    assert_eq!(hub.seen.models(), ["ok", "eye", "ok2", "img", "emb", "ok2", "jev"]);
    let heard = hub.client.post(format!("{}/stt", hub.url)).bearer_auth(KEY).header("content-type", "audio/wav").body("RIFF").send().await.unwrap();
    assert_eq!(heard.status(), 200);
    assert_eq!(hub.client.post(format!("{}/chat", hub.url)).json(&words).send().await.unwrap().status(), 401, "with the same key");
}

#[tokio::test]
async fn generate_takes_a_text_and_gives_a_text() {
    let hub = start(|c, _| uses(c, "chat", &["a/ok"])).await;
    let (status, _, answer) = hub.ask("/generate", json!({"prompt": "Hi", "system": "Be brief", "temperature": 0.5})).await;
    assert_eq!((status, answer), (200, json!({"text": SECRET, "model": "a/ok"})));
    let sent: Value = serde_json::from_slice(&hub.seen.last().2).unwrap();
    assert_eq!(sent["messages"], json!([{"role": "system", "content": "Be brief"}, {"role": "user", "content": "Hi"}]));
    assert!(sent["temperature"] == 0.5 && sent.get("prompt").is_none() && sent.get("system").is_none());
    assert_eq!(hub.ask("/v1/generate", json!({"prompt": "Hi", "model": "a/ok2"})).await.2["model"], "a/ok2");
    assert_eq!(hub.ask("/generate", json!({"prompt": " "})).await.0, 400);
    assert_eq!(hub.ask("/generate", json!({"prompt": "Hi", "stream": true})).await.0, 400);
    assert_eq!(hub.ask("/generate", json!({"prompt": "Hi", "model": "a/s401"})).await.2["error"]["code"].as_str().map(|c| c.is_empty()), Some(false));
}

#[tokio::test]
async fn one_program_can_have_another_choice() {
    let hub = start(|c, _| {
        c.settings.one_choice = false;
        uses(c, "chat", &["a/ok"]);
        let own = |ability: &str, model: &str| std::collections::BTreeMap::from([(ability.to_string(), vec![model.to_string()])]);
        c.apps.push(AppEntry { uses: Some(own("chat", "a/eye")), ..app("own", "omni-own") });
        c.apps.push(AppEntry { uses: Some(own("tts", "a/x")), ..app("same", "omni-same") });
    })
    .await;
    let words = |content: Value| json!({"messages": [{"role": "user", "content": content}]});
    for key in [KEY, "omni-own", "omni-same"] {
        assert_eq!(hub.ask_as(key, "/v1/chat/completions", words(json!("hi"))).await.0, 200);
    }
    assert_eq!(hub.ask_as("omni-own", "/v1/chat/completions", words(picture())).await.0, 200, "its own chat model sees");
    assert_eq!(hub.seen.models(), ["ok", "eye", "ok", "eye"]);
}

#[tokio::test]
async fn a_chat_model_that_only_stands_in_is_not_called_usable() {
    let look = |decider: bool| async move {
        let hub = start(|c, base| {
            c.providers.push(provider("x", "custom", base, &[("ok", "chat"), ("jev", "decision")]));
            uses(c, "chat", &["x/ok"]);
            if decider {
                uses(c, "decision", &["x/jev"]);
            }
        })
        .await;
        let all: Value = hub.client.get(format!("{}/v1/hub", hub.url)).bearer_auth(KEY).send().await.unwrap().json().await.unwrap();
        let one = |id: &str| all["abilities"].as_array().unwrap().iter().find(|a| a["id"] == id).unwrap().clone();
        ["chat", "vision", "decision"].map(|id| (one(id)["usable"] == true, one(id)["stand_in"] == true))
    };
    assert_eq!(look(false).await, [(true, false), (false, true), (false, true)]);
    assert_eq!(look(true).await[2], (true, false));
}

#[tokio::test]
async fn a_program_chooses_for_itself_and_for_nobody_else() {
    use crate::offering::News;
    let program = |id: &str, key: &str| AppEntry { program: Some(id.into()), ..app(id, key) };
    let hub = start(|c, _| {
        c.settings.one_choice = false;
        uses(c, "chat", &["a/ok"]);
        c.apps.push(program("nixri", "omni-nixri"));
        c.apps.push(program("other", "omni-other"));
        c.apps.push(AppEntry { models: Some(vec!["a/ok".into()]), services: Some(vec!["chat".into()]), ..program("small", "omni-small") });
    })
    .await;
    let put = |key: &'static str, ability: &'static str, body: Value| {
        let request = hub.client.put(format!("{}/v1/hub/abilities/{ability}", hub.url)).bearer_auth(key).json(&body);
        async move {
            let answer = request.send().await.unwrap();
            (answer.status().as_u16(), answer.json::<Value>().await.unwrap())
        }
    };
    let chat_of = |key: &'static str| {
        let request = hub.client.get(format!("{}/v1/hub", hub.url)).bearer_auth(key);
        async move {
            let all: Value = request.send().await.unwrap().json().await.unwrap();
            all["abilities"].as_array().unwrap().iter().find(|a| a["id"] == "chat").unwrap().clone()
        }
    };
    assert_eq!((&chat_of("omni-nixri").await["own"], &chat_of("omni-nixri").await["in_use"]), (&Value::Null, &json!("a/ok")));
    let (status, now) = put("omni-nixri", "chat", json!({"model": "a/ok2"})).await;
    assert_eq!((status, &now["own"], &now["in_use"]), (200, &json!("a/ok2"), &json!("a/ok2")));
    assert_eq!(now, chat_of("omni-nixri").await, "the same as in the list");
    assert_eq!(hub.ask_as("omni-nixri", "/v1/chat/completions", json!({"messages": []})).await.0, 200);
    assert_eq!(hub.seen.models(), ["ok2"]);
    assert_eq!((&chat_of("omni-other").await["own"], &chat_of("omni-other").await["in_use"]), (&Value::Null, &json!("a/ok")));
    assert_eq!(hub.state.window.take(), [News::Changed]);

    for (key, ability, body, status, code) in [
        ("omni-nixri", "chat", json!({"model": "a/none"}), 400, "unknown_model"),
        ("omni-nixri", "chat", json!({"model": "chat"}), 400, "unknown_model"),
        ("omni-nixri", "tts", json!({"model": "a/ok"}), 400, "unknown_model"),
        ("omni-nixri", "chat", json!({}), 400, "invalid_request"),
        ("omni-nixri", "nothing", json!({"model": null}), 404, "unknown_ability"),
        ("omni-small", "chat", json!({"model": "a/ok2"}), 403, "not_allowed"),
        ("omni-small", "tts", json!({"model": null}), 403, "not_allowed"),
        (KEY, "chat", json!({"model": "a/ok2"}), 403, "not_a_program"),
    ] {
        let (got, answer) = put(key, ability, body.clone()).await;
        assert_eq!((got, answer["error"]["code"].as_str().unwrap()), (status, code), "{key} {ability} {body}");
    }
    assert!(hub.state.window.take().is_empty(), "nothing was changed");
    assert_eq!(put("omni-nixri", "chat", json!({"model": null})).await.1["own"], Value::Null);
    assert_eq!(chat_of("omni-nixri").await["in_use"], "a/ok");
    assert!(hub.state.store.config().apps.iter().all(|a| a.uses.is_none()));

    hub.state.window.take();
    assert_eq!(hub.ask_as("omni-nixri", "/v1/hub/open", json!({"page": "program"})).await.0, 204);
    assert_eq!(hub.state.window.take(), [News::Open(Some("nixri".into()))]);
    assert_eq!(hub.client.post(format!("{}/v1/hub/open", hub.url)).bearer_auth("omni-nixri").send().await.unwrap().status(), 204);
    assert_eq!(hub.state.window.take(), [News::Open(None)]);
    for page in ["image", "images"] {
        assert_eq!(hub.ask_as("omni-nixri", "/v1/hub/open", json!({"page": page})).await.0, 204);
        assert_eq!(hub.state.window.take(), [News::Open(Some("ability:images".into()))]);
    }
    for (page, to) in [("tool:calendar", "tool:calendar"), ("tools", "place:tools")] {
        assert_eq!(hub.ask_as("omni-nixri", "/v1/hub/open", json!({"page": page})).await.0, 204);
        assert_eq!(hub.state.window.take(), [News::Open(Some(to.into()))]);
    }
    for page in ["settings", "tool:", "tool:nothing", "ability:chat"] {
        assert_eq!(hub.ask_as("omni-nixri", "/v1/hub/open", json!({"page": page})).await.0, 400, "{page}");
    }
}

#[tokio::test]
async fn one_choice_answers_every_program_and_each_may_change_it() {
    let program = |id: &str, key: &str| AppEntry { program: Some(id.into()), ..app(id, key) };
    let hub = start(|c, _| {
        uses(c, "chat", &["a/ok", "a/spare"]);
        // From before: it had a model of its own.
        c.apps.push(AppEntry { uses: Some([("chat".to_string(), vec!["a/ok2".to_string()])].into()), ..program("nixri", "omni-nixri") });
        c.apps.push(program("pal", "omni-pal"));
    })
    .await;
    let put = |key: &'static str, body: Value| {
        let request = hub.client.put(format!("{}/v1/hub/abilities/chat", hub.url)).bearer_auth(key).json(&body);
        async move {
            let answer = request.send().await.unwrap();
            (answer.status().as_u16(), answer.json::<Value>().await.unwrap())
        }
    };
    let used = || hub.state.store.config().uses["chat"].clone();
    for (key, body, status, list) in [
        ("omni-nixri", json!({"model": null}), 200, ["a/ok", "a/spare"]),
        ("omni-nixri", json!({"model": "a/ok2"}), 200, ["a/ok2", "a/spare"]),
        ("omni-pal", json!({"model": "a/ok", "settings": {"temperature": 99}}), 400, ["a/ok2", "a/spare"]),
        ("omni-pal", json!({"model": "a/ok"}), 200, ["a/ok", "a/spare"]),
        (KEY, json!({"model": "a/ok2"}), 403, ["a/ok", "a/spare"]),
    ] {
        let (got, now) = put(key, body.clone()).await;
        assert_eq!((got, used().iter().map(String::as_str).collect::<Vec<_>>()), (status, list.to_vec()), "{key} {body}");
        if status == 200 {
            assert_eq!((&now["in_use"], &now["own"]), (&json!(list[0]), &Value::Null));
        }
    }
    hub.ask_as("omni-nixri", "/v1/chat/completions", json!({"messages": []})).await;
    assert_eq!(hub.seen.models(), ["ok"], "not the one it had before");
}

#[tokio::test]
async fn a_spare_speaks_when_the_chosen_voice_cannot() {
    use crate::routing::{find, or_spare, try_targets, Need};
    let hub = start(|c, base| {
        c.providers.push(provider("v", "openai", base, &[("say", "tts")]));
        c.providers.push(provider("piper", "piper", base, &[("piper", "tts")]));
        c.providers.push(provider("pocket", "pocket", base, &[("pocket-tts", "tts")]));
        uses(c, "tts", &["v/say"]);
        c.apps.push(AppEntry { program: Some("pal".into()), ..app("pal", "omni-pal") });
        c.apps.push(AppEntry { models: Some(vec!["v/say".into()]), ..app("small", "omni-small") });
    })
    .await;
    let state = &hub.state;
    let caller = |key: &str| {
        let mut headers = HeaderMap::new();
        headers.insert("authorization", format!("Bearer {key}").parse().unwrap());
        crate::server::who(state, &headers).unwrap()
    };
    let pal = caller("omni-pal");
    let need = Need { service: "tts", ..Default::default() };
    let route = |caller: &crate::server::Caller, model: Option<&str>, language: &str| or_spare(state, caller, find(state, caller, model, need), Some(language), "");
    let ids = |r: &crate::routing::Route| (r.targets.iter().map(|t| t.id()).collect::<Vec<_>>(), r.last.as_ref().map(|t| t.id()));
    let piper = || Some("piper/piper".to_string());

    // Not there: everything stays as it is.
    assert_eq!(ids(&route(&pal, None, "bg").unwrap()), (vec!["v/say".into()], None));
    assert!(route(&pal, Some("gone/x"), "bg").is_err());

    let dir = hub.dir.join("speech");
    let tools = Arc::new(crate::tools::Tools::new(hub.dir.join("tools"), state.store.clone(), Default::default()));
    let speech = crate::speech::Speech::new(tools, state.store.clone(), dir.clone());
    std::fs::create_dir_all(dir.join("piper")).unwrap();
    for name in ["bg_BG-dimitar-medium.onnx", "bg_BG-dimitar-medium.onnx.json"] {
        std::fs::write(dir.join("piper").join(name), "x").unwrap();
    }
    let german = crate::speech::file_names("pocket", "german/alba");
    for name in &german {
        let file = dir.join("pocket").join(name);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, "x").unwrap();
    }
    let here = speech.here("pocket", None);
    assert_eq!((here.len(), &here[0]["languages"], &here[0]["language"]), (1, &json!(["de"]), &json!("de")));
    assert!(state.speech.set(speech).is_ok());

    assert_eq!(ids(&route(&pal, None, "de").unwrap()).1.as_deref(), Some("pocket/pocket-tts"), "it comes before Piper");
    let by_text = |text: &str| or_spare(state, &pal, find(state, &pal, None, need), None, text).unwrap().last.map(|t| t.id());
    assert_eq!(by_text("Das Wetter ist heute schön, wir können im Park spazieren gehen.").as_deref(), Some("pocket/pocket-tts"));
    assert_eq!(by_text("Здравей! Как мина денят ти днес?"), piper(), "what Pocket TTS does not speak");
    assert_eq!(ids(&route(&pal, None, "bg").unwrap()), (vec!["v/say".into()], piper()));
    assert_eq!(ids(&route(&pal, Some("v/say"), "bg").unwrap()).1, piper(), "also for a voice named in the request");
    assert_eq!(ids(&route(&pal, Some("gone/x"), "bg").unwrap()).0, ["piper/piper"]);
    assert_eq!(ids(&route(&pal, Some("piper/piper"), "bg").unwrap()), (vec!["piper/piper".into()], None));
    assert_eq!(ids(&route(&pal, None, "fr").unwrap()).1, None, "no French voice is here, and none is downloaded");
    assert_eq!(ids(&route(&caller("omni-small"), None, "bg").unwrap()).1, None, "not allowed to it");

    // After any error, and what is told is the trouble of the chosen one.
    for wrong in [UpstreamError::bad_answer("a".into()), UpstreamError::new(400, "b", "invalid_voice", "x")] {
        let now = route(&pal, None, "bg").unwrap();
        let mut call = crate::calls::Call::new(state, &pal, "tts", now.alias.clone());
        let said = try_targets(state, &now, &mut call, |t| { let wrong = wrong.clone(); async move { if t.model == "piper" { Ok(t.id()) } else { Err(wrong) } } }).await;
        assert_eq!(said.unwrap(), "piper/piper");
    }
    // It failed a moment ago: a program does not wait for it again.
    let now = route(&pal, None, "bg").unwrap();
    assert_eq!(ids(&now), (vec!["piper/piper".into(), "v/say".into()], None));
    state.health.worked("v/say");
    let now = route(&pal, None, "bg").unwrap();
    let mut call = crate::calls::Call::new(state, &pal, "tts", now.alias.clone());
    let none: Result<(), _> = try_targets(state, &now, &mut call, |t| async move { Err(UpstreamError::new(503, t.id(), "x", "x")) }).await;
    assert_eq!(none.unwrap_err().message, "v/say");
}

#[tokio::test]
async fn what_a_program_has_set_is_remembered_for_it_alone() {
    let hub = start(|c, base| {
        c.providers.push(provider("b", "tts-server", base, &[("say", "tts")]));
        uses(c, "tts", &["b/say"]);
        uses(c, "chat", &["a/ok"]);
        uses(c, "stt", &["a/whisper"]);
        c.voices.insert("b".into(), [("bg".to_string(), "everybody".to_string())].into());
        c.apps.push(AppEntry { program: Some("nixri".into()), ..app("nixri", "omni-nixri") });
    })
    .await;
    let put = |ability: &'static str, body: Value| {
        let request = hub.client.put(format!("{}/v1/hub/abilities/{ability}", hub.url)).bearer_auth("omni-nixri").json(&body);
        async move {
            let answer = request.send().await.unwrap();
            (answer.status().as_u16(), answer.json::<Value>().await.unwrap())
        }
    };
    let (status, now) = put("tts", json!({"settings": {"voice": "nixri", "speed": 1.2, "voices": {"de": "nixri-de"}}})).await;
    assert_eq!((status, &now["settings"], &now["own"]), (200, &json!({"voice": "nixri", "speed": 1.2, "voices": {"de": "nixri-de"}}), &Value::Null));
    assert!(now["can_set"].as_array().unwrap().contains(&json!("language")));
    assert_eq!(put("chat", json!({"settings": {"temperature": 0.2}})).await.0, 200);
    assert_eq!(put("stt", json!({"settings": {"language": "bg"}})).await.0, 200);

    let said = |key: &'static str, body: Value| {
        let hub = &hub;
        async move {
            hub.ask_as(key, "/v1/audio/speech", body).await;
            let sent: Value = serde_json::from_slice(&hub.seen.last().2).unwrap();
            (sent["voice"].as_str().unwrap_or("").to_string(), sent["speed"].clone())
        }
    };
    assert_eq!(said("omni-nixri", json!({"input": "Hello there"})).await, ("nixri".into(), json!(1.2)));
    assert_eq!(said("omni-nixri", json!({"input": "Hallo", "language": "de"})).await.0, "nixri-de");
    assert_eq!(said("omni-nixri", json!({"input": "Hello", "voice": "other", "speed": 1})).await, ("other".into(), json!(1.0)), "the request has the last word");
    assert_eq!(said(KEY, json!({"input": "Здравей, как си?"})).await, ("everybody".into(), Value::Null), "the voice for this language");
    assert_eq!(said(KEY, json!({"input": "Hallo", "language": "de"})).await, (String::new(), Value::Null));

    hub.ask_as("omni-nixri", "/v1/chat/completions", json!({"messages": []})).await;
    assert_eq!(serde_json::from_slice::<Value>(&hub.seen.last().2).unwrap()["temperature"], 0.2);
    let heard = |key: &'static str| hub.client.post(format!("{}/v1/audio/transcriptions", hub.url)).bearer_auth(key).header("content-type", "audio/wav").body("RIFF").send();
    let answer: Value = heard("omni-nixri").await.unwrap().json().await.unwrap();
    assert_eq!(answer["language"], "bg");
    let answer: Value = heard(KEY).await.unwrap().json().await.unwrap();
    assert_eq!(answer["language"], "en", "seen in the text");

    // Another provider has other voices; the speed stays.
    hub.state.store.update(|c| { c.providers.push(Provider { id: "c".into(), ..c.providers[1].clone() }); uses(c, "tts", &["c/say"]); Ok(()) }).unwrap();
    assert_eq!(said("omni-nixri", json!({"input": "Hello there"})).await, (String::new(), json!(1.2)));

    for wrong in [json!({"settings": {"speed": "quick"}}), json!({"settings": {"nothing": 1}}), json!({"model": "a/ok", "settings": {}}), json!({"settings": 5})] {
        assert_eq!(put("tts", wrong.clone()).await.0, 400, "{wrong}");
    }
    // Both or none.
    assert_eq!(put("tts", json!({"model": "b/say", "settings": {"speed": 99}})).await.0, 400);
    assert_eq!(hub.state.store.config().apps[1].uses, None);
    let (_, now) = put("tts", json!({"settings": null})).await;
    assert_eq!(now["settings"], json!({}));
}

/// An Ollama with two models; it writes down what it was told.
async fn small_ollama() -> (String, Arc<Mutex<Vec<(String, Value)>>>) {
    let told: Arc<Mutex<Vec<(String, Value)>>> = Default::default();
    let seen = told.clone();
    let url = serve(Router::new().fallback(move |uri: axum::http::Uri, raw: axum::body::Bytes| {
        let body: Value = serde_json::from_slice(&raw).unwrap_or(Value::Null);
        seen.lock().unwrap().push((uri.path().into(), body.clone()));
        let one = |name: &str| json!({"name": name, "capabilities": ["completion"]});
        let said = match uri.path() {
            "/api/tags" => json!({"models": [one("on:4b"), one("off:latest"), one("omni-context/on-4b:9000")]}).to_string(),
            "/api/pull" if body["model"] == "bad:latest" => json!({"error": "no such file"}).to_string(),
            "/api/pull" => [json!({"status": "pulling manifest"}), json!({"status": "pulling", "digest": "a", "total": 70, "completed": 30}), json!({"status": "pulling", "digest": "a", "total": 70, "completed": 70}), json!({"status": "success"})].map(|l| l.to_string()).join("\n"),
            _ => json!({"status": "success", "choices": [{"message": {"role": "assistant", "content": "hi"}}]}).to_string(),
        };
        async move { ([("content-type", "application/json")], said) }
    })).await;
    (url, told)
}

#[tokio::test]
async fn a_program_lists_and_asks_for_models_and_downloads_by_itself_only_when_allowed() {
    let (ollama, _) = small_ollama().await;
    let hub = start(|config, _| {
        config.providers.push(provider("mine", "ollama-local", &format!("{ollama}/v1"), &[("on:4b", "chat")]));
        config.apps.push(AppEntry { may_get: true, ..app("free", "omni-free") });
    }).await;
    let get = |key: &'static str, path: &str| hub.client.get(format!("{}{path}", hub.url)).bearer_auth(key);
    let list = |key, path: &'static str| async move { get(key, path).send().await.unwrap().json::<Value>().await.unwrap() };
    let all = list(KEY, "/v1/hub/models?service=chat").await;
    let find = |id: &str| all["data"].as_array().unwrap().iter().find(|m| m["id"] == id).cloned().unwrap_or(Value::Null);
    let on = find("ollama-local/on:4b");
    assert_eq!((&on["installed"], &on["usable"], &on["model"]), (&json!(true), &json!(true), &json!("mine/on:4b")));
    assert_eq!((&find("ollama-local/off:latest")["installed"], &find("ollama-local/off:latest")["model"]), (&json!(true), &Value::Null));
    assert_eq!(find("ollama-local/gemma4:e4b")["installed"], false);
    assert!(!all.to_string().contains("omni-context"), "the Hub's own entries are nobody's models");
    assert_eq!((&all["may_download"], &list("omni-free", "/v1/hub/models").await["may_download"]), (&json!(false), &json!(true)));
    // Only voices that know the language.
    let voices = list(KEY, "/v1/hub/models?service=tts&language=bg").await;
    assert!(voices["data"].as_array().unwrap().iter().all(|m| m["languages"].as_array().is_none_or(|l| l.contains(&json!("bg")))));
    assert!(!voices["data"].as_array().unwrap().is_empty());

    let want = |key, body: Value| { let hub = &hub; async move { hub.ask_as(key, "/v1/hub/requests", body).await } };
    let there = want(KEY, json!({"model": "ollama/on:4b"})).await.2;
    assert_eq!((&there["status"], &there["model"]), (&json!("done"), &json!("mine/on:4b")));
    for (body, code) in [(json!({"model": "nobody/x"}), "unknown_model"), (json!({"model": "ollama/../x"}), "unknown_model"), (json!({"model": "kokoro/kokoro-82m", "language": "bg"}), "unknown_language"), (json!({"model": "ollama/off", "tool": "browser"}), "invalid_request")] {
        assert_eq!(want(KEY, body).await.2["error"]["code"], code);
    }
    // The user is asked first; for the program that may, the work begins.
    assert_eq!(want(KEY, json!({"model": "ollama/off"})).await.2["status"], "waiting");
    assert!(hub.state.wants.to_begin().is_empty());
    let asked = want("omni-free", json!({"model": "ollama/off"})).await.2;
    assert_eq!(asked["status"], "working");
    let begun = hub.state.wants.to_begin();
    assert_eq!((begun.len(), begun[0].what.as_str(), begun[0].installed), (1, "ollama-local/off:latest", true));
    hub.state.wants.has(begun[0].id, "mine/off:latest".into());
    hub.state.wants.finish(begun[0].id, crate::offering::Stage::Done, "");
    let path = format!("/v1/hub/requests/{}", asked["request"].as_str().unwrap());
    let done: Value = get("omni-free", &path).send().await.unwrap().json().await.unwrap();
    assert_eq!((&done["status"], &done["model"]), (&json!("done"), &json!("mine/off:latest")));
    assert_eq!(get(KEY, &path).send().await.unwrap().json::<Value>().await.unwrap()["status"], "expired", "another program does not see it");
}

#[tokio::test]
async fn the_context_a_program_set_is_used_and_not_sent_on() {
    let (ollama, told) = small_ollama().await;
    let hub = start(|config, _| {
        config.providers.push(provider("mine", "ollama-local", &format!("{ollama}/v1"), &[("on:4b", "chat")]));
        config.apps[0].program = Some("first".into());
    }).await;
    let set = hub.client.put(format!("{}/v1/hub/abilities/chat", hub.url)).bearer_auth(KEY).json(&json!({"model": "mine/on:4b", "settings": {"context_length": 9000}})).send().await.unwrap();
    assert_eq!(set.status(), 200);
    for _ in 0..2 {
        assert_eq!(hub.chat("mine/on:4b").await.0, 200);
    }
    let told = told.lock().unwrap().clone();
    let chats: Vec<_> = told.iter().filter(|(path, _)| path == "/v1/chat/completions").map(|(_, b)| b.clone()).collect();
    assert!(chats.iter().all(|b| b["model"] == "omni-context/on-4b:9000" && b.get("context_length").is_none()), "{chats:?}");
    let made: Vec<_> = told.iter().filter(|(path, _)| path == "/api/create").map(|(_, b)| b.clone()).collect();
    assert_eq!((made.len(), &made[0]["from"], &made[0]["parameters"]["num_ctx"]), (1, &json!("on:4b"), &json!(9000)));
    // Somebody else's provider never sees the word.
    hub.ask("/v1/chat/completions", json!({"model": "a/ok", "context_length": 9000, "messages": [{"role": "user", "content": "x"}]})).await;
    assert!(!format!("{:?}", hub.seen.0.lock().unwrap()).contains("context_length"));
}

#[tokio::test]
async fn with_the_last_program_its_model_leaves_the_memory() {
    let (ollama, told) = small_ollama().await;
    let hub = start(|config, _| {
        config.providers.push(provider("mine", "ollama-local", &format!("{ollama}/v1"), &[("on:4b", "chat")]));
        config.apps[0].program = Some("first".into());
        config.apps.push(AppEntry { program: Some("second".into()), ..app("second", "omni-second") });
        config.apps.push(app("keys", "omni-keys"));
    }).await;
    let hold = |key: &'static str| hub.client.get(format!("{}/v1/hub/presence", hub.url)).bearer_auth(key).send();
    assert_eq!(hold("omni-keys").await.unwrap().status(), 403, "behind a plain key there may be several programs");
    let (mut one, two) = (hold(KEY).await.unwrap(), hold("omni-second").await.unwrap());
    assert_eq!((one.status(), one.chunk().await.unwrap().unwrap().as_ref()), (reqwest::StatusCode::OK, b": here\n\n".as_ref()));
    assert_eq!(hub.chat("mine/on:4b").await.0, 200);
    let ask = json!({"model": "mine/on:4b", "messages": [{"role": "user", "content": "x"}]});
    assert_eq!(hub.ask_as("omni-second", "/v1/chat/completions", ask).await.0, 200);
    let gone = || told.lock().unwrap().iter().any(|(path, body)| path == "/api/generate" && body["keep_alive"] == 0 && body["model"] == "on:4b");
    let wait = || async { tokio::time::sleep(std::time::Duration::from_millis(400)).await; crate::presence::sweep(&hub.state).await };
    drop(one);
    wait().await;
    assert!(!gone(), "the second program is still open");
    // It says that its conversation has ended, and that another begins: the model is loaded before the first word.
    let say = |key: &'static str, body: Value| { let hub = &hub; async move { hub.client.put(format!("{}/v1/hub/presence", hub.url)).bearer_auth(key).json(&body).send().await.unwrap().status().as_u16() } };
    assert_eq!((say(KEY, json!({"needs": []})).await, say("omni-second", json!({"needs": ["song"]})).await), (409, 400));
    assert_eq!(say("omni-second", json!({"needs": ["chat", "decision"]})).await, 204);
    wait().await;
    assert!(!gone());
    assert_eq!(say("omni-second", json!({"needs": []})).await, 204);
    wait().await;
    assert!(gone(), "nobody talks with it now");
    told.lock().unwrap().clear();
    assert_eq!(say("omni-second", json!({"needs": ["chat"], "models": ["mine/on:4b"]})).await, 204);
    wait().await;
    let loads = told.lock().unwrap().iter().filter(|(path, body)| path == "/api/generate" && body["model"] == "on:4b" && body.get("keep_alive").is_none()).count();
    assert!(loads > 0 && !gone());
    // It only starts again.
    drop(two);
    let two = hold("omni-second").await.unwrap();
    wait().await;
    assert!(!gone(), "it was back at once");
    drop(two);
    wait().await;
    assert!(gone(), "nobody is left");
}

#[tokio::test]
async fn ollama_downloads_and_says_how_far_it_is() {
    let (ollama, _) = small_ollama().await;
    let history = crate::downloads::History::default();
    crate::control::pull(&reqwest::Client::new(), &history, &ollama, "new:latest", 100).await.unwrap();
    let seen = history.list().remove(0);
    assert_eq!((seen.name.as_str(), seen.state.as_str(), seen.done, seen.size), ("new:latest", "done", 100, 100));
    assert_eq!(crate::control::pull(&reqwest::Client::new(), &history, &ollama, "bad:latest", 0).await.unwrap_err(), "Ollama: no such file");
}

#[tokio::test]
async fn a_long_conversation_is_made_shorter_by_the_model_chosen_for_it() {
    let (ollama, told) = small_ollama().await;
    let hub = start(|config, _| {
        config.providers.push(provider("mine", "ollama-local", &format!("{ollama}/v1"), &[("on:4b", "chat")]));
        uses(config, "chat", &["a/ok"]);
        uses(config, "compact", &["mine/on:4b"]);
    }).await;
    let say = |role: &str, text: &str| json!({"role": role, "content": text});
    let long = "The cat is called Tom. ".repeat(200);
    let talk = [say("system", "Be kind."), say("user", &long), say("assistant", "Nice."), say("user", "And the dog?")];
    let ask = |body: Value| hub.ask("/v1/hub/compact", body);
    let (status, _, short) = ask(json!({"messages": talk, "keep_tokens": 50})).await;
    assert_eq!(status, 200, "{short}");
    let list = short["messages"].as_array().unwrap();
    assert_eq!((list.len(), &list[0], &list[3], &short["summary"], &short["model"]), (4, &talk[0], &talk[3], &json!("hi"), &json!("mine/on:4b")));
    assert!(list[1]["content"].as_str().unwrap().contains("<conversation_summary>\nhi\n") && short["tokens_after"].as_u64() < short["tokens_before"].as_u64());
    let asked = told.lock().unwrap().iter().filter(|(path, _)| path == "/v1/chat/completions").count();
    assert_eq!(asked, 1);
    // Nothing to do: nobody is asked and it comes back as it was.
    for body in [json!({"messages": talk, "compact_threshold": 100_000}), json!({"messages": talk})] {
        let (_, _, same) = ask(body).await;
        assert_eq!((&same["compacted"], &same["messages"]), (&json!(false), &json!(talk)));
    }
    assert_eq!(told.lock().unwrap().iter().filter(|(path, _)| path == "/v1/chat/completions").count(), asked);
    assert_eq!(ask(json!({"messages": []})).await.0, 400);
}
