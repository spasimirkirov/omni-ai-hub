//! The local gateway: an OpenAI-compatible HTTP server on 127.0.0.1.
//!
//! Security model:
//! - binds to 127.0.0.1 only;
//! - every request needs a key: in the app one of the user's app keys (only their SHA-256 is in
//!   the setup), under Pal Engine the session token it passed at the start; only /connect, where
//!   a program asks the user for a key, needs none;
//! - any request with an Origin header is refused and no CORS headers are sent, so a web page
//!   open in a browser cannot use the gateway;
//! - a provider's key is added only to requests to that provider, and never over plain http to
//!   another computer unless the user allowed exactly that;
//! - an app gets only the kinds of models, models and monthly spending the user gave it;
//! - Pal Engine's X-Pal-Purpose (what a chat request is for: chat, summary, vision…) goes on only
//!   to the user's own servers (LM Studio, Ollama, custom), never to a cloud account.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, Path, Query, Request, State};
use axum::http::{header, HeaderMap, HeaderValue, Method, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Extension, Json, Router};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use subtle::ConstantTimeEq;

use crate::config::{abilities, ability_named, sha256_hex, AppEntry, Config, Provider, COMPACT, PAL_SERVICES, SERVICES};
use crate::routing::Health;
use crate::store::Store;
use crate::upstream::{provider_models, GivenModel, UpstreamError};
use crate::usage::Usage;
use crate::{connect, media, relay, video, warn};

const MAX_REQUEST_BYTES: usize = 40 * 1024 * 1024; // requests can carry base64 images
/// The upstream model list is asked again after this; ticks, address or key changes reset it at once.
const MODELS_CACHE: Duration = Duration::from_secs(60);
/// What a request from Pal Engine is for. Passed on to the user's own servers only.
pub const PURPOSE_HEADER: &str = "x-pal-purpose";
/// Upstream response headers worth passing on; the rest (cookies, server ids) stay behind.
pub const PASS_HEADERS: [&str; 4] = ["content-type", "cache-control", "x-request-id", "openai-processing-ms"];

/// The X-Pal-Purpose value to pass on to `provider`, or None: never to a cloud account, and only
/// a short lowercase word (letters, digits, _ and -), so nothing else can ride along.
pub fn purpose_for(provider: &Provider, incoming: &HeaderMap) -> Option<HeaderValue> {
    if provider.preset().map(|p| matches!(p.category, "cloud" | "unofficial")).unwrap_or(false) {
        return None;
    }
    let value = incoming.get(PURPOSE_HEADER)?.to_str().ok()?.trim();
    let ok = !value.is_empty()
        && value.len() <= 32
        && value.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-');
    if ok { HeaderValue::from_str(value).ok() } else { None }
}

/// (what the list was asked with, when, the models)
type CachedModels = (String, Instant, Vec<GivenModel>);

#[derive(Debug, Clone, Serialize)]
pub struct Unknown {
    pub model: String,
    pub app: String,
}

