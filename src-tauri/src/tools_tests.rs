//! Tools against a small server of our own; the ignored tests use real ones from the internet.
use std::sync::Arc;

use axum::response::IntoResponse;
use axum::{routing::post, Json, Router};
use serde_json::{json, Value};

use crate::store::Store;
use crate::tool_specs::{from_text, ready};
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
    (Tools::new(place.0.join("tools"), store, Default::default()), place)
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
        "tools/call" => json!({"content": [{"type": "text", "text": format!("got {}", asked["params"]["arguments"]["n"])}, {"type": "image", "data": "aGk=", "mimeType": "image/png"}, {"type": "text", "text": "Title: A page\nURL: https://a.b/c"}]}),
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
    assert_eq!((said.text.lines().next().unwrap(), said.pictures.as_slice()), ("got 2", ["data:image/png;base64,aGk=".to_string()].as_slice()));
    assert!(call("add", Allow::Ask).await.unwrap().ask, "once is not always");
    call("add", Allow::Always).await.unwrap();
    assert_eq!(call("add", Allow::Ask).await.unwrap().sources[0].url, "https://a.b/c");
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

#[tokio::test]
async fn only_the_chosen_ones_start_with_the_hub() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, Router::new().route("/{name}", post(answer))).await });
    let (tools, _place) = tools();
    let ids: Vec<String> = ["a", "b", "c"].iter().map(|n| tools.add(from_text(&format!("{address}/{n}")).unwrap()).unwrap().remove(0)).collect();
    tools.set_auto_start(&ids[0], true).unwrap();
    tools.set_auto_start(&ids[1], true).unwrap();
    tools.switch(&ids[1], false).await.unwrap();
    tools.start_chosen().await;
    let view = serde_json::to_value(tools.view()).unwrap();
    let seen: Vec<_> = view["servers"].as_array().unwrap().iter().map(|s| (s["auto_start"] == true, s["status"]["state"] == "ready")).collect();
    assert_eq!(seen, [(true, true), (true, false), (false, false)], "one that is turned off keeps its choice and does not start");
}

