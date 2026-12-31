//! What the Hub gives a program, in one list (`GET /v1/hub`), and how a program asks for what is
//! missing (`POST /v1/hub/requests`). A program only asks: the user says yes in the window, and
//! then the Hub installs it and turns it on. Only what we have checked can be asked for by name.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use axum::body::Bytes;
use axum::extract::{Extension, Path, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post, put};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::config::{abilities, Config};
use crate::presets::{Preset, PRESETS};
use crate::remembered;
use crate::server::{bad_request, error_answer, parse_object, AppState, Caller, Shared};
use crate::tool_specs::{self, Offer};
use crate::upstream::UpstreamError;

const PATIENCE: Duration = Duration::from_secs(5 * 60);
/// How long the outcome can be read.
const KEPT: Duration = Duration::from_secs(60 * 60);
const MOST_WAITING: usize = 3;
const MOST_WORKING: usize = 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Stage {
    Waiting,
    Working,
    /// The user has something to do in the window: a key, a sign-in, a setting.
    NeedsUser,
    Done,
    Failed,
    Denied,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Tool,
    Provider,
    Model,
}

/// Something a program asked for, as the window shows it.
#[derive(Debug, Clone, Serialize)]
pub struct Want {
    pub id: u64,
    #[serde(skip)]
    pub app: String,
    pub app_name: String,
    pub kind: Kind,
    /// Of the installed tool, the ready one, or the preset.
    pub what: String,
    pub name: String,
    pub about: String,
    /// What to know before a yes: who gets the text, what it can do.
    pub warning: String,
    pub installed: bool,
    /// Bytes to download; 0 = not known.
    pub size: u64,
    /// A model (control.rs): who has it, its voice, and its line in the downloads.
    #[serde(skip)]
    pub wish: Option<crate::control::Wish>,
    /// The name to ask for, once it is there.
    pub model: Option<String>,
    pub status: Stage,
    pub problem: String,
    #[serde(skip)]
    at: Option<Instant>,
}

/// Pages of the window a program may open, besides its own, the abilities and the tools one by one.
const PLACES: [&str; 4] = ["tools", "providers", "downloads", "tasks"];

/// What the window should do now.
#[derive(Debug, Clone, PartialEq)]
pub enum News {
    /// Come up; on the page of this program, on "ability:chat" where the model for it is chosen,
    /// on "tool:calendar" where that tool is set up, or on "place:tools", one of PLACES.
    Open(Option<String>),
    /// Something was changed from outside.
    Changed,
}

#[derive(Default)]
pub struct Window {
    pub bell: tokio::sync::Notify,
    news: Mutex<Vec<News>>,
}

impl Window {
    fn tell(&self, news: News) {
        let mut list = self.news.lock().unwrap();
        if !list.contains(&news) {
            list.push(news);
        }
        self.bell.notify_one();
    }

    pub fn take(&self) -> Vec<News> {
        std::mem::take(&mut self.news.lock().unwrap())
    }
}

#[derive(Default)]
pub struct Wants {
    list: Mutex<Vec<Want>>,
    /// Allowed beforehand: nobody is asked, the work begins.
    begin: Mutex<Vec<Want>>,
    pub bell: tokio::sync::Notify,
}