pub struct AppState {
    pub store: Arc<Store>,
    /// The one key that is no app's: Pal Engine's session token, or the app's own for its Playground.
    token: String,
    /// Started by Pal Engine: it knows five kinds of models and no names of the user's own.
    pal: bool,
    pub client: reqwest::Client,
    pub download: reqwest::Client,
    pub usage: Option<Arc<Usage>>,
    pub health: Health,
    /// The user's ComfyUI. Not under Pal Engine.
    pub comfy: OnceLock<Arc<crate::comfy::Comfy>>,
    /// The voices of Microsoft Edge. Not under Pal Engine.
    pub edge: OnceLock<crate::edge::Edge>,
    /// Voices and hearing on this computer. Not under Pal Engine.
    pub speech: OnceLock<crate::speech::Speech>,
    pub films: video::Films,
    /// What was made for programs, to go on from.
    pub pictures: crate::improve::Pictures,
    /// Which models the Hub keeps on the graphics card.
    pub room: crate::room::Room,
    /// Entries of the Hub in Ollama with a size of context, made since the start.
    pub sized: tokio::sync::Mutex<std::collections::HashSet<String>>,
    pub doings: crate::doings::Doings,
    /// Which programs are open, and what each has used.
    pub presence: crate::presence::Presence,
    pub window: crate::offering::Window,
    /// Models programs asked for that do not exist here: the window offers to give them a meaning.
    unknown: Mutex<Vec<Unknown>>,
    /// Programs that ask for a key of their own.
    pub requests: connect::Requests,
    /// The shared tools, and the programs that wait for a yes to use one. Not under Pal Engine.
    pub tools: OnceLock<Arc<crate::tools::Tools>>,
    pub wishes: crate::tool_door::Wishes,
    /// What programs asked the Hub to install or turn on.
    pub wants: crate::offering::Wants,
    cache: Mutex<HashMap<String, CachedModels>>,
}

pub type Shared = Arc<AppState>;

impl AppState {
    pub fn new(store: Arc<Store>, usage: Option<Arc<Usage>>, token: String, pal: bool) -> Result<Shared, String> {
        if token.chars().count() < 32 {
            return Err("The session token must be at least 32 characters".into());
        }
        Ok(Arc::new(AppState {
            store,
            token,
            pal,
            client: crate::upstream::api_client(),
            download: crate::upstream::download_client(),
            usage,
            health: Health::default(),
            comfy: OnceLock::new(),
            edge: OnceLock::new(),
            speech: OnceLock::new(),
            films: Default::default(),
            pictures: Default::default(),
            room: Default::default(),
            sized: Default::default(),
            doings: Default::default(),
            presence: Default::default(),
            window: Default::default(),
            unknown: Mutex::default(),
            requests: Default::default(),
            tools: OnceLock::new(),
            wishes: Default::default(),
            wants: Default::default(),
            cache: Mutex::default(),
        }))
    }

    pub fn pal(&self) -> bool {
        self.pal
    }

    pub fn token(&self) -> &str {
        &self.token
    }

    pub fn asked_unknown(&self, model: &str, app: &str) {
        let mut unknown = self.unknown.lock().unwrap();
        if !self.pal && !unknown.iter().any(|u| u.model == model) {
            unknown.insert(0, Unknown { model: model.chars().take(200).collect(), app: app.into() });
            unknown.truncate(10);
        }
    }
    pub fn unknown(&self) -> Vec<Unknown> {
        self.unknown.lock().unwrap().clone()
    }
    pub fn forget_unknown(&self, model: &str) {
        self.unknown.lock().unwrap().retain(|u| u.model != model);
    }
}

/// Who asks. `app` is None for Pal Engine and the app's own Playground: they may use everything.
#[derive(Clone)]
pub struct Caller {
    pub id: String,
    pub name: String,
    app: Option<Arc<AppEntry>>,
}