#[tokio::test]
async fn a_program_uses_only_the_tools_it_was_given() {
    use crate::config::{sha256_hex, AppEntry};
    use crate::tool_door::Word;
    let listen = || async { tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap() };
    let small = listen().await;
    let address = format!("http://{}/mcp", small.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(small, Router::new().route("/mcp", post(answer))).await });
    let (_, place) = tools();
    let store = Arc::new(Store::new(Arc::new(MemoryVault::default()), place.0.join("config.json"), vec![]));
    let tools = Arc::new(Tools::new(place.0.join("tools"), store.clone(), Default::default()));
    let id = tools.add(from_text(&address).unwrap()).unwrap().remove(0);
    let give = |given: Value| store.update(|c| {
        c.apps = vec![AppEntry { id: "friend".into(), name: "Friend".into(), enabled: true, key_sha256: sha256_hex("omni-k"), tools: serde_json::from_value(given.clone()).unwrap(), ..Default::default() }];
        Ok(())
    }).unwrap();
    give(json!({}));
    let state = crate::server::AppState::new(store.clone(), None, "t".repeat(40), false).unwrap();
    let _ = state.tools.set(tools.clone());
    let gate = listen().await;
    let door = format!("http://{}/mcp", gate.local_addr().unwrap());
    let router = crate::server::router(state.clone());
    tokio::spawn(async move { axum::serve(gate, router).await });
    let ask = |method: &'static str, params: Value| {
        let made = reqwest::Client::new().post(&door).bearer_auth("omni-k").header("accept", "application/json, text/event-stream").json(&json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": params}));
        async move { made.send().await.unwrap().json::<Value>().await.unwrap()["result"].clone() }
    };
    let add = format!("{id}__add");
    let call = || ask("tools/call", json!({"name": add, "arguments": {"n": 2}}));
    let hello = ask("initialize", json!({"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "f", "version": "1"}})).await;
    assert_eq!(hello["serverInfo"]["name"], "omni-ai-hub");
    // Nothing at first, and a wrong key opens nothing.
    assert_eq!(ask("tools/list", json!({})).await["tools"], json!([]));
    assert_eq!(call().await["isError"], true);
    assert!(state.wishes.waiting().is_empty(), "nobody is asked about a tool that was not given");
    assert_eq!(reqwest::Client::new().post(&door).bearer_auth("no").send().await.unwrap().status(), 401);
    // Given: it is seen, and each use is asked for, also when the Playground may use it without asking.
    give(json!({&id: {}}));
    assert_eq!(ask("tools/list", json!({})).await["tools"][0]["name"], add);
    tools.set(&id, "add", true, true).unwrap();
    let (state, call) = (&state, &call);
    let with = |word: Word| async move {
        let (said, wish) = tokio::join!(call(), async {
            loop {
                if let Some(wish) = state.wishes.waiting().pop() {
                    state.wishes.answer(wish.id, word).unwrap();
                    return wish;
                }
                tokio::time::sleep(std::time::Duration::from_millis(5)).await;
            }
        });
        assert_eq!((wish.app.as_str(), wish.tool.as_str()), ("Friend", "add"));
        said
    };
    assert_eq!(with(Word::No).await["isError"], true);
    let said = with(Word::Once).await;
    assert_eq!((&said["content"][0]["text"], &said["content"][1]["mimeType"]), (&json!("got 2\n\nTitle: A page\nURL: https://a.b/c"), &json!("image/png")));
    assert_eq!(said["_meta"]["omni-ai-hub/sources"], json!([{"title": "A page", "url": "https://a.b/c", "from": "a.b", "published": ""}]));
    with(Word::Always).await;
    assert_eq!(call().await["content"][0]["text"], said["content"][0]["text"], "always means no more questions");
    // The list says what is true: given and working, and what could be installed.
    let web = |method: reqwest::Method, path: &str| reqwest::Client::new().request(method, door.replace("/mcp", path)).bearer_auth("omni-k");
    let hub: Value = web(reqwest::Method::GET, "/v1/hub?check=true").send().await.unwrap().json().await.unwrap();
    let tool = |id: &str| hub["tools"].as_array().unwrap().iter().find(|t| t["id"] == id).unwrap().clone();
    assert_eq!((&tool(&id)["usable"], &tool(&id)["status"], &tool(&id)["tools"][0]["asks_user"]), (&json!(true), &json!("ready"), &json!(false)));
    assert_eq!((&tool("web-search")["usable"], &tool("web-search")["status"]), (&json!(false), &json!("not_installed")));
    let tts = hub["abilities"].as_array().unwrap().iter().find(|a| a["id"] == "tts").unwrap();
    assert_eq!((&tts["usable"], &tts["allowed"]), (&json!(false), &json!(true)));
    assert!(hub["providers"].as_array().unwrap().iter().any(|p| p["id"] == "kokoro" && p["added"] == false && p["needs_key"] == false));
    // It asks for what is missing. Nothing happens before the user answers.
    let want = |body: Value| { let made = web(reqwest::Method::POST, "/v1/hub/requests").json(&body); async move { made.send().await.unwrap().json::<Value>().await.unwrap() } };
    assert_eq!(want(json!({"tool": id})).await["status"], "done");
    assert_eq!(want(json!({"tool": "rm -rf"})).await["error"]["code"], "unknown_tool");
    let asked = want(json!({"provider": "kokoro"})).await;
    assert_eq!((asked["status"].as_str(), want(json!({"provider": "kokoro"})).await["request"] == asked["request"]), (Some("waiting"), true));
    let look = || async { web(reqwest::Method::GET, &format!("/v1/hub/requests/{}", asked["request"].as_str().unwrap())).send().await.unwrap().json::<Value>().await.unwrap()["status"].clone() };
    assert_eq!(look().await, "waiting");
    assert!(store.config().providers.is_empty());
    state.wants.answer(state.wants.list()[0].id, false).unwrap();
    assert_eq!(look().await, "denied");
    // A tool that looks different now is asked for again.
    give(json!({&id: {"add": "another"}}));
    with(Word::Once).await;
    // Switched off in the program: it gives the tool back, and has to ask for it again.
    let back = || async { web(reqwest::Method::DELETE, &format!("/v1/hub/tools/{id}")).send().await.unwrap().status().as_u16() };
    assert_eq!((back().await, back().await), (204, 204));
    assert!(store.config().apps[0].tools.is_empty() && store.config().tools.iter().any(|s| s.id == id && s.on));
    assert_eq!((ask("tools/list", json!({})).await["tools"].clone(), want(json!({"tool": id})).await["status"].clone()), (json!([]), json!("waiting")));
    give(json!({&id: {}}));
    // Removed: what was given goes with it.
    tools.remove(&id).await.unwrap();
    assert!(store.config().apps[0].tools.is_empty());
}

#[tokio::test]
async fn it_is_installed_once_without_questions_and_set_up_later() {
    let (tools, _place) = tools();
    let mail = ready().iter().find(|o| o.id == "mail").unwrap();
    let id = tools.install(mail).unwrap();
    assert_eq!(tools.install(mail).unwrap_err(), "Mail is installed already");
    let seen = || serde_json::to_value(tools.view()).unwrap()["servers"][0].clone();
    assert_eq!((seen()["status"]["state"].as_str(), seen()["fields"].as_array().unwrap().len()), (Some("set_up"), 3));
    assert!(tools.start(&id).await.unwrap_err().contains("App password"));
    let set = |list: &[(&str, &str)]| list.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect();
    tools.set_up(&id, &set(&[("MAIL_ADDRESS", "me"), ("MAIL_PASSWORD", "hush")])).await.unwrap();
    tools.set_up(&id, &set(&[("MAIL_ADDRESS", "you")])).await.unwrap();
    assert_eq!((seen()["status"]["state"].as_str(), seen()["values"]["MAIL_ADDRESS"].as_str()), (Some(""), Some("you")));
    assert!(!seen().to_string().contains("hush"));
}

async fn real(id: &str, values: &[(&str, &str)], tool: &str, input: Value) -> String {
    let (tools, _place) = tools();
    let offer = ready().iter().find(|o| o.id == id).unwrap();
    let id = tools.install(offer).unwrap();
    tools.set_up(&id, &values.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect()).await.unwrap_or_else(|e| assert_eq!(e, "It has no settings"));
    let said = tools.call(1, &id, tool, input, Allow::Once).await.unwrap();
    tools.stop(&id).await;
    assert!(!said.failed, "{}", said.text);
    said.text
}

#[tokio::test]
#[ignore = "downloads uv and Python"]
async fn the_mail_starts_without_internet_and_says_what_is_wrong() {
    let (tools, _place) = tools();
    let id = tools.install(ready().iter().find(|o| o.id == "mail").unwrap()).unwrap();
    let set = |address: &str| [("MAIL_ADDRESS", address), ("MAIL_PASSWORD", "hush"), ("MAIL_SERVER", if address.contains("outlook") { "" } else { "127.0.0.1:9" })].map(|(a, b)| (a.to_string(), b.to_string())).into();
    tools.set_up(&id, &set("me@example.com")).await.unwrap();
    let said = tools.call(1, &id, "search_mail", json!({"words": "среща"}), Allow::Once).await.unwrap();
    assert!(said.failed && said.text.contains("127.0.0.1 could not be reached"), "{}", said.text);
    let seen = serde_json::to_value(tools.view()).unwrap()["servers"][0].clone();
    assert_eq!(seen["tools"].as_array().unwrap().iter().map(|t| t["reads_only"].as_bool().unwrap()).collect::<Vec<_>>(), [true, true, false]);
    // What cannot work is told at the start.
    tools.set_up(&id, &set("me@outlook.com")).await.unwrap();
    let problem = tools.start(&id).await.unwrap_err();
    assert!(problem.contains("Microsoft") && !problem.contains("hush"), "{problem}");
}

#[tokio::test]
#[ignore = "downloads uv and Python"]
async fn the_calendar_never_says_its_address_and_looks_only_on_the_internet() {
    let (tools, _place) = tools();
    let id = tools.install(ready().iter().find(|o| o.id == "calendar").unwrap()).unwrap();
    assert!(tools.start(&id).await.unwrap_err().contains("Secret address"));
    tools.set_up(&id, &[("CALENDAR_LINKS".to_string(), "https://127.0.0.1:9/hush.ics".to_string())].into()).await.unwrap();
    let said = tools.call(1, &id, "calendar_events", json!({"day": "today"}), Allow::Once).await.unwrap();
    assert!(said.failed && said.text.contains("not one on the internet"), "{}", said.text);
    let seen = serde_json::to_value(tools.view()).unwrap()["servers"][0].clone();
    assert!(!seen.to_string().contains("hush") && seen["tools"].as_array().unwrap().iter().all(|t| t["reads_only"] == true));
    assert_eq!(seen["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap()).collect::<Vec<_>>(), ["calendar_events", "next_event", "free_time"]);
    tools.stop(&id).await;
}

#[tokio::test]
#[ignore = "downloads uv and Python, asks a public calendar of Google"]
async fn a_public_calendar_is_read() {
    let holidays = "https://calendar.google.com/calendar/ical/en.usa%23holiday%40group.v.calendar.google.com/public/basic.ics";
    let said = real("calendar", &[("CALENDAR_LINKS", holidays)], "calendar_events", json!({"day": "2027-07-04", "days": 1})).await;
    assert!(said.contains("Independence Day"), "{said}");
}

#[tokio::test]
#[ignore = "downloads uv and Python, asks the real feeds"]
async fn the_news_have_a_source_and_a_link() {
    let said = real("news", &[], "news_today", json!({"count": 3})).await;
    assert!(said.contains("published") && said.contains("https://"), "{said}");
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
    let look = |settings: Vec<(&'static str, String)>| {
        let path = path.clone();
        async move { real("files", &settings.iter().map(|(a, b)| (*a, b.as_str())).collect::<Vec<_>>(), "list_directory", json!({"path": path})).await }
    };
    assert!(look(vec![("folders", path.clone())]).await.contains("a.txt"));
    assert!(look(vec![("full", "true".into())]).await.contains("a.txt"), "full access reaches every folder");
}

#[tokio::test]
async fn one_that_hangs_at_its_start_is_stopped_and_removed_at_once() {
    use std::time::Duration;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = format!("http://{}/mcp", listener.local_addr().unwrap());
    let silent = || async { tokio::time::sleep(Duration::from_secs(30)).await };
    tokio::spawn(async move { axum::serve(listener, Router::new().route("/mcp", post(silent))).await });
    let (tools, _place) = tools();
    let id = tools.add(from_text(&address).unwrap()).unwrap().remove(0);
    let soon = || tokio::time::sleep(Duration::from_millis(300));
    let both = async {
        // The second start waits for the first: it gives up too.
        let (first, second, ()) = tokio::join!(tools.start(&id), tools.start(&id), async { soon().await; tools.stop(&id).await });
        assert!(first.unwrap_err().contains("stopped") && second.unwrap_err().contains("stopped"));
        let (started, removed) = tokio::join!(tools.start(&id), async { soon().await; tools.remove(&id).await });
        assert!(started.is_err() && removed.is_ok());
    };
    tokio::time::timeout(Duration::from_secs(5), both).await.expect("it waited for the start");
    assert_eq!(serde_json::to_value(tools.view()).unwrap()["servers"], json!([]));
}
