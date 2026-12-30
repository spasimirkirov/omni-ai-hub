//! Basalt (https://github.com/jesdga95/basalt): where it answers, and which of its models are loaded.
//! Its own app, Basalt Desktop, starts the engine on a port of its own and always with a key; one
//! started by hand answers on 8080, mostly without a key.

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::Serialize;
use serde_json::{json, Value};

use crate::graphics::Loaded;

pub const PRESET: &str = "basalt";
const KEY_FILE: &str = "engine.key";
const BY_HAND: u16 = 8080;
const DESKTOP: u16 = 18080;
const SOON: Duration = Duration::from_secs(2);
/// Tens of gigabytes from a slow disk.
const LOADING: Duration = Duration::from_secs(900);

/// What of it is on this computer.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Here {
    /// Basalt Desktop is installed.
    pub desktop: bool,
    /// Its engine answers.
    pub running: bool,
    pub needs_key: bool,
    /// Basalt Desktop keeps it on this computer. It is read only when the user says so.
    pub has_key: bool,
    /// With "/v1": where it answers, or will when it is started.
    pub base_url: String,
}

/// Where Basalt Desktop keeps its settings.
fn folder() -> Option<PathBuf> {
    let var = |name: &str| std::env::var_os(name).map(PathBuf::from);
    if cfg!(windows) {
        Some(var("LOCALAPPDATA")?.join("Basalt").join("Manager"))
    } else if cfg!(target_os = "macos") {
        Some(var("HOME")?.join("Library/Application Support/Basalt/Manager"))
    } else {
        Some(var("XDG_DATA_HOME").or_else(|| Some(var("HOME")?.join(".local/share")))?.join("basalt-manager"))
    }
}

/// The port the engine of Basalt Desktop listens on: another one when it is shared on the network.
fn desktop_port(folder: &Path) -> Option<u16> {
    let settings: Value = serde_json::from_str(&std::fs::read_to_string(folder.join("manager.json")).ok()?).ok()?;
    let (name, usual) = if settings["share_api"] == true { ("share_port", BY_HAND) } else { ("engine_port", DESKTOP) };
    Some(settings[name].as_u64().and_then(|p| u16::try_from(p).ok()).unwrap_or(usual))
}

/// `None`: another program answers there, or nobody.
pub async fn health(client: &reqwest::Client, root: &str) -> Option<Value> {
    let answer = client.get(format!("{root}/health")).timeout(SOON).send().await.ok()?;
    let said: Value = serde_json::from_slice(&crate::upstream::read_limited(answer, 64 * 1024).await.ok()?).ok()?;
    (said["service"] == "basalt").then_some(said)
}

pub async fn here(client: &reqwest::Client) -> Here {
    let folder = folder();
    let found = look(client, folder.as_deref().and_then(desktop_port), BY_HAND).await;
    Here { has_key: folder.is_some_and(|f| f.join(KEY_FILE).is_file()), ..found }
}

/// The key Basalt Desktop made for its engine. For the user's press of a button only.
pub fn own_key() -> Option<String> {
    key_in(&folder()?)
}

fn key_in(folder: &Path) -> Option<String> {
    let key = std::fs::read_to_string(folder.join(KEY_FILE)).ok()?;
    Some(key.trim().to_string()).filter(|k| !k.is_empty())
}

async fn look(client: &reqwest::Client, desktop: Option<u16>, by_hand: u16) -> Here {
    let root = |port: u16| format!("http://127.0.0.1:{port}");
    let first = desktop.unwrap_or(by_hand);
    let (one, other) = tokio::join!(
        async { health(client, &root(first)).await },
        async { if first == by_hand { None } else { health(client, &root(by_hand)).await } },
    );
    let (port, said) = match (one, other) {
        (None, Some(said)) => (by_hand, Some(said)),
        (said, _) => (first, said),
    };
    Here { desktop: desktop.is_some(), running: said.is_some(), needs_key: said.is_some_and(|h| h["api_key"] == true), has_key: false, base_url: format!("{}/v1", root(port)) }
}