impl Wants {
    fn open(&self) -> std::sync::MutexGuard<'_, Vec<Want>> {
        let mut list = self.list.lock().unwrap();
        list.retain(|w| w.at.is_none_or(|at| at.elapsed() < if w.status == Stage::Waiting { PATIENCE } else { KEPT }));
        list
    }

    pub fn list(&self) -> Vec<Want> {
        self.open().clone()
    }

    fn ask(&self, mut want: Want) -> Result<Want, UpstreamError> {
        let mut list = self.open();
        let same = |w: &Want| w.app == want.app && w.kind == want.kind && w.what == want.what;
        // Pressed twice: the same question.
        if let Some(there) = list.iter().find(|w| same(w) && w.wish == want.wish && matches!(w.status, Stage::Waiting | Stage::Working | Stage::NeedsUser)) {
            return Ok(there.clone());
        }
        if list.iter().filter(|w| w.status == want.status).count() >= if want.status == Stage::Waiting { MOST_WAITING } else { MOST_WORKING } {
            return Err(UpstreamError::new(429, "Other requests are waiting for an answer in Omni AI Hub.", "too_many_requests", "rate_limit_error"));
        }
        list.retain(|w| !same(w));
        want.at = Some(Instant::now());
        list.push(want.clone());
        if want.status == Stage::Working {
            self.begin.lock().unwrap().push(want.clone());
            self.bell.notify_one();
        }
        Ok(want)
    }

    pub fn to_begin(&self) -> Vec<Want> {
        std::mem::take(&mut self.begin.lock().unwrap())
    }

    pub fn has(&self, id: u64, model: String) {
        if let Some(want) = self.open().iter_mut().find(|w| w.id == id) {
            want.model = Some(model);
        }
    }

    /// Moves one on. None when it is gone or was answered already.
    pub fn answer(&self, id: u64, allow: bool) -> Option<Want> {
        let mut list = self.open();
        let want = list.iter_mut().find(|w| w.id == id && w.status == Stage::Waiting)?;
        want.status = if allow { Stage::Working } else { Stage::Denied };
        want.at = Some(Instant::now());
        Some(want.clone())
    }

    pub fn finish(&self, id: u64, status: Stage, problem: &str) {
        if let Some(want) = self.open().iter_mut().find(|w| w.id == id) {
            (want.status, want.problem) = (status, problem.into());
        }
    }

    pub fn forget(&self, id: u64) {
        self.open().retain(|w| w.id != id);
    }
}

/// What the Hub can add by itself, without a key or a sign-in.
pub fn one_click(preset: &Preset) -> bool {
    preset.key_optional && !preset.base_url.is_empty()
}

fn listed() -> impl Iterator<Item = &'static Preset> {
    PRESETS.iter().filter(|p| ["own", "unofficial", "local", "cloud"].contains(&p.category))
}

/// The tools of the user and the ready ones that are not installed. `given` only for this program.
fn tools(state: &AppState, caller: &Caller, config: &Config) -> Vec<Value> {
    let Some(all) = state.tools.get() else { return Vec::new() };
    let given = caller.app().map(|a| &a.tools);
    let view = serde_json::to_value(all.view()).unwrap_or_default();
    let mut list = Vec::new();
    for server in view["servers"].as_array().into_iter().flatten() {
        let id = server["id"].as_str().unwrap_or("");
        let mine = given.and_then(|g| g.get(id));
        let on = server["on"] == true;
        let status = match server["status"]["state"].as_str().unwrap_or("") {
            _ if !on => "off",
            // It starts by itself with the first use.
            "" => "not_started",
            status => status,
        };
        let about = tool_specs::ready().iter().find(|o| server["ready"] == o.id.as_str()).map_or("", |o| o.about.as_str());
        let mut entry = json!({"id": id, "name": server["name"], "about": about, "installed": true, "given": mine.is_some(), "status": status,
            "usable": mine.is_some() && matches!(status, "ready" | "not_started" | "starting" | "downloading")});
        // What a tool can do, and what went wrong with it, only for who may use it.
        if let Some(mine) = mine {
            entry["problem"] = server["status"]["problem"].clone();
            let each = server["tools"].as_array().into_iter().flatten().filter(|t| t["on"] == true);
            entry["tools"] = each.map(|t| json!({"name": t["call"], "title": t["title"], "about": t["about"], "input": t["input"], "asks_user": !mine.contains_key(t["name"].as_str().unwrap_or(""))})).collect();
        }
        list.push(entry);
    }
    let missing = tool_specs::ready().iter().filter(|o| o.installs() && !config.tools.iter().any(|s| s.ready == o.id));
    list.extend(missing.map(|o| json!({"id": o.id, "name": o.name, "about": o.about, "installed": false, "given": false, "status": "not_installed", "usable": false})));
    list
}