impl Caller {
    pub fn app(&self) -> Option<&AppEntry> {
        self.app.as_deref()
    }
    pub fn allows_service(&self, service: &str) -> bool {
        self.app.as_ref().is_none_or(|a| a.allows_service(service))
    }
    /// The same program with what is saved about it now.
    fn now(&self, config: &Config) -> Caller {
        Caller { app: config.apps.iter().find(|a| a.id == self.id).map(|a| Arc::new(a.clone())), ..self.clone() }
    }
    /// The model this program has for itself; None when everybody's choice answers.
    pub fn own(&self, config: &Config, ability: &str) -> Option<&String> {
        if config.settings.one_choice {
            return None;
        }
        self.app.as_ref()?.uses.as_ref()?.get(ability)?.first()
    }
    /// Set by the program itself: the model in use for every program, or only its own one where each has its own.
    pub fn choose(&self, state: &AppState, ability: &str, model: Option<&str>) -> Result<Caller, UpstreamError> {
        // Behind a key without a program there may be several: one must not choose for the others.
        if !self.app.as_ref().is_some_and(|a| a.program.is_some()) {
            return Err(UpstreamError::new(403, "Only a program that connected by itself can choose here. Choose in Omni AI Hub, Connections.", "not_a_program", "permission_error"));
        }
        if !self.allows_service(ability) || model.is_some_and(|m| !self.allows_model(m)) {
            return Err(UpstreamError::new(403, format!("{} may not use this. Change it in Omni AI Hub, Connections.", self.name), "not_allowed", "permission_error"));
        }
        let config = state.store.config();
        if let Some(model) = model {
            let services = model.split_once('/').and_then(|(p, m)| config.provider(p)?.model_services(m));
            if !services.is_some_and(|s| s.iter().any(|s| s == ability)) {
                return Err(bad_request(format!("\"{model}\" is not on for this. GET /v1/models lists the models and their services."), "unknown_model"));
            }
        }
        if config.settings.one_choice {
            // null is everybody's choice, and that is what it has.
            if let Some(model) = model {
                let backups = config.uses.get(ability).into_iter().flatten().skip(1).filter(|m| *m != model).cloned();
                let list = std::iter::once(model.to_string()).chain(backups).collect();
                state.store.update(|config| config.use_for(ability, list)).map_err(|why| UpstreamError::new(500, why, "not_saved", "api_error"))?;
            }
            return Ok(self.now(&state.store.config()));
        }
        let saved = state.store.update(|config| {
            let app = config.apps.iter_mut().find(|a| a.id == self.id).ok_or("This program was disconnected")?;
            let uses = app.uses.get_or_insert_default();
            match model {
                Some(model) => drop(uses.insert(ability.into(), vec![model.into()])),
                None => drop(uses.remove(ability)),
            }
            if uses.is_empty() {
                app.uses = None;
            }
            Ok(())
        });
        saved.map_err(|why| UpstreamError::new(500, why, "not_saved", "api_error"))?;
        Ok(self.now(&state.store.config()))
    }
    /// Keeps settings of its own for an ability; None forgets them all.
    pub fn set(&self, state: &AppState, ability: &str, new: Option<&crate::remembered::Settings>) -> Result<Caller, UpstreamError> {
        // The same doors as for a model.
        if !self.app.as_ref().is_some_and(|a| a.program.is_some()) {
            return Err(UpstreamError::new(403, "Only a program that connected by itself can choose here. Choose in Omni AI Hub, Connections.", "not_a_program", "permission_error"));
        }
        if !self.allows_service(ability) {
            return Err(UpstreamError::new(403, format!("{} may not use this. Change it in Omni AI Hub, Connections.", self.name), "not_allowed", "permission_error"));
        }
        let config = state.store.config();
        let provider = self.chosen(&config, ability).first().and_then(|m| m.split_once('/')).map_or("", |(p, _)| p);
        let old = self.app().and_then(|a| a.settings.get(ability));
        let kept = new.map(|new| crate::remembered::change(ability, old, new, provider)).transpose().map_err(|why| bad_request(why, "invalid_setting"))?.unwrap_or_default();
        let saved = state.store.update(|config| {
            let app = config.apps.iter_mut().find(|a| a.id == self.id).ok_or("This program was disconnected")?;
            if kept.is_empty() {
                app.settings.remove(ability);
            } else {
                app.settings.insert(ability.into(), kept);
            }
            Ok(())
        });
        saved.map_err(|why| UpstreamError::new(500, why, "not_saved", "api_error"))?;
        Ok(self.now(&state.store.config()))
    }
    /// The models that answer this program for an ability: its own choice, or everybody's.
    pub fn chosen<'a>(&'a self, config: &'a Config, ability: &str) -> &'a [String] {
        let own = |ability: &str| self.app.as_ref().filter(|_| !config.settings.one_choice).and_then(|a| a.uses.as_ref()?.get(ability)).map(Vec::as_slice).unwrap_or_default();
        let every = |ability: &str| config.uses.get(ability).map(Vec::as_slice).unwrap_or_default();
        let mut lists = vec![own(ability), every(ability)];
        // Seeing, deciding and shortening are left to the chat model when nothing else was chosen.
        if matches!(ability, "vision" | "decision" | COMPACT) {
            lists.extend([own("chat"), every("chat")]);
        }
        lists.into_iter().find(|list| !list.is_empty()).unwrap_or_default()
    }
    pub fn allows_model(&self, model: &str) -> bool {
        self.app.as_ref().is_none_or(|a| a.allows_model(model))
    }
}