fn with_key(request: reqwest::RequestBuilder, key: &str) -> reqwest::RequestBuilder {
    if key.is_empty() { request } else { request.bearer_auth(key) }
}

async fn models(client: &reqwest::Client, root: &str, key: &str) -> Vec<Value> {
    let ask = with_key(client.get(format!("{root}/v1/models")), key).timeout(SOON).send();
    let said: Option<Value> = async { ask.await.ok()?.error_for_status().ok()?.json().await.ok() }.await;
    said.and_then(|v| v["data"].as_array().cloned()).unwrap_or_default()
}

/// How much a model reads, as it is set in Basalt.
pub async fn context(client: &reqwest::Client, root: &str, key: &str, id: &str) -> Option<u64> {
    models(client, root, key).await.iter().find(|m| m["id"] == id)?["context_length"].as_u64()
}

pub async fn loaded(client: &reqwest::Client, root: &str, key: &str) -> Vec<Loaded> {
    let one = |m: &Value| {
        // An adapter runs on the model it is made for, which is in the list itself.
        if m["status"]["value"] != "loaded" || m["parent"].is_string() {
            return None;
        }
        let id = m["id"].as_str()?.to_string();
        let about = if m["asleep"] == true { "asleep in the computer's memory".into() } else { crate::graphics::reads(&m["context_length"]) };
        Some(Loaded { engine: "basalt", name: id.clone(), id, program: crate::graphics::title("basalt").into(), about, held: 0, ram: 0 })
    };
    models(client, root, key).await.iter().filter_map(one).collect()
}

/// Ends when it is in memory.
pub async fn load(client: &reqwest::Client, root: &str, key: &str, id: &str) -> bool {
    let answer = with_key(client.post(format!("{root}/v1/load")), key).json(&json!({"model": id})).timeout(LOADING).send().await;
    answer.is_ok_and(|a| a.status().is_success())
}

