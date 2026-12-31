//! The shared tools for other programs: one MCP address, `/mcp`, with the key of the program.
//!
//! A program sees only the tools the user gave it in Connections, and none at first. Before it uses
//! one, the user is asked in the window. What is allowed in the Playground does not count here.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::body::Body;
use axum::extract::{Extension, Request, State};
use axum::response::{IntoResponse, Response};
use rmcp::model::{CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, Implementation, ListToolsResult, PaginatedRequestParams, ServerCapabilities, ServerConfig, Tool};
use rmcp::service::RequestContext;
use rmcp::transport::streamable_http_server::{session::never::NeverSessionManager, StreamableHttpServerConfig, StreamableHttpService};
use rmcp::{ErrorData, RoleServer, ServerHandler};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::sync::oneshot;

use crate::server::{Caller, Shared};
use crate::tool_specs::call_name;
use crate::tools::Said;
use crate::info;

/// How long a program waits for the user.
const PATIENCE: Duration = Duration::from_secs(120);
/// A server that starts slowly must not hold back the list of the others.
const LISTING: Duration = Duration::from_secs(20);
const MOST_WAITING: usize = 5;
const MAX_BODY: usize = 8 * 1024 * 1024;

#[derive(Debug, Deserialize, Clone, Copy, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Word {
    Once,
    Always,
    No,
}

/// A program that wants to use a tool, as the window shows it.
#[derive(Debug, Clone, Serialize)]
pub struct Wish {
    pub id: u64,
    pub app: String,
    pub server: String,
    pub tool: String,
    pub input: String,
    /// It was allowed, but looks different now.
    pub changed: bool,
}

#[derive(Default)]
pub struct Wishes(Mutex<Vec<(Wish, oneshot::Sender<Word>)>>);

/// The question goes away with the one who asked.
struct Open<'a>(&'a Wishes, u64);
impl Drop for Open<'_> {
    fn drop(&mut self) {
        self.0 .0.lock().unwrap().retain(|(w, _)| w.id != self.1);
    }
}

impl Wishes {
    pub fn waiting(&self) -> Vec<Wish> {
        self.0.lock().unwrap().iter().map(|(w, _)| w.clone()).collect()
    }

    pub fn answer(&self, id: u64, word: Word) -> Result<(), String> {
        let mut list = self.0.lock().unwrap();
        let at = list.iter().position(|(w, _)| w.id == id).ok_or("The program stopped waiting")?;
        list.remove(at).1.send(word).map_err(|_| "The program stopped waiting".into())
    }

    async fn ask(&self, wish: Wish, bell: &tokio::sync::Notify) -> Result<Word, String> {
        let (say, heard) = oneshot::channel();
        let open = Open(self, wish.id);
        {
            let mut list = self.0.lock().unwrap();
            if list.len() >= MOST_WAITING {
                return Err("Other tools wait for an answer in Omni AI Hub. Try again later.".into());
            }
            list.push((wish, say));
        }
        bell.notify_one();
        let word = tokio::time::timeout(PATIENCE, heard).await;
        drop(open);
        word.ok().and_then(Result::ok).ok_or_else(|| "The user did not answer in Omni AI Hub.".into())
    }
}

pub struct Door {
    pub state: Shared,
    pub caller: Caller,
}

impl Door {
    /// The servers this program may use now, by id and name.
    fn servers(&self) -> Vec<(String, String)> {
        let config = self.state.store.config();
        // Read again each time: the user may have changed it while a question was open.
        let Some(app) = self.caller.app().and_then(|a| config.apps.iter().find(|b| b.id == a.id && b.enabled)) else { return Vec::new() };
        config.tools.iter().filter(|s| s.on && app.tools.contains_key(&s.id)).map(|s| (s.id.clone(), s.name.clone())).collect()
    }

    pub async fn list(&self) -> Vec<Tool> {
        let Some(tools) = self.state.tools.get() else { return Vec::new() };
        let jobs = self.servers().into_iter().map(|(id, _)| async move {
            // It goes on starting when the program does not wait.
            let (starting, name) = (tools.clone(), id.clone());
            let _ = tokio::time::timeout(LISTING, tokio::spawn(async move { starting.start(&name).await })).await;
            let shown = |t: Tool| {
                let mut made = Tool::new_with_raw(call_name(&id, &t.name), t.description, t.input_schema);
                (made.title, made.annotations) = (t.title, t.annotations);
                made
            };
            tools.known(&id).into_iter().map(shown).collect::<Vec<_>>()
        });
        futures_util::future::join_all(jobs).await.into_iter().flatten().collect()
    }