pub fn bad_request(message: impl Into<String>, code: &'static str) -> UpstreamError {
    UpstreamError::new(400, message, code, "invalid_request_error")
}

pub fn error_answer(error: &UpstreamError) -> Response {
    let status = StatusCode::from_u16(error.status).unwrap_or(StatusCode::BAD_GATEWAY);
    (status, Json(error.body())).into_response()
}

fn given_key(headers: &HeaderMap) -> &str {
    let text = |name: header::HeaderName| headers.get(name).and_then(|v| v.to_str().ok());
    let bearer = text(header::AUTHORIZATION).and_then(|v| v.strip_prefix("Bearer "));
    bearer.or_else(|| text(header::HeaderName::from_static("x-api-key"))).unwrap_or("").trim()
}

pub fn who(state: &AppState, headers: &HeaderMap) -> Result<Caller, UpstreamError> {
    let key = given_key(headers);
    if bool::from(key.as_bytes().ct_eq(state.token.as_bytes())) {
        let (id, name) = if state.pal { ("pal-engine", "Pal Engine") } else { ("playground", "Playground") };
        return Ok(Caller { id: id.into(), name: name.into(), app: None });
    }
    if state.pal {
        return Err(UpstreamError::new(401, "Missing or wrong session token.", "unauthorized", "authentication_error"));
    }
    let hash = sha256_hex(key);
    let config = state.store.config();
    let Some(app) = config.apps.iter().find(|a| !key.is_empty() && bool::from(a.key_sha256.as_bytes().ct_eq(hash.as_bytes()))) else {
        return Err(UpstreamError::new(
            401,
            "Missing or wrong API key. Copy a key from Omni AI Hub, Connections.",
            "invalid_api_key",
            "authentication_error",
        ));
    };
    if !app.enabled {
        return Err(UpstreamError::new(403, format!("{} is turned off in Omni AI Hub.", app.name), "app_disabled", "permission_error"));
    }
    Ok(Caller { id: app.id.clone(), name: app.name.clone(), app: Some(Arc::new(app.clone())) })
}

/// The monthly limit stops new requests once the known cost has reached it.
fn within_limit(state: &AppState, caller: &Caller) -> Result<(), UpstreamError> {
    let (Some(limit), Some(usage)) = (caller.app.as_ref().and_then(|a| a.monthly_limit), &state.usage) else { return Ok(()) };
    match usage.month_cost_nano(&caller.id) {
        Ok(spent) if spent / 1000 >= limit as i64 => Err(UpstreamError::new(
            402,
            format!("{} has reached its monthly limit of ${:.2} in Omni AI Hub.", caller.name, limit as f64 / 1e6),
            "monthly_limit",
            "billing_error",
        )),
        Ok(_) => Ok(()),
        Err(error) => {
            warn!("The monthly limit could not be checked: {error}");
            Ok(())
        }
    }
}