pub async fn unload(client: &reqwest::Client, root: &str, key: &str, id: &str) -> Result<(), String> {
    let ask = with_key(client.post(format!("{root}/v1/unload")), key).json(&json!({"model": id})).timeout(Duration::from_secs(60)).send();
    let answer = ask.await.map_err(|_| "Basalt did not answer.")?;
    match answer.status().as_u16() {
        200 => {}
        409 => return Err("Basalt is answering a question now. Unload it when that is ready.".into()),
        401 | 403 => return Err("Basalt wants its key. Paste it on its page under Connection.".into()),
        status => return Err(format!("Basalt did not unload it ({status}).")),
    }
    // It answers 200 also when it cannot.
    let said: Value = answer.json().await.unwrap_or_default();
    match said["status"].as_str() {
        Some(word @ ("busy" | "unsupported")) => Err(format!("Basalt did not unload it ({word}).")),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::extract::State;
    use axum::http::{HeaderMap, StatusCode, Uri};
    use axum::routing::{get, post};
    use axum::{Json, Router};
    use std::sync::{Arc, Mutex};

    type Asked = Arc<Mutex<Vec<(String, Value)>>>;

    async fn serve(app: Router) -> u16 {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        port
    }

    async fn engine(asked: Asked) -> u16 {
        let models = |headers: HeaderMap| async move {
            if headers.get("authorization").is_none_or(|k| k != "Bearer right") {
                return Err(StatusCode::UNAUTHORIZED);
            }
            Ok(Json(json!({"data": [
                {"id": "qwen", "status": {"value": "loaded"}, "context_length": 131072},
                {"id": "qwen-tuned", "parent": "qwen", "status": {"value": "loaded"}},
                {"id": "gemma", "status": {"value": "unloaded"}, "context_length": 8192},
                {"id": "tired", "status": {"value": "loaded"}, "asleep": true}]})))
        };
        let note = |State(asked): State<Asked>, uri: Uri, Json(body): Json<Value>| async move {
            let busy = body["model"] == "busy";
            asked.lock().unwrap().push((uri.path().into(), body));
            if busy { (StatusCode::CONFLICT, Json(json!({}))) } else { (StatusCode::OK, Json(json!({"status": "unloaded"}))) }
        };
        serve(Router::new()
            .route("/health", get(|| async { Json(json!({"service": "basalt", "api_key": true})) }))
            .route("/v1/models", get(models))
            .route("/v1/load", post(note))
            .route("/v1/unload", post(note))
            .with_state(asked)).await
    }

    #[test]
    fn the_port_of_basalt_desktop_is_read() {
        let folder = std::env::temp_dir().join(format!("omni-basalt-{}", rand::random::<u64>()));
        assert_eq!(desktop_port(&folder), None);
        std::fs::create_dir_all(&folder).unwrap();
        for (settings, port) in [("{}", 18080), (r#"{"engine_port": 19000, "share_port": 9000}"#, 19000), (r#"{"engine_port": 19000, "share_port": 9000, "share_api": true}"#, 9000), (r#"{"share_api": true}"#, 8080)] {
            std::fs::write(folder.join("manager.json"), settings).unwrap();
            assert_eq!(desktop_port(&folder), Some(port), "{settings}");
        }
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn its_key_is_one_line_of_a_file() {
        let folder = std::env::temp_dir().join(format!("omni-basalt-{}", rand::random::<u64>()));
        std::fs::create_dir_all(&folder).unwrap();
        assert_eq!(key_in(&folder), None);
        std::fs::write(folder.join(KEY_FILE), " abc\r\n").unwrap();
        assert_eq!(key_in(&folder).as_deref(), Some("abc"));
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[tokio::test]
    async fn it_is_found_in_its_own_app_or_started_by_hand() {
        let client = reqwest::Client::new();
        let port = engine(Asked::default()).await;
        let other = serve(Router::new().route("/health", get(|| async { Json(json!({"status": "ok"})) }))).await;
        let at = |port: u16| format!("http://127.0.0.1:{port}/v1");
        assert_eq!(look(&client, Some(port), other).await, Here { desktop: true, running: true, needs_key: true, has_key: false, base_url: at(port) });
        assert_eq!(look(&client, None, port).await, Here { desktop: false, running: true, needs_key: true, has_key: false, base_url: at(port) });
        assert_eq!(look(&client, Some(1), port).await.base_url, at(port));
        assert_eq!(look(&client, Some(1), other).await, Here { desktop: true, running: false, needs_key: false, has_key: false, base_url: at(1) });
        assert!(!look(&client, None, other).await.running);
    }

    #[tokio::test]
    async fn its_models_are_listed_loaded_and_unloaded() {
        let (client, asked) = (reqwest::Client::new(), Asked::default());
        let root = format!("http://127.0.0.1:{}", engine(asked.clone()).await);
        let list = loaded(&client, &root, "right").await;
        assert_eq!(list.iter().map(|m| (m.id.as_str(), m.about.as_str())).collect::<Vec<_>>(), [("qwen", "reads up to 131072 tokens"), ("tired", "asleep in the computer's memory")]);
        assert!(loaded(&client, &root, "wrong").await.is_empty());
        assert_eq!(context(&client, &root, "right", "gemma").await, Some(8192));
        assert!(load(&client, &root, "right", "gemma").await);
        unload(&client, &root, "right", "qwen").await.unwrap();
        assert!(unload(&client, &root, "right", "busy").await.unwrap_err().contains("answering"));
        assert_eq!(asked.lock().unwrap()[..2], [("/v1/load".into(), json!({"model": "gemma"})), ("/v1/unload".into(), json!({"model": "qwen"}))]);
    }
}