#[derive(Deserialize)]
struct Look {
    /// Starts the tools this program was given, so that their status is what is true now.
    #[serde(default)]
    check: bool,
}

/// One ability as this program has it.
fn does(state: &AppState, caller: &Caller, config: &Config, (ability, name): (&str, &str)) -> Value {
    let troubles = state.health.list();
    let model = caller.chosen(config, ability).iter().find(|m| caller.allows_model(m));
    let provider = model.and_then(|m| config.provider(m.split_once('/')?.0));
    let allowed = caller.allows_service(ability);
    // The chat model stands in for seeing and deciding when nothing was chosen, but it may not be made for that.
    let stand_in = model.is_some_and(|m| {
        let services = m.split_once('/').and_then(|(p, m)| config.provider(p)?.model_services(m));
        !services.is_some_and(|s| s.iter().any(|s| s == ability || (ability == crate::config::COMPACT && s == "chat")))
    });
    json!({"id": ability, "model": name, "allowed": allowed, "usable": allowed && model.is_some() && !stand_in, "in_use": model, "own": caller.own(config, ability), "stand_in": stand_in, "local": provider.map(|p| p.is_local()),
        "settings": remembered::shown(caller.app(), ability), "can_set": remembered::can_set(ability), "languages": provider.and_then(|p| crate::media::languages(p, ability)),
        "problem": model.and_then(|m| troubles.iter().find(|t| t.model == *m)).map(|t| &t.message)})
}

async fn choose(State(state): State<Shared>, Extension(caller): Extension<Caller>, Path(id): Path<String>, raw: Bytes) -> Response {
    let Some(ability) = abilities().find(|(ability, _)| *ability == id) else {
        return error_answer(&UpstreamError::new(404, format!("There is no ability \"{id}\". GET /v1/hub lists them."), "unknown_ability", "invalid_request_error"));
    };
    let before = state.store.config();
    let chosen = parse_object(&raw).and_then(|body| {
        let wrong = || Err(bad_request("Say {\"model\": \"provider/model\"}, or null for everybody's choice, and {\"settings\": {…}}, or null to forget them.", "invalid_request"));
        let (model, settings) = (body.get("model"), body.get("settings"));
        if model.is_none() && settings.is_none() || model.is_some_and(|m| !m.is_null() && !m.is_string()) || settings.is_some_and(|s| !s.is_null() && !s.is_object()) {
            return wrong();
        }
        let after = model.map(|m| caller.choose(&state, ability.0, m.as_str())).transpose()?.unwrap_or_else(|| caller.clone());
        let after = match settings {
            // Half of what was asked is worse than nothing.
            Some(settings) => after.set(&state, ability.0, settings.as_object()).inspect_err(|_| {
                if model.is_some() {
                    if before.settings.one_choice {
                        let _ = state.store.update(|config| {
                            match before.uses.get(ability.0) {
                                Some(list) => drop(config.uses.insert(ability.0.into(), list.clone())),
                                None => drop(config.uses.remove(ability.0)),
                            }
                            Ok(())
                        });
                    } else {
                        let _ = caller.choose(&state, ability.0, caller.own(&before, ability.0).map(String::as_str));
                    }
                }
            })?,
            None => after,
        };
        Ok((after, model.is_some()))
    });
    match chosen {
        Ok((caller, model_changed)) => {
            let config = state.store.config();
            state.window.tell(News::Changed);
            let answers = if config.settings.one_choice { caller.chosen(&config, ability.0).first().filter(|m| before.uses.get(ability.0).and_then(|l| l.first()) != Some(*m)) } else { caller.own(&config, ability.0) };
            if let Some(model) = answers.filter(|_| model_changed) {
                tokio::spawn(crate::room::choose(state.clone(), ability.0.into(), model.clone()));
            }
            Json(does(&state, &caller, &config, ability)).into_response()
        }
        Err(error) => error_answer(&error),
    }
}