async fn guard(State(state): State<Shared>, mut request: Request, next: Next) -> Response {
    if request.headers().contains_key(header::ORIGIN) {
        return error_answer(&UpstreamError::new(403, "Browser requests are not allowed.", "origin_forbidden", "permission_error"));
    }
    let path = request.uri().path();
    if !state.pal && (path == "/connect" || path.starts_with("/connect/")) {
        return next.run(request).await;
    }
    let caller = match who(&state, request.headers()) {
        Ok(caller) => caller,
        Err(error) => return error_answer(&error),
    };
    // Tools and questions cost nothing.
    if request.method() == Method::POST && path != "/mcp" && !path.starts_with("/v1/hub") {
        if let Err(error) = within_limit(&state, &caller) {
            return error_answer(&error);
        }
    }
    request.extensions_mut().insert(caller);
    next.run(request).await
}

pub fn parse_object(raw: &[u8]) -> Result<Map<String, Value>, UpstreamError> {
    match serde_json::from_slice::<Value>(raw) {
        Ok(Value::Object(map)) => Ok(map),
        Ok(_) => Err(bad_request("The request body must be a JSON object.", "invalid_json")),
        Err(_) => Err(bad_request("The request body is not valid JSON.", "invalid_json")),
    }
}

async fn health(State(state): State<Shared>) -> Response {
    Json(json!({"status": "ok", "version": env!("CARGO_PKG_VERSION"), "providers": state.store.config().providers.len()})).into_response()
}

/// The models of one provider that are on. Only Pal Engine waits for the provider here (it shows
/// which models are free, and which provider does not answer).
async fn given_models(state: &Shared, provider: &Provider) -> Result<Vec<GivenModel>, UpstreamError> {
    if !state.pal && !provider.legacy_all_chat {
        let given = |m: &crate::config::ModelEntry| GivenModel { id: m.id.clone(), free: m.id.ends_with(":free"), services: m.services.clone() };
        return Ok(provider.models.iter().filter(|m| !m.services.is_empty()).map(given).collect());
    }
    let key = state.store.key(&provider.id);
    let signature = format!("{}|{}|{}", provider.base_url, serde_json::to_string(&provider.models).unwrap_or_default(), !key.is_empty());
    if let Some((saved, at, entries)) = state.cache.lock().unwrap().get(&provider.id) {
        if saved == &signature && at.elapsed() < MODELS_CACHE {
            return Ok(entries.clone());
        }
    }
    let entries = provider_models(&state.client, provider, &key).await?;
    if provider.legacy_all_chat && !entries.is_empty() {
        let ids: Vec<String> = entries.iter().map(|e| e.id.clone()).collect();
        if !state.store.migrate_legacy_ticks(&provider.id, &ids) {
            warn!("Could not save the migrated models of {}", provider.id);
        }
    }
    state.cache.lock().unwrap().insert(provider.id.clone(), (signature, Instant::now(), entries.clone()));
    Ok(entries)
}