    async fn call(&self, name: &str, input: Value) -> Result<Said, String> {
        let tools = self.state.tools.get().ok_or("There are no tools here")?;
        let mine = || self.servers().into_iter().find(|(id, _)| name.starts_with(&call_name(id, "")));
        let nothing = || format!("There is no tool {name} for this program. The user gives tools to a program in Omni AI Hub, Connections.");
        let (id, server) = mine().ok_or_else(nothing)?;
        tools.start(&id).await?;
        let tool = tools.known(&id).into_iter().find(|t| call_name(&id, &t.name) == name).ok_or_else(nothing)?;
        let looks = crate::tools::mark(&tool);
        let app_id = &self.caller.id;
        let before = self.state.store.config().apps.iter().find(|a| a.id == *app_id).and_then(|a| a.tools.get(&id)?.get(tool.name.as_ref()).cloned());
        if before.as_ref() != Some(&looks) {
            let wish = Wish {
                id: rand::random::<u32>().into(), app: self.caller.name.clone(), server, tool: tool.name.to_string(),
                input: serde_json::to_string_pretty(&input).unwrap_or_default(), changed: before.is_some(),
            };
            match self.state.wishes.ask(wish, &self.state.requests.bell).await? {
                Word::No => return Err("The user did not allow this. Do not try again unless they ask for it.".into()),
                Word::Once => {}
                Word::Always => self.state.store.update(|config| {
                    if let Some(given) = config.apps.iter_mut().find(|a| a.id == *app_id).and_then(|a| a.tools.get_mut(&id)) {
                        given.insert(tool.name.to_string(), looks.clone());
                    }
                    Ok(())
                })?,
            }
            // It may have been taken away, or changed, while the question was open.
            mine().ok_or_else(nothing)?;
            if tools.known(&id).iter().find(|t| t.name == tool.name).map(crate::tools::mark) != Some(looks) {
                return Err("The tool has changed. Try again.".into());
            }
        }
        info!("Tool used by {app_id}: {id}, {}", tool.name);
        tools.run(&id, &tool.name, input).await
    }
}

impl ServerHandler for Door {
    fn get_info(&self) -> ServerConfig {
        let mut about = ServerConfig::new(ServerCapabilities::builder().enable_tools().build());
        about.server_info = Implementation::new("omni-ai-hub", env!("CARGO_PKG_VERSION"));
        about
    }

    async fn list_tools(&self, _: Option<PaginatedRequestParams>, _: RequestContext<RoleServer>) -> Result<ListToolsResult, ErrorData> {
        Ok(ListToolsResult::with_all_items(self.list().await))
    }

    async fn call_tool(&self, asked: CallToolRequestParams, _: RequestContext<RoleServer>) -> Result<CallToolResponse, ErrorData> {
        let input = asked.arguments.map(Value::Object).unwrap_or_default();
        // A model has to read what went wrong, so it is an answer and not an error of the protocol.
        let mut sources = Vec::new();
        let mut made = match self.call(&asked.name, input).await {
            Err(problem) => CallToolResult::error(vec![ContentBlock::text(problem)]),
            Ok(said) => {
                sources = said.sources;
                let picture = |p: &String| p.strip_prefix("data:")?.split_once(";base64,").map(|(kind, data)| ContentBlock::image(data, kind));
                let blocks = [ContentBlock::text(said.text)].into_iter().chain(said.pictures.iter().filter_map(picture)).collect();
                if said.failed { CallToolResult::error(blocks) } else { CallToolResult::success(blocks) }
            }
        };
        // Beside the text, so that a program can show them itself and the model does not read them twice.
        if !sources.is_empty() {
            made.meta = serde_json::from_value(serde_json::json!({ "omni-ai-hub/sources": sources })).ok();
        }
        Ok(made.into())
    }
}

pub async fn door(State(state): State<Shared>, Extension(caller): Extension<Caller>, request: Request<Body>) -> Response {
    let settings = StreamableHttpServerConfig::default().with_legacy_session_mode(false).with_json_response(true).with_max_request_body_bytes(MAX_BODY);
    let service = StreamableHttpService::new(move || Ok(Door { state: state.clone(), caller: caller.clone() }), Arc::new(NeverSessionManager::default()), settings);
    service.handle(request).await.map(Body::new).into_response()
}