async fn open(State(state): State<Shared>, Extension(caller): Extension<Caller>, raw: Bytes) -> Response {
    let page = if raw.is_empty() { Ok(None) } else { parse_object(&raw).map(|body| body.get("page").filter(|p| !p.is_null()).cloned()) };
    match page {
        Ok(None) => state.window.tell(News::Open(None)),
        Ok(Some(page)) if page == "program" => state.window.tell(News::Open(caller.app().map(|a| a.id.clone()))),
        Ok(Some(page)) => match abilities().find(|(id, name)| page == *id || page == *name) {
            Some((ability, _)) => state.window.tell(News::Open(Some(format!("ability:{ability}")))),
            None => {
                let page = page.as_str().unwrap_or("");
                let config = state.store.config();
                let known = |id: &str| config.tools.iter().any(|s| s.id == id || s.ready == id) || tool_specs::ready().iter().any(|o| o.id == id);
                match page.strip_prefix("tool:") {
                    Some(id) if !id.is_empty() && known(id) => state.window.tell(News::Open(Some(page.into()))),
                    Some(id) => return error_answer(&bad_request(format!("There is no tool \"{id}\". GET /v1/hub lists them."), "unknown_tool")),
                    None if PLACES.contains(&page) => state.window.tell(News::Open(Some(format!("place:{page}")))),
                    None => return error_answer(&bad_request("The page is \"program\", an ability such as \"chat\" or \"tts\", \"tool:calendar\", \"tools\", \"providers\", \"downloads\", \"tasks\", or nothing.", "invalid_request")),
                }
            }
        },
        Err(error) => return error_answer(&error),
    }
    StatusCode::NO_CONTENT.into_response()
}

async fn hub(State(state): State<Shared>, Extension(caller): Extension<Caller>, Query(look): Query<Look>) -> Response {
    if look.check {
        crate::tool_door::Door { state: state.clone(), caller: caller.clone() }.list().await;
    }
    let config = state.store.config();
    let provider = |p: &'static Preset| {
        json!({"id": p.id, "name": p.name, "about": p.description, "services": p.services, "added": config.providers.iter().any(|x| x.preset == p.id),
            "where": if matches!(p.category, "own" | "local") { "local" } else { "online" }, "needs_key": !p.key_optional})
    };
    Json(json!({
        "object": "hub", "app": "Omni AI Hub", "version": env!("CARGO_PKG_VERSION"), "one_choice": config.settings.one_choice,
        "abilities": abilities().map(|a| does(&state, &caller, &config, a)).collect::<Vec<_>>(),
        "tools": tools(&state, &caller, &config),
        "providers": listed().map(provider).collect::<Vec<_>>(),
    }))
    .into_response()
}