async fn list(state: &Shared, caller: &Caller) -> (Vec<Value>, Vec<Value>) {
    let config = state.store.config();
    let jobs = config.providers.iter().map(|p| async move { (p, given_models(state, p).await) });
    let (mut data, mut errors) = (Vec::new(), Vec::new());
    let allowed = |services: &[String]| -> Vec<String> {
        services.iter().filter(|s| caller.allows_service(s) && (!state.pal || PAL_SERVICES.contains(&s.as_str()))).cloned().collect()
    };
    if !state.pal {
        for alias in config.aliases.iter().filter(|a| caller.allows_model(&a.name)) {
            let mut services: Vec<String> = Vec::new();
            for target in &alias.targets {
                let found = target.model.split_once('/').and_then(|(p, m)| config.provider(p)?.model_services(m));
                for service in found.unwrap_or(&[]) {
                    if !services.contains(service) {
                        services.push(service.clone());
                    }
                }
            }
            let services = allowed(&services);
            if !services.is_empty() {
                data.push(json!({"id": alias.name, "name": alias.name, "object": "model", "created": 0, "owned_by": "Omni AI Hub", "services": services}));
            }
        }
        // "chat" and the like: whatever is in use for it.
        for (ability, name) in abilities().filter(|(ability, name)| *ability != COMPACT && config.alias(name).is_none()) {
            if caller.allows_service(ability) && caller.chosen(&config, ability).iter().any(|m| caller.allows_model(m)) {
                let title = if ability == "chat" { "Omni AI Hub Default".into() } else { format!("Omni AI Hub Default ({name})") };
                data.push(json!({"id": name, "name": title, "object": "model", "created": 0, "owned_by": "Omni AI Hub", "services": [ability]}));
            }
        }
    }
    let in_use = |id: &str| -> Vec<&str> {
        abilities().filter(|(ability, _)| *ability != COMPACT && caller.chosen(&config, ability).first().is_some_and(|m| m == id)).map(|(_, name)| name).collect()
    };
    for (provider, result) in futures_util::future::join_all(jobs).await {
        match result {
            Ok(entries) => {
                for entry in entries {
                    let id = format!("{}/{}", provider.id, entry.id);
                    let services = allowed(&entry.services);
                    if !services.is_empty() && caller.allows_model(&id) {
                        let mut model = json!({"id": id, "object": "model", "created": 0, "owned_by": provider.name,
                            "provider_id": provider.id, "provider_name": provider.name, "free": entry.free, "services": services});
                        if !state.pal {
                            model["name"] = json!(entry.id);
                            model["in_use"] = json!(in_use(&id));
                            // Where what is sent goes: only what is known is said.
                            let private = if provider.is_local() { "local" } else { provider.models.iter().find(|m| m.id == entry.id).map_or("", |m| m.privacy.as_str()) };
                            if !private.is_empty() {
                                model["privacy"] = json!(private);
                            }
                        }
                        data.push(model);
                    }
                }
            }
            Err(error) => {
                warn!("Model list of {} failed: {}", provider.id, error.code);
                errors.push(json!({"provider": provider.id, "message": error.message, "code": error.code}));
            }
        }
    }
    (data, errors)
}

/// "?search=qwen&service=vision": every word in the name of the model or its provider, in any capitals.
#[derive(Deserialize)]
struct Wanted {
    #[serde(default)]
    search: String,
    #[serde(default)]
    service: String,
}

impl Wanted {
    fn has(&self, model: &Value) -> bool {
        let text = format!("{} {}", model["id"].as_str().unwrap_or(""), model["provider_name"].as_str().unwrap_or("")).to_lowercase();
        let service = ability_named(&self.service).unwrap_or(&self.service);
        self.search.to_lowercase().split_whitespace().all(|word| text.contains(word))
            && (service.is_empty() || model["services"].as_array().is_some_and(|s| s.iter().any(|s| s == service)))
    }
}

/// The providers this program can use now: those with a model it may ask for, and with their key.
async fn providers(State(state): State<Shared>, Extension(caller): Extension<Caller>, Query(wanted): Query<Wanted>) -> Response {
    let (models, errors) = list(&state, &caller).await;
    let config = state.store.config();
    let view = |p: &Provider| {
        let mine: Vec<&Value> = models.iter().filter(|m| m["provider_id"] == p.id.as_str() && wanted.has(m)).collect();
        let ready = p.key_optional() || !state.store.key(&p.id).is_empty();
        let does = |s: &&&str| mine.iter().any(|m| m["services"].as_array().is_some_and(|list| list.iter().any(|x| x == **s)));
        let services: Vec<&&str> = SERVICES.iter().filter(does).collect();
        (ready && !mine.is_empty())
            .then(|| json!({"id": p.id, "object": "provider", "name": p.name, "local": p.is_local(), "services": services, "models": mine.len()}))
    };
    let data: Vec<Value> = config.providers.iter().filter_map(view).collect();
    Json(json!({"object": "list", "data": data, "errors": errors})).into_response()
}

