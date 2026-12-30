//! Tools against a small server of our own; the ignored tests use real ones from the internet.
use std::sync::Arc;

use axum::response::IntoResponse;
use axum::{routing::post, Json, Router};
use serde_json::{json, Value};

use crate::store::Store;
use crate::tool_specs::{filled, from_text, ready};
use crate::tools::{Allow, Tools};
use crate::vault::MemoryVault;

struct Place(std::path::PathBuf);
impl Drop for Place {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn tools() -> (Tools, Place) {
    let place = Place(std::env::temp_dir().join(format!("omni-tools-{}", rand::random::<u64>())));
    std::fs::create_dir_all(&place.0).unwrap();
    let store = Arc::new(Store::new(Arc::new(MemoryVault::default()), place.0.join("config.json"), vec![]));
    (Tools::new(place.0.join("tools"), store), place)
}

/// An older server: it knows only `initialize`.
async fn answer(Json(asked): Json<Value>) -> axum::response::Response {
    let result = match asked["method"].as_str().unwrap_or("") {
        "initialize" => json!({"protocolVersion": "2025-06-18", "capabilities": {"tools": {}}, "serverInfo": {"name": "small", "version": "1"}}),
        "tools/list" => json!({"tools": [{"name": "add", "description": "Adds", "inputSchema": {"type": "object"}}, {"name": "slow", "inputSchema": {"type": "object"}}]}),
        "tools/call" if asked["params"]["name"] == "slow" => {
            tokio::time::sleep(std::time::Duration::from_secs(20)).await;
            json!({})
        }
        "tools/call" => json!({"content": [{"type": "text", "text": format!("got {}", asked["params"]["arguments"]["n"])}, {"type": "image", "data": "aGk=", "mimeType": "image/png"}]}),
        name if name.starts_with("notifications/") => return axum::http::StatusCode::ACCEPTED.into_response(),
        _ => return Json(json!({"jsonrpc": "2.0", "id": asked["id"], "error": {"code": -32601, "message": "Method not found"}})).into_response(),
    };
    Json(json!({"jsonrpc": "2.0", "id": asked["id"], "result": result})).into_response()
}

#[tokio::test]
async fn a_tool_is_used_only_with_the_word_of_the_user() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = format!("http://{}/mcp", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, Router::new().route("/mcp", post(answer))).await });
    let (tools, _place) = tools();
    let id = tools.add(from_text(&address).unwrap()).unwrap().remove(0);
    let call = |tool: &'static str, allow| tools.call(1, &id, tool, json!({"n": 2}), allow);
    assert!(call("add", Allow::Ask).await.unwrap().ask);
    let said = call("add", Allow::Once).await.unwrap();
    assert_eq!((said.text.as_str(), said.pictures.as_slice()), ("got 2", ["data:image/png;base64,aGk=".to_string()].as_slice()));
    assert!(call("add", Allow::Ask).await.unwrap().ask, "once is not always");
    call("add", Allow::Always).await.unwrap();
    assert_eq!(call("add", Allow::Ask).await.unwrap().text, "got 2");
    // It can be stopped.
    let (stopped, _) = tokio::join!(call("slow", Allow::Once), async {
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        tools.call_stop(1);
    });
    assert_eq!(stopped.unwrap_err(), "Stopped");
    // Turned off, as a tool and as a server.
    tools.set(&id, "add", false, false).unwrap();
    assert!(call("add", Allow::Always).await.is_err());
    tools.switch(&id, false).await.unwrap();
    assert!(call("slow", Allow::Once).await.unwrap_err().contains("turned off"));
    tools.remove(&id).await.unwrap();
    assert_eq!(serde_json::to_value(tools.view()).unwrap()["servers"], json!([]));
}

async fn real(id: &str, values: &[(&str, &str)], tool: &str, input: Value) -> String {
    let (tools, _place) = tools();
    let offer = ready().iter().find(|o| o.id == id).unwrap();
    let id = tools.add(vec![filled(offer, &values.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect()).unwrap()]).unwrap().remove(0);
    let said = tools.call(1, &id, tool, input, Allow::Once).await.unwrap();
    tools.stop(&id).await;
    assert!(!said.failed, "{}", said.text);
    said.text
}

#[tokio::test]
#[ignore = "asks the real Exa"]
async fn the_web_is_searched() {
    assert!(real("web-search", &[], "web_search_exa", json!({"query": "Rust programming language"})).await.contains("http"));
}

#[tokio::test]
#[ignore = "downloads Node, about 41 MB"]
async fn files_are_read_with_our_own_node() {
    let folder = Place(std::env::temp_dir().canonicalize().unwrap().join(format!("omni-files-{}", rand::random::<u64>())));
    std::fs::create_dir_all(&folder.0).unwrap();
    std::fs::write(folder.0.join("a.txt"), "hello").unwrap();
    let path = folder.0.to_string_lossy().trim_start_matches(r"\\?\").to_string();
    assert!(real("files", &[("folder", &path)], "list_directory", json!({"path": path})).await.contains("a.txt"));
}