/// What is asked for, or None when the program has it already.
fn wanted(state: &AppState, caller: &Caller, body: &serde_json::Map<String, Value>) -> Result<Option<Want>, UpstreamError> {
    let Some(app) = caller.app() else { return Err(bad_request("Only a connected program can ask.", "not_a_program")) };
    let text = |name: &str| body.get(name).and_then(Value::as_str).unwrap_or("");
    let config = state.store.config();
    let want = |kind, what: &str, name: &str, about: &str, warning: &str, installed| Want {
        id: rand::random::<u32>().into(), app: app.id.clone(), app_name: app.name.clone(), kind, what: what.into(), name: name.into(), about: about.into(),
        warning: warning.into(), installed, size: 0, wish: None, model: None, status: Stage::Waiting, problem: String::new(), at: None,
    };
    match (text("tool"), text("provider")) {
        (tool, "") if !tool.is_empty() => {
            let ready = |id: &str| tool_specs::ready().iter().find(|o| o.id == id && o.installs());
            let there = config.tools.iter().find(|s| s.id == tool).or_else(|| config.tools.iter().find(|s| s.ready == tool));
            let offer: Option<&Offer> = there.map_or_else(|| ready(tool), |s| ready(&s.ready));
            let (about, note) = offer.map_or(("", ""), |o| (o.about.as_str(), o.note.as_str()));
            match there {
                Some(s) if s.on && app.tools.contains_key(&s.id) => Ok(None),
                Some(s) => Ok(Some(want(Kind::Tool, &s.id, &s.name, about, note, true))),
                None => offer.map(|o| Some(want(Kind::Tool, &o.id, &o.name, about, note, false))).ok_or_else(|| bad_request(format!("There is no tool \"{tool}\". GET /v1/hub lists them."), "unknown_tool")),
            }
        }
        ("", provider) if !provider.is_empty() => {
            let preset = listed().find(|p| p.id == provider).ok_or_else(|| bad_request(format!("There is no provider \"{provider}\". GET /v1/hub lists them."), "unknown_provider"))?;
            let there = config.providers.iter().any(|p| p.preset == preset.id);
            let mut asked = want(Kind::Provider, preset.id, preset.name, preset.description, preset.warning, false);
            // Only what stays on this computer: the others send what is said to somebody.
            if app.may_get && preset.category == "own" {
                asked.status = Stage::Working;
            }
            Ok((!there).then_some(asked))
        }
        _ => Err(bad_request("Say one thing: {\"model\": \"ollama/gemma4:e4b\"}, {\"tool\": \"web-search\"} or {\"provider\": \"kokoro\"}.", "invalid_request")),
    }
}

/// A model to have, or the one that is there already.
async fn wanted_model(state: &AppState, caller: &Caller, body: &serde_json::Map<String, Value>) -> Result<Result<Want, String>, UpstreamError> {
    let Some(app) = caller.app() else { return Err(bad_request("Only a connected program can ask.", "not_a_program")) };
    let text = |name: &str| body.get(name).and_then(Value::as_str).unwrap_or("").trim();
    if body.contains_key("tool") || body.contains_key("provider") {
        return Err(bad_request("Say one thing: a model, a tool or a provider.", "invalid_request"));
    }
    let wish = match crate::control::wish(state, text("model"), text("language"), text("voice")).await? {
        crate::control::Found::Here(model) => return Ok(Err(model)),
        crate::control::Found::ToGet(wish) => wish,
    };
    Ok(Ok(Want {
        id: rand::random::<u32>().into(), app: app.id.clone(), app_name: app.name.clone(), kind: Kind::Model, what: wish.key.clone(), name: wish.name.clone(), about: wish.about.clone(),
        warning: wish.warning.clone(), installed: wish.installed, size: wish.size, wish: Some(wish), model: None, status: if app.may_get { Stage::Working } else { Stage::Waiting }, problem: String::new(), at: None,
    }))
}

async fn ask(State(state): State<Shared>, Extension(caller): Extension<Caller>, raw: Bytes) -> Response {
    let body = match parse_object(&raw) {
        Ok(body) => body,
        Err(error) => return error_answer(&error),
    };
    let want = if body.contains_key("model") {
        match wanted_model(&state, &caller, &body).await {
            Ok(Ok(want)) => Ok(Some(want)),
            Ok(Err(model)) => return Json(json!({"request": null, "status": "done", "model": model})).into_response(),
            Err(error) => Err(error),
        }
    } else {
        wanted(&state, &caller, &body)
    };
    match want.and_then(|want| want.map(|w| state.wants.ask(w)).transpose()) {
        Ok(None) => Json(json!({"request": null, "status": "done"})).into_response(),
        Ok(Some(want)) => {
            if want.status == Stage::Waiting {
                state.requests.bell.notify_one();
            }
            (StatusCode::ACCEPTED, Json(json!({"request": want.id.to_string(), "status": want.status}))).into_response()
        }
        Err(error) => error_answer(&error),
    }
}