async fn provider_list(
    State(state): State<Shared>, Extension(caller): Extension<Caller>, Path(id): Path<String>, Query(wanted): Query<Wanted>,
) -> Response {
    let (mut data, _) = list(&state, &caller).await;
    data.retain(|m| m["provider_id"] == id.as_str());
    // One without a model for this program is not there for it.
    if data.is_empty() {
        return error_answer(&UpstreamError::new(404, format!("There is no provider \"{id}\"."), "provider_not_found", "invalid_request_error"));
    }
    data.retain(|m| wanted.has(m));
    Json(json!({"object": "list", "data": data})).into_response()
}

async fn models(State(state): State<Shared>, Extension(caller): Extension<Caller>, Query(wanted): Query<Wanted>) -> Response {
    let (mut data, errors) = list(&state, &caller).await;
    data.retain(|m| wanted.has(m));
    // "errors" is an extension: Pal Engine shows which provider failed instead of an empty list.
    Json(json!({"object": "list", "data": data, "errors": errors})).into_response()
}

async fn model(State(state): State<Shared>, Extension(caller): Extension<Caller>, Path(id): Path<String>) -> Response {
    match list(&state, &caller).await.0.into_iter().find(|m| m["id"] == id) {
        Some(model) => Json(model).into_response(),
        None => error_answer(&UpstreamError::new(404, format!("There is no model \"{id}\"."), "model_not_found", "invalid_request_error")),
    }
}

async fn nothing_here(_body: Bytes) -> Response {
    error_answer(&UpstreamError::new(404, "There is no such address. The API is under /v1.", "not_found", "invalid_request_error"))
}

pub fn router(state: Shared) -> Router {
    let recordings = DefaultBodyLimit::max(media::MAX_TRANSCRIBE_BYTES + 64 * 1024);
    // Under Pal Engine nobody could answer a request: there is no window.
    let connecting = if state.pal { Router::new() } else { connect::routes().route("/mcp", axum::routing::any(crate::tool_door::door)).merge(crate::offering::routes()).merge(crate::control::routes()).merge(crate::presence::routes()).merge(crate::compact::routes()).merge(crate::improve::routes()) };
    Router::new()
        .merge(connecting)
        .merge(crate::short::routes(recordings))
        .route("/health", get(health))
        .route("/v1/models", get(models))
        .route("/v1/models/{*id}", get(model))
        .route("/v1/providers", get(providers))
        .route("/v1/providers/{id}/models", get(provider_list))
        .route("/v1/chat/completions", post(relay::chat))
        .route("/v1/responses", post(relay::responses))
        .route("/v1/messages", post(relay::messages))
        .route("/v1/messages/count_tokens", post(relay::count_tokens))
        .route("/v1/embeddings", post(relay::embeddings))
        .route("/v1/rerank", post(relay::rerank))
        .route("/v1/decisions", post(relay::decisions))
        .route("/v1/systemone", post(relay::systemone))
        .route("/v1/images/generations", post(media::images))
        .route("/v1/images/edits", post(media::edits))
        .route("/v1/audio/speech", post(media::speech))
        .route("/v1/audio/voices", get(media::voices).post(media::make_voice).layer(axum::extract::DefaultBodyLimit::max(26 * 1024 * 1024)))
        .route("/v1/hub/voices", get(media::all_voices))
        .route("/v1/audio/voices/{id}", axum::routing::delete(media::delete_voice))
        .route("/v1/audio/transcriptions", post(media::transcriptions).layer(recordings))
        .route("/v1/videos", post(video::create))
        .route("/v1/videos/{id}", get(video::status))
        .route("/v1/videos/{id}/content", get(video::content))
        .route("/v1/videos/{id}/cancel", post(video::cancel))
        .fallback(nothing_here)
        .layer(middleware::from_fn_with_state(state.clone(), guard))
        .layer(DefaultBodyLimit::max(MAX_REQUEST_BYTES))
        .with_state(state)
}