/// What the user still had to do may be done by now.
fn settled(state: &AppState, want: &Want) -> bool {
    let config = state.store.config();
    match want.kind {
        Kind::Model => false,
        Kind::Provider => config.providers.iter().any(|p| p.preset == want.what),
        Kind::Tool => {
            let view = state.tools.get().map(|t| serde_json::to_value(t.view()).unwrap_or_default()).unwrap_or_default();
            view["servers"].as_array().into_iter().flatten().any(|s| s["id"] == want.what.as_str() && s["status"]["state"] == "ready")
        }
    }
}

pub fn refresh(state: &AppState) {
    for want in state.wants.list().iter().filter(|w| w.status == Stage::NeedsUser && settled(state, w)) {
        state.wants.finish(want.id, Stage::Done, "");
    }
}

/// The user switched a tool off in the program's own settings. Less may be used, so nobody is asked;
/// "always allow" goes with it. The tool itself and the other programs stay as they are.
async fn give_back(State(state): State<Shared>, Extension(caller): Extension<Caller>, Path(id): Path<String>) -> Response {
    let config = state.store.config();
    if !caller.app().and_then(|a| config.apps.iter().find(|b| b.id == a.id)).is_some_and(|a| a.tools.contains_key(&id)) {
        return StatusCode::NO_CONTENT.into_response();
    }
    let gone = state.store.update(|config| {
        config.apps.iter_mut().filter(|a| a.id == caller.id).for_each(|a| drop(a.tools.remove(&id)));
        Ok(())
    });
    match gone {
        Ok(()) => {
            state.window.tell(News::Changed);
            StatusCode::NO_CONTENT.into_response()
        }
        Err(problem) => error_answer(&UpstreamError::new(500, problem, "not_saved", "server_error")),
    }
}

async fn outcome(State(state): State<Shared>, Extension(caller): Extension<Caller>, Path(id): Path<u64>) -> Response {
    refresh(&state);
    // Only its own.
    let found = state.wants.list().into_iter().find(|w| w.id == id && w.app == caller.id);
    let answer = found.map_or_else(|| json!({"status": "expired"}), |w| {
        let mut said = json!({"request": id.to_string(), "status": w.status, "problem": w.problem});
        if let Some(model) = &w.model {
            said["model"] = json!(model);
        }
        if let Some(how_far) = w.wish.as_ref().filter(|_| w.status == Stage::Working).and_then(|wish| crate::control::progress(&state, &wish.key)) {
            said["progress"] = how_far;
        }
        said
    });
    Json(answer).into_response()
}

async fn take_back(State(state): State<Shared>, Extension(caller): Extension<Caller>, Path(id): Path<u64>) -> StatusCode {
    let list = state.wants.list();
    let Some(want) = list.iter().find(|w| w.id == id && w.app == caller.id) else { return StatusCode::NO_CONTENT };
    match (want.status, &want.wish) {
        (Stage::Waiting, _) => state.wants.forget(id),
        // Not when another program waits for the same.
        (Stage::Working, Some(wish)) if !list.iter().any(|w| w.id != id && w.what == want.what && w.status == Stage::Working) => crate::control::stop(&state, &wish.key),
        _ => {}
    }
    StatusCode::NO_CONTENT
}

pub fn routes() -> Router<Shared> {
    Router::new().route("/v1/hub", get(hub)).route("/v1/hub/abilities/{id}", put(choose)).route("/v1/hub/tools/{id}", axum::routing::delete(give_back)).route("/v1/hub/open", post(open)).route("/v1/hub/requests", post(ask)).route("/v1/hub/requests/{id}", get(outcome).delete(take_back))
}
