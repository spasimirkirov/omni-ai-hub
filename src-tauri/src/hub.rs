//! The app: its window, its tray icon and the gateway that runs inside it. The commands here are
//! the only way the page reaches the setup. A provider's key goes in, but none ever comes back to
//! the page: only its last four characters.

use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use axum::body::Body;
use axum::http::{header, Method, Request};
use base64::Engine;
use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tauri::ipc::Channel;
use tauri::{AppHandle, Emitter, Manager, State, WindowEvent};
use tauri_plugin_autostart::ManagerExt;
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;
use tokio::sync::oneshot;
use tower::ServiceExt;

use crate::connect::Asking;
use crate::config::{
    key_hint, new_app_key, sha256_hex, unique_id, validate_alias, validate_provider, Alias, AppEntry, ModelEntry, Provider,
    DEFAULT_PORT, MAX_KEY_CHARS, SERVICES,
};
use crate::presets::{preset_for, CUSTOM, PRESETS};
use crate::programs::{ProgramView, Starter};
use crate::catalog;
use crate::routing::{split_model, Trouble};
use crate::server::{router, AppState, Shared, Unknown};
use crate::comfy::{self, Comfy};
use crate::signin::{self, SignIn};
use crate::store::Store;
use crate::tool_specs;
use crate::tools::{self, Tools};
use crate::update::{self, Updates};
use crate::upstream::{check_key, list_models, OfferedModel};
use crate::usage::{Filter, Report, Row, Usage};
use crate::{info, warn};

#[derive(Default)]
struct Gateway {
    port: u16,
    stop: Option<oneshot::Sender<()>>,
    problem: Option<String>,
}

pub struct Hub {
    /// Where pictures and videos are kept (made.rs).
    made: std::path::PathBuf,
    store: Arc<Store>,
    usage: Arc<Usage>,
    state: Shared,
    gateway: Mutex<Gateway>,
    /// Closing the window leaves the app in the tray. Not when Pal Engine opened it: it must be
    /// able to replace the program.
    stays: AtomicBool,
    playing: Mutex<HashMap<u32, oneshot::Sender<()>>>,
    /// Tell other programs where to find this one (hub.json). Not when it is Pal Engine's own copy.
    announces: bool,
    pub updates: Updates,
    /// Ends the sign-in that waits for the browser.
    signing: Mutex<Option<oneshot::Sender<()>>>,
    tools: Arc<Tools>,
    /// Where a program wants the window to go. It is kept, because the window may not listen yet.
    going: Mutex<Option<String>>,
    /// The window was shown once: from then on its size is the user's.
    shown: AtomicBool,
}

type Answer<T> = Result<T, String>;

#[derive(Serialize)]
struct ProviderView {
    #[serde(flatten)]
    provider: Provider,
    local: bool,
    /// A ComfyUI the Hub starts and whose folders it knows.
    managed: bool,
    has_key: bool,
    key_hint: String,
    /// Its key is still waiting to be copied from the older version.
    key_missing: bool,
}

#[derive(Deserialize)]
pub struct ProviderDraft {
    id: Option<String>,
    name: String,
    preset: String,
    base_url: String,
    #[serde(default)]
    models: Vec<ModelEntry>,
    #[serde(default)]
    allow_key_over_http: bool,
}

/// What happens to the key: kept as saved, replaced by a new one, or removed.
#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum KeyChange {
    Keep,
    Replace { key: String },
    Remove,
}

#[derive(Serialize)]
struct Everything {
    version: String,
    services: &'static [&'static str],
    providers: Vec<ProviderView>,
    aliases: Vec<Alias>,
    /// For each ability the model in use, then its backups.
    uses: std::collections::BTreeMap<String, Vec<String>>,
    voices: std::collections::BTreeMap<String, std::collections::BTreeMap<String, String>>,
    apps: Vec<AppEntry>,
    port: u16,
    welcomed: bool,
    running: bool,
    gateway_problem: Option<String>,
    /// The setup file could not be read, or keys cannot be saved here.
    problems: Vec<String>,
    config_path: String,
    unknown: Vec<Unknown>,
    /// Programs that wait for an answer.
    asking: Vec<Asking>,
    /// Programs that want to use a tool.
    wishes: Vec<crate::tool_door::Wish>,
    /// What programs asked the Hub to install or turn on.
    wants: Vec<crate::offering::Want>,
    troubles: Vec<Trouble>,
    autostart: bool,
    stays: bool,
    update_prices: bool,
    look_for_updates: bool,
    make_room: bool,
    one_choice: bool,
    rest_minutes: u64,
    speech_threads: u64,
    /// A newer version of the app, when there is one.
    update: Option<update::View>,
    /// When the prices were last checked; none while the built-in ones are used.
    prices_checked: Option<i64>,
}

fn clean_key(raw: &str) -> Answer<String> {
    let key = raw.trim();
    if key.is_empty() {
        return Err("The key is empty".into());
    }
    if key.chars().count() > MAX_KEY_CHARS {
        return Err("The key is too long".into());
    }
    if key.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return Err("The key contains spaces or line breaks: paste only the key".into());
    }
    Ok(key.to_string())
}

fn app_vault_id(id: &str) -> String {
    format!("app:{id}")
}

impl Hub {
    fn view(&self, provider: &Provider, pending: &[String]) -> ProviderView {
        let key = self.store.key(&provider.id);
        ProviderView {
            local: provider.is_local(),
            managed: provider.preset == comfy::PRESET && comfy::is_mine(&self.store.config(), provider),
            has_key: !key.is_empty(),
            key_hint: key_hint(&key),
            key_missing: key.is_empty() && pending.contains(&provider.id),
            provider: provider.clone(),
        }
    }

    fn provider_from(&self, draft: &ProviderDraft) -> Answer<Provider> {
        let config = self.store.config();
        let id = match draft.id.as_deref().filter(|id| config.provider(id).is_some()) {
            Some(id) => id.to_string(),
            None => {
                // Not the first part of a name of the user's own either ("openai/gpt-4o"): the name would stop working.
                let names = config.aliases.iter().filter_map(|a| a.name.split_once('/')).map(|(first, _)| first.to_string());
                unique_id(&draft.name, &config.providers.iter().map(|p| p.id.clone()).chain(names).collect::<Vec<_>>())
            }
        };
        validate_provider(Provider {
            legacy_all_chat: draft.models.is_empty() && config.provider(&id).is_some_and(|p| p.legacy_all_chat),
            id,
            name: draft.name.clone(),
            base_url: draft.base_url.clone(),
            kind: "llm".into(),
            preset: draft.preset.clone(),
            models: draft.models.clone(),
            allow_key_over_http: draft.allow_key_over_http,
        })
    }

    /// The key a draft would use: the new one, the saved one, or none.
    fn draft_key(&self, provider: &Provider, change: &KeyChange) -> Answer<String> {
        let key = match change {
            KeyChange::Replace { key } => clean_key(key)?,
            KeyChange::Keep => self.store.key(&provider.id),
            KeyChange::Remove => String::new(),
        };
        if !key.is_empty() && provider.is_http_remote() && !provider.allow_key_over_http {
            return Err("This address uses plain http to another computer. Tick \"Send the key over my home network\", use https, or remove the key.".into());
        }
        if key.is_empty() && !provider.key_optional() {
            return Err(format!("{} needs an API key.", provider.name));
        }
        Ok(key)
    }

    fn save_provider(&self, provider: Provider, key: &KeyChange, new_key: &str) -> Answer<ProviderView> {
        // The key first: saving reads the keys again. When the setup is not saved, the old key comes back.
        let before = self.store.vault().get(&provider.id);
        match key {
            KeyChange::Replace { .. } => self.store.vault().set(&provider.id, new_key)?,
            KeyChange::Remove => self.store.vault().delete(&provider.id),
            KeyChange::Keep => {}
        }
        self.store.update(|config| {
            if let Some(there) = config.only_one(&provider.preset).filter(|p| p.id != provider.id && config.provider(&provider.id).is_none()) {
                return Err(format!("{} is added already", there.name));
            }
            if !matches!(key, KeyChange::Keep) {
                config.pending_keys.retain(|id| id != &provider.id);
            }
            match config.providers.iter_mut().find(|p| p.id == provider.id) {
                Some(slot) => *slot = provider.clone(),
                None => config.providers.push(provider.clone()),
            }
            config.prune_uses();
            config.fill_uses(Some(&provider.id));
            Ok(())
        })
        .inspect_err(|_| {
            if !matches!(key, KeyChange::Keep) {
                self.put_back(&provider.id, before);
            }
        })?;
        Ok(self.view(&provider, &[]))
    }

    fn put_back(&self, id: &str, key: Option<String>) {
        match key {
            Some(key) => drop(self.store.vault().set(id, &key)),
            None => self.store.vault().delete(id),
        }
    }

    fn comfy(&self) -> &Arc<Comfy> {
        self.state.comfy.get().expect("it is set before the window opens")
    }

    fn speech(&self) -> Answer<&crate::speech::Speech> {
        self.state.speech.get().ok_or_else(|| "It is not ready yet".into())
    }

    async fn offered(&self, provider: &Provider, key: &str) -> Answer<Vec<OfferedModel>> {
        if provider.preset == comfy::PRESET {
            self.comfy().ready(provider).await.map_err(|e| e.message)?;
            let models = list_models(&self.state.client, provider, key).await.map_err(|e| e.message)?;
            return Ok(models.into_iter().chain(self.comfy().own_models_for(provider)).collect());
        }
        if provider.adapter() == "speech" {
            self.speech()?.check(&provider.preset).await.map_err(|e| e.message)?;
        }
        // Downloads what it needs the first time; adding it means that it speaks.
        if provider.preset == crate::edge::PRESET {
            let edge = self.state.edge.get().ok_or("The Edge voices are not ready yet")?;
            edge.speech("Hello", "", None).await.map_err(|e| e.message)?.all().await?;
        }
        check_key(&self.state.client, provider, key).await.map_err(|e| e.message)?;
        list_models(&self.state.client, provider, key).await.map_err(|e| e.message)
    }

    /// A new app with its own key. The key is kept in the system's key store, so it can be copied later.
    fn add_app(&self, mut app: AppEntry) -> Answer<AppEntry> {
        let key = new_app_key();
        self.store.update(|config| {
            let mut taken: Vec<String> = config.apps.iter().map(|a| a.id.clone()).collect();
            taken.push("playground".into());
            // The statistics of the integration in Pal Engine have this name: only Pal Engine goes on with it.
            if app.program.as_deref() != Some("pal-engine") {
                taken.push("pal-engine".into());
            }
            app.id = unique_id(&app.name, &taken);
            app.key_sha256 = sha256_hex(&key);
            self.store.vault().set(&app_vault_id(&app.id), &key)?;
            config.apps.push(app.clone());
            Ok(app)
        })
    }

    /// A new key for an app; the old one stops working.
    fn renew_key(&self, id: &str) -> Answer<String> {
        let key = new_app_key();
        let before = self.store.vault().get(&app_vault_id(id));
        self.store.update(|config| {
            let app = config.apps.iter_mut().find(|a| a.id == id).ok_or("This app was deleted")?;
            self.store.vault().set(&app_vault_id(id), &key)?;
            app.key_sha256 = sha256_hex(&key);
            Ok(())
        })
        .inspect_err(|_| self.put_back(&app_vault_id(id), before))?;
        Ok(key)
    }

    /// The app of a program the user said yes to, and its key. One that was connected before keeps
    /// what it may use.
    fn connect(&self, asking: &Asking) -> Answer<(String, String)> {
        let known = self.store.config().apps.iter().find(|a| a.program.as_ref() == Some(&asking.program)).map(|a| a.id.clone());
        let Some(id) = known else {
            let app = AppEntry { name: asking.name.clone(), enabled: true, program: Some(asking.program.clone()), ..Default::default() };
            let id = self.add_app(app)?.id;
            let key = self.store.vault().get(&app_vault_id(&id)).ok_or("The key could not be saved")?;
            return Ok((id, key));
        };
        let key = self.renew_key(&id)?;
        self.store.update(|config| {
            config.apps.iter_mut().filter(|a| a.id == id).for_each(|a| a.enabled = true);
            Ok(())
        })?;
        Ok((id, key))
    }

    /// Where other programs find this one and its port, also while it is closed (docs/connect.md).
    fn announce(&self, port: u16) {
        // An AppImage runs from a folder that is gone once it ends.
        let file = std::env::var_os("APPIMAGE").map(std::path::PathBuf::from).or_else(|| std::env::current_exe().ok());
        let (true, Some(file)) = (self.announces, file) else { return };
        let about = json!({"app": "Omni AI Hub", "version": env!("CARGO_PKG_VERSION"), "connect": crate::connect::PROTOCOL, "port": port, "exe": file});
        if let Err(error) = std::fs::write(self.store.path().with_file_name("hub.json"), format!("{about:#}")) {
            warn!("Other programs will not find this one: {}", error.kind());
        }
    }

    async fn listen(&self, port: u16) -> Answer<()> {
        let bound = tokio::net::TcpListener::bind(("127.0.0.1", port)).await.map_err(|e| {
            if e.kind() == std::io::ErrorKind::AddrInUse {
                format!("Port {port} is used by another program. Close it, or choose another port.")
            } else {
                format!("Port {port} cannot be used: {e}")
            }
        });
        let mut gateway = self.gateway.lock().unwrap();
        let listener = match bound {
            Ok(listener) => listener,
            Err(problem) => {
                if gateway.stop.is_none() {
                    gateway.problem = Some(problem.clone());
                }
                return Err(problem);
            }
        };
        let (stop, stopped) = oneshot::channel::<()>();
        let app = router(self.state.clone());
        tauri::async_runtime::spawn(async move {
            let stopped = async { drop(stopped.await) };
            if let Err(error) = axum::serve(listener, app).with_graceful_shutdown(stopped).await {
                warn!("Server stopped: {}", error.kind());
            }
        });
        info!("Listening on 127.0.0.1:{port}");
        // The old one, if any, ends once its requests are done.
        *gateway = Gateway { port, stop: Some(stop), problem: None };
        self.announce(port);
        Ok(())
    }
}

#[tauri::command]
fn catalog() -> Value {
    json!({ "presets": PRESETS.iter().chain(std::iter::once(&CUSTOM)).collect::<Vec<_>>(), "default_port": DEFAULT_PORT })
}

#[tauri::command(async)]
fn load(app: AppHandle, hub: State<'_, Hub>) -> Everything {
    let config = hub.store.config();
    let gateway = hub.gateway.lock().unwrap();
    Everything {
        version: app.package_info().version.to_string(),
        services: &SERVICES,
        providers: config.providers.iter().map(|p| hub.view(p, &config.pending_keys)).collect(),
        aliases: config.aliases.clone(),
        uses: config.uses.clone(),
        voices: config.voices.clone(),
        apps: config.apps.clone(),
        port: if gateway.stop.is_some() { gateway.port } else { config.settings.port },
        welcomed: config.settings.welcomed,
        running: gateway.stop.is_some(),
        gateway_problem: gateway.problem.clone(),
        problems: hub.store.problem().into_iter().chain(hub.store.vault().problem()).collect(),
        config_path: hub.store.path().display().to_string(),
        unknown: hub.state.unknown(),
        asking: hub.state.requests.waiting(),
        wishes: hub.state.wishes.waiting(),
        wants: {
            crate::offering::refresh(&hub.state);
            hub.state.wants.list()
        },
        troubles: hub.state.health.list(),
        autostart: app.autolaunch().is_enabled().unwrap_or(false),
        stays: hub.stays.load(Ordering::Relaxed),
        update_prices: config.settings.update_prices,
        look_for_updates: config.settings.look_for_updates,
        make_room: config.settings.make_room,
        one_choice: config.settings.one_choice,
        rest_minutes: config.settings.rest_minutes,
        speech_threads: config.settings.speech_threads,
        update: hub.updates.view(),
        prices_checked: crate::catalog::checked(),
    }
}

#[tauri::command(async)]
fn save_provider(hub: State<'_, Hub>, draft: ProviderDraft, key: KeyChange) -> Answer<ProviderView> {
    let provider = hub.provider_from(&draft)?;
    let new_key = hub.draft_key(&provider, &key)?;
    hub.save_provider(provider, &key, &new_key)
}

#[tauri::command(async)]
fn delete_provider(hub: State<'_, Hub>, id: String) -> Answer<()> {
    hub.store.update(|config| {
        config.providers.retain(|p| p.id != id);
        config.voices.remove(&id);
        config.pending_keys.retain(|p| p != &id);
        config.prune_uses();
        Ok(())
    })?;
    hub.store.vault().delete(&id);
    Ok(())
}

/// What the provider offers, for the model table (also the connection test).
#[tauri::command]
async fn fetch_models(hub: State<'_, Hub>, draft: ProviderDraft, key: KeyChange) -> Answer<Vec<OfferedModel>> {
    let provider = hub.provider_from(&draft)?;
    let key = hub.draft_key(&provider, &key)?;
    hub.offered(&provider, &key).await
}

/// Adds a known provider in one step: checks the key, turns on a few good models, saves.
#[tauri::command]
async fn quick_add(hub: State<'_, Hub>, preset: String, key: String) -> Answer<ProviderView> {
    add_known(&hub, &preset, key).await
}

/// Everybody's voice for a language; "" lets the Hub choose.
#[tauri::command(async)]
fn set_voice(hub: State<'_, Hub>, provider: String, language: String, voice: String) -> Answer<()> {
    if !crate::language::is_code(&language) || voice.len() > 120 {
        return Err("This is not the code of a language".into());
    }
    hub.store.update(|config| {
        if config.provider(&provider).is_none() {
            return Err("This provider was deleted".into());
        }
        let voices = config.voices.entry(provider.clone()).or_default();
        if voice.is_empty() { voices.remove(&language) } else { voices.insert(language.clone(), voice.clone()) };
        config.voices.retain(|_, v| !v.is_empty());
        Ok(())
    })
}

#[tauri::command(async)]
fn forget_settings(hub: State<'_, Hub>, id: String, ability: String) -> Answer<()> {
    hub.store.update(|config| {
        config.apps.iter_mut().find(|a| a.id == id).ok_or("This app was deleted")?.settings.remove(&ability);
        Ok(())
    })
}

async fn add_known(hub: &Hub, preset: &str, key: String) -> Answer<ProviderView> {
    add_with(hub, preset, if key.trim().is_empty() { KeyChange::Keep } else { KeyChange::Replace { key } }).await
}

async fn add_with(hub: &Hub, preset: &str, change: KeyChange) -> Answer<ProviderView> {
    let preset = preset_for(preset).filter(|p| !p.base_url.is_empty()).ok_or("Unknown provider")?;
    let mut draft = ProviderDraft {
        id: None,
        name: preset.name.into(),
        preset: preset.id.into(),
        base_url: preset.base_url.into(),
        models: vec![],
        allow_key_over_http: false,
    };
    // A second press waits for the first one, and gets what it has added.
    static ADDING: Mutex<BTreeMap<&str, Arc<tokio::sync::Mutex<()>>>> = Mutex::new(BTreeMap::new());
    let adding = ADDING.lock().unwrap().entry(preset.id).or_default().clone();
    let _one_at_a_time = adding.lock().await;
    if let Some(there) = hub.store.config().only_one(preset.id) {
        return Ok(hub.view(there, &[]));
    }
    let provider = hub.provider_from(&draft)?;
    let key = hub.draft_key(&provider, &change)?;
    let offered = hub.offered(&provider, &key).await?;
    if offered.is_empty() {
        return Err(format!("{} has no models yet. Add one there first.", preset.name));
    }
    let on = offered.into_iter().filter(|m| m.recommended);
    draft.models = on.map(|m| ModelEntry { id: m.id, services: m.services, privacy: m.privacy, ..Default::default() }).collect();
    hub.save_provider(hub.provider_from(&draft)?, &change, &key)
}

/// The voice that comes with the Hub: got once, in the background. Without internet it is tried at the next start.
async fn own_voice(hub: &Hub) {
    if hub.store.config().settings.own_voice {
        return;
    }
    match add_known(hub, crate::speech::POCKET, String::new()).await {
        Ok(_) => {
            let _ = hub.store.update(|config| {
                config.settings.own_voice = true;
                Ok(())
            });
            if let Ok(speech) = hub.speech() {
                speech.leave(crate::speech::POCKET);
            }
        }
        Err(problem) => warn!("Pocket TTS is not here yet: {problem}"),
    }
}

/// The user signs in in the browser and the key comes by itself: nothing to copy.
#[tauri::command]
async fn openrouter_sign_in(app: AppHandle, hub: State<'_, Hub>) -> Answer<ProviderView> {
    let signin = SignIn::begin().await?;
    let (stop, stopped) = oneshot::channel();
    // One at a time: an earlier one ends here.
    *hub.signing.lock().unwrap() = Some(stop);
    app.opener().open_url(signin.url.as_str(), None::<&str>).map_err(|e| format!("Your browser could not be opened: {e}"))?;
    let key = tokio::select! {
        key = signin.key(&hub.state.client, signin::KEYS_URL, signin::WAIT) => key,
        _ = stopped => return Err("The sign-in was cancelled.".into()),
    };
    show(&app);
    add_known(&hub, "openrouter", key?).await
}

#[tauri::command]
fn cancel_sign_in(hub: State<'_, Hub>) {
    hub.signing.lock().unwrap().take();
}

#[derive(Serialize)]
struct Found {
    preset: &'static str,
    name: &'static str,
    models: usize,
}

/// Ollama and LM Studio running on this computer.
#[tauri::command]
async fn detect_local(hub: State<'_, Hub>) -> Answer<Vec<Found>> {
    let config = hub.store.config();
    let looking = PRESETS.iter().filter(|p| p.category == "local" && !config.providers.iter().any(|c| c.preset == p.id && c.is_here())).map(|preset| {
        let client = hub.state.client.clone();
        async move {
            let provider = Provider { name: preset.name.into(), base_url: preset.base_url.into(), preset: preset.id.into(), ..Default::default() };
            let look = async {
                list_models(&client, &provider, "").await.ok().map(|list| list.len())
            };
            let models = tokio::time::timeout(Duration::from_millis(2500), look).await.ok()??;
            Some(Found { preset: preset.id, name: preset.name, models })
        }
    });
    Ok(futures_util::future::join_all(looking).await.into_iter().flatten().collect())
}

#[tauri::command(async)]
fn save_alias(hub: State<'_, Hub>, old_name: Option<String>, alias: Alias) -> Answer<()> {
    let name = hub.store.update(|config| {
        let alias = validate_alias(alias, &config.providers)?;
        if old_name.as_deref() != Some(&alias.name) && config.alias(&alias.name).is_some() {
            return Err(format!("There is already a name \"{}\"", alias.name));
        }
        let name = alias.name.clone();
        match config.aliases.iter_mut().find(|a| Some(&a.name) == old_name.as_ref()) {
            Some(slot) => *slot = alias,
            None => config.aliases.push(alias),
        }
        Ok(name)
    })?;
    hub.state.forget_unknown(&name);
    Ok(())
}

#[tauri::command(async)]
fn delete_alias(hub: State<'_, Hub>, name: String) -> Answer<()> {
    hub.store.update(|config| {
        config.aliases.retain(|a| a.name != name);
        Ok(())
    })
}

/// Chooses who answers for an ability: the model in use, then its backups. None: nobody.
#[tauri::command(async)]
fn use_model(hub: State<'_, Hub>, ability: String, models: Vec<String>) -> Answer<()> {
    let before = hub.store.config().uses.get(&ability).and_then(|list| list.first().cloned());
    let first = models.first().cloned();
    hub.store.update(|config| config.use_for(&ability, models))?;
    if let Some(first) = first.filter(|f| before.as_ref() != Some(f)) {
        tauri::async_runtime::spawn(crate::room::choose(hub.state.clone(), ability, first));
    }
    Ok(())
}

/// A model was chosen only for one chat: it is loaded now.
#[tauri::command(async)]
fn load_model(hub: State<'_, Hub>, ability: String, model: String) {
    tauri::async_runtime::spawn(crate::room::choose(hub.state.clone(), ability, model));
}

/// The steps the Hub takes, for the window.
#[tauri::command]
fn downloads(hub: State<'_, Hub>) -> Vec<crate::downloads::Entry> {
    hub.tools.history.list()
}

#[tauri::command]
fn download_stop(hub: State<'_, Hub>, id: u64) {
    hub.tools.history.stop(id);
}

/// The files stay.
#[tauri::command(async)]
fn downloads_clear(hub: State<'_, Hub>) {
    hub.tools.history.clear();
}

#[tauri::command(async)]
fn download_folder(app: AppHandle, hub: State<'_, Hub>, id: u64) -> Answer<()> {
    let folder = hub.tools.history.list().into_iter().find(|e| e.id == id).map(|e| e.folder).filter(|f| std::path::Path::new(f).is_dir());
    app.opener().open_path(folder.ok_or("Its folder is not there any more.")?, None::<&str>).map_err(|e| e.to_string())
}

#[tauri::command]
fn doings(hub: State<'_, Hub>) -> Vec<crate::doings::Doing> {
    hub.state.doings.list()
}

#[tauri::command]
fn doing_stop(hub: State<'_, Hub>, id: u64) {
    hub.state.doings.stop(id, None);
}

#[tauri::command(async)]
fn switch_model(hub: State<'_, Hub>, ability: String, model: String, on: bool, offers: Vec<String>) -> Answer<()> {
    hub.store.update(|config| config.switch_model(&ability, &model, on, &offers))
}

/// All of a list at once.
#[tauri::command(async)]
fn switch_models(hub: State<'_, Hub>, ability: String, models: Vec<String>, on: bool) -> Answer<()> {
    hub.store.update(|config| models.iter().try_for_each(|m| config.switch_model(&ability, m, on, &[])))
}

/// How many tokens a model, or the smallest one behind a name, can read. None when nobody says.
#[tauri::command]
async fn context_size(hub: State<'_, Hub>, model: String) -> Answer<Option<u64>> {
    let config = hub.state.store.config();
    let ids: Vec<String> = config.alias(&model).map_or_else(|| vec![model.clone()], |a| a.targets.iter().map(|t| t.model.clone()).collect());
    let mut sizes = vec![];
    for id in &ids {
        let Some((provider, name)) = split_model(id).and_then(|(p, name)| Some((config.provider(p)?, name))) else { continue };
        sizes.extend(match catalog::context(provider, name) {
            Some(size) => Some(size),
            None => crate::upstream::context(&hub.state.client, provider, &hub.store.key(&provider.id), name).await,
        });
    }
    Ok(sizes.into_iter().min())
}

impl Hub {
    /// Another connection may have this name already.
    fn free_id(&self, id: &str) -> String {
        unique_id(id, &self.store.config().providers.iter().map(|p| p.id.clone()).collect::<Vec<_>>())
    }

    /// The connection to ComfyUI, or what it would be.
    fn comfy_provider(&self) -> Provider {
        let preset = preset_for(comfy::PRESET).expect("it is in the list");
        let found = comfy::mine(&self.store.config()).cloned();
        found.unwrap_or_else(|| Provider { id: self.free_id(preset.id), name: preset.name.into(), base_url: preset.base_url.into(), kind: "llm".into(), preset: preset.id.into(), ..Default::default() })
    }
}

/// Where a voice or hearing engine of this computer runs, and how far its download is.
#[tauri::command]
async fn speech_view(hub: State<'_, Hub>, engine: String) -> Answer<crate::speech::View> {
    if !crate::speech::ENGINES.contains(&engine.as_str()) {
        return Err("There is no such engine".into());
    }
    Ok(hub.speech()?.view(&engine).await)
}

/// The voices of an engine of this computer, with their sizes, licences and what is downloaded.
#[tauri::command]
fn speech_shelf(hub: State<'_, Hub>, engine: String, language: String) -> Answer<crate::speech::Shelf> {
    if !crate::speech::ENGINES.contains(&engine.as_str()) {
        return Err("There is no such engine".into());
    }
    Ok(hub.speech()?.shelf(&engine, &language))
}

/// No voices named = the best one for the language.
#[tauri::command]
async fn speech_get_voices(hub: State<'_, Hub>, engine: String, language: String, voices: Vec<String>) -> Answer<()> {
    hub.speech()?.get_voices(&engine, &language, &voices).await
}

/// "" = the whole language.
#[tauri::command]
async fn speech_drop_voice(hub: State<'_, Hub>, engine: String, language: String, voice: String) -> Answer<()> {
    hub.speech()?.drop_voice(&engine, &language, &voice).await
}

/// Ends when it has spoken or heard there.
#[tauri::command]
async fn speech_run_on(hub: State<'_, Hub>, engine: String, device: String) -> Answer<()> {
    hub.speech()?.run_on(&engine, &device).await
}

#[derive(Serialize)]
struct OwnVoice {
    id: String,
    name: String,
    /// The program that made it.
    by: String,
}

/// Every voice made from a recording.
#[tauri::command]
fn own_voices(hub: State<'_, Hub>) -> Answer<Vec<OwnVoice>> {
    let config = hub.store.config();
    let by = |app: &str| config.apps.iter().find(|a| a.id == app).map_or(app.to_string(), |a| a.name.clone());
    Ok(hub.speech()?.own(None).into_iter().map(|o| OwnVoice { by: by(&o.app), id: o.id, name: o.name }).collect())
}

/// `recording`: base64. The page has asked whether the user may use this voice.
#[tauri::command]
async fn learn_voice(hub: State<'_, Hub>, name: String, recording: String) -> Answer<String> {
    let raw = base64::engine::general_purpose::STANDARD.decode(recording).map_err(|_| "The recording could not be read")?;
    if raw.len() > 25 * 1024 * 1024 {
        return Err("The recording is too long (25 MB at most)".into());
    }
    hub.speech()?.learn(&name, "", &raw).await.map(|o| o.id).map_err(|e| e.message)
}

#[tauri::command]
fn forget_voice(hub: State<'_, Hub>, id: String) -> Answer<()> {
    if hub.speech()?.forget(&id, None) { Ok(()) } else { Err("This voice is gone already".into()) }
}

#[tauri::command]
fn speech_language(hub: State<'_, Hub>, language: String) -> Answer<()> {
    hub.speech()?.set_language(&language)
}

#[tauri::command]
async fn comfy_view(app: AppHandle, hub: State<'_, Hub>) -> Answer<comfy::View> {
    let view = hub.comfy().view(&hub.comfy_provider(), |step, found| drop(app.emit("looking", (step, found)))).await;
    if view.running {
        hub.comfy().notice_new().await;
    }
    Ok(view)
}

/// Uses the ComfyUI in this folder ("" = only one that runs already): starts it, and turns on what it can make.
#[tauri::command]
async fn comfy_use(hub: State<'_, Hub>, folder: String) -> Answer<ProviderView> {
    use_comfy(&hub, &folder).await
}

async fn use_comfy(hub: &Hub, folder: &str) -> Answer<ProviderView> {
    let folder = match folder.trim().trim_matches('"') {
        "" => String::new(),
        named => comfy::recognise(std::path::Path::new(named)).ok_or("There is no ComfyUI in this folder. Choose the one that holds python_embeded, or main.py with its venv.")?.folder.display().to_string(),
    };
    let mut provider = hub.comfy_provider();
    // What another copy of ours has loaded is of no use to this one.
    if hub.store.config().comfy_folder != folder {
        hub.comfy().leave().await;
    }
    hub.store.update(|config| {
        config.use_comfy(&folder);
        Ok(())
    })?;
    // Read from the disk when it rests: it is started when something is asked of it.
    let mut offered = match hub.comfy().models(&provider).await {
        Some(models) => models,
        None => hub.offered(&provider, "").await?,
    };
    // The first one is used for pictures when nothing was chosen.
    offered.sort_by_key(|m| crate::comfy_recipes::rank(&m.id));
    // Only the first time: afterwards the user has said what is on, and only what is new comes on.
    if provider.models.is_empty() {
        provider.models = offered.iter().map(|m| ModelEntry { id: m.id.clone(), services: m.services.clone(), ..Default::default() }).collect();
    }
    let there: Vec<_> = offered.into_iter().map(|m| (m.id, m.services)).collect();
    let saved = hub.save_provider(provider, &KeyChange::Keep, "")?;
    hub.store.update(|config| {
        config.comfy_has(&there);
        Ok(())
    })?;
    Ok(hub.store.provider(&saved.provider.id).map_or(saved, |p| hub.view(&p, &[])))
}

#[tauri::command]
async fn comfy_rest(hub: State<'_, Hub>) -> Answer<()> {
    hub.comfy().rest(Some(&hub.comfy_provider())).await;
    Ok(())
}

/// What is loaded on this computer now, and who fills the graphics card.
#[tauri::command]
async fn status(hub: State<'_, Hub>) -> Answer<crate::graphics::Status> {
    crate::control::status(&hub.state).await
}

/// The programs that are open, and what they need now.
#[tauri::command]
fn programs_open(hub: State<'_, Hub>) -> Vec<crate::presence::Open> {
    hub.state.presence.open()
}

/// The next question to it loads it again.
#[tauri::command]
async fn unload(hub: State<'_, Hub>, engine: String, id: String) -> Answer<()> {
    let client = crate::engine::client();
    let gone = || "It is not among your providers any more.".to_string();
    match engine.as_str() {
        "ollama" => crate::graphics::unload_ollama(&client, &crate::room::address(&hub.state, "ollama").ok_or_else(gone)?.0, &id).await,
        "lmstudio" => {
            let (root, key) = crate::room::address(&hub.state, "lmstudio").ok_or_else(gone)?;
            crate::graphics::unload_lmstudio(&client, &root, &key, &id).await
        }
        "comfyui" if hub.comfy().is_working() => Err("ComfyUI is making a picture or a video now. Unload it when that is ready.".into()),
        "comfyui" => {
            hub.comfy().rest(Some(&hub.comfy_provider())).await;
            Ok(())
        }
        "speech" => {
            hub.speech()?.unload(&id).await;
            Ok(())
        }
        _ => Err("There is no such engine".into()),
    }
}

/// Where a program wants the window to go, once.
#[tauri::command]
fn going(hub: State<'_, Hub>) -> Option<String> {
    hub.going.lock().unwrap().take()
}

#[tauri::command(async)]
fn tools_view(hub: State<'_, Hub>) -> tools::View {
    hub.tools.view()
}

#[derive(Serialize)]
struct Draft {
    name: String,
    runs: String,
    /// Names of the secret values in it.
    secrets: Vec<String>,
}

/// What would be added, to be shown first.
#[tauri::command(async)]
fn tools_read(text: String) -> Answer<Vec<Draft>> {
    Ok(tool_specs::from_text(&text)?.into_iter().map(|(s, _)| Draft { runs: tool_specs::command_line(&s), name: s.name, secrets: s.secrets }).collect())
}

/// Adds what `tools_read` has shown.
#[tauri::command(async)]
fn tools_add(hub: State<'_, Hub>, text: String) -> Answer<Vec<String>> {
    hub.tools.add(tool_specs::from_text(&text)?)
}

#[tauri::command(async)]
fn tools_install(hub: State<'_, Hub>, offer: tool_specs::Offer) -> Answer<String> {
    hub.tools.install(&offer)
}

#[tauri::command]
async fn tools_set_up(hub: State<'_, Hub>, id: String, values: std::collections::BTreeMap<String, String>) -> Answer<()> {
    hub.tools.set_up(&id, &values).await
}

/// The window of the system for choosing a folder. None when it was closed.
#[tauri::command]
async fn pick_folder(app: AppHandle) -> Answer<Option<String>> {
    let (send, chosen) = oneshot::channel();
    app.dialog().file().pick_folder(move |folder| drop(send.send(folder)));
    Ok(chosen.await.ok().flatten().map(|f| f.to_string()))
}

#[tauri::command(async)]
fn tools_bundle(hub: State<'_, Hub>, base64: String) -> Answer<tool_specs::Offer> {
    let bytes = base64::engine::general_purpose::STANDARD.decode(base64).map_err(|_| "The file could not be read")?;
    hub.tools.open_bundle(&bytes)
}

#[tauri::command]
async fn tools_search(hub: State<'_, Hub>, words: String) -> Answer<Vec<tool_specs::Offer>> {
    hub.tools.search(&words).await
}

#[tauri::command]
async fn tools_remove(hub: State<'_, Hub>, id: String) -> Answer<()> {
    hub.tools.remove(&id).await
}

#[tauri::command]
async fn tools_switch(hub: State<'_, Hub>, id: String, on: bool) -> Answer<()> {
    hub.tools.switch(&id, on).await
}

#[tauri::command(async)]
fn tools_auto_start(hub: State<'_, Hub>, id: String, on: bool) -> Answer<()> {
    hub.tools.set_auto_start(&id, on)
}

#[tauri::command(async)]
fn tools_set(hub: State<'_, Hub>, id: String, tool: String, on: bool, allowed: bool) -> Answer<()> {
    hub.tools.set(&id, &tool, on, allowed)
}

/// Ends when it is ready; `tools_view` tells how far it is.
#[tauri::command]
async fn tools_start(hub: State<'_, Hub>, id: String) -> Answer<()> {
    hub.tools.start(&id).await
}

#[tauri::command]
async fn tools_stop(hub: State<'_, Hub>, id: String) -> Answer<()> {
    hub.tools.stop(&id).await;
    Ok(())
}

#[tauri::command]
async fn tools_sign_in(app: AppHandle, hub: State<'_, Hub>, id: String) -> Answer<()> {
    let (stop, stopped) = oneshot::channel();
    *hub.signing.lock().unwrap() = Some(stop);
    let open = |url: &str| app.opener().open_url(url, None::<&str>).map_err(|e| format!("Your browser could not be opened: {e}"));
    tokio::select! {
        done = hub.tools.sign_in(&id, open, signin::WAIT) => done?,
        _ = stopped => return Err("The sign-in was cancelled.".into()),
    }
    show(&app);
    Ok(())
}

#[tauri::command]
async fn tool_call(hub: State<'_, Hub>, call: u32, id: String, tool: String, input: Value, allow: tools::Allow) -> Answer<tools::Said> {
    hub.tools.call(call, &id, &tool, input, allow).await
}

#[tauri::command]
fn tool_call_stop(hub: State<'_, Hub>, call: u32) {
    hub.tools.call_stop(call);
}

/// A workflow of the user becomes a model like the others.
#[tauri::command]
async fn comfy_save_workflow(hub: State<'_, Hub>, name: String, text: String) -> Answer<()> {
    let name = hub.comfy().add_workflow(&hub.comfy_provider(), &name, &text).await?;
    turn_on_workflow(&hub, &name)
}

/// The workflows that come with ComfyUI.
#[tauri::command]
async fn market_view(hub: State<'_, Hub>, refresh: bool) -> Answer<crate::comfy_market::View> {
    Ok(hub.comfy().market_view(refresh, &civitai(&hub).address).await)
}

/// Civitai has thousands: those with these words, beside the ones in the list.
#[tauri::command]
async fn market_find(hub: State<'_, Hub>, words: String) -> Answer<Vec<crate::comfy_market::Shown>> {
    let found = crate::comfy_market::find(&hub.comfy().market(), &civitai(&hub).address, &words).await?;
    Ok(hub.comfy().beside(found).await)
}

/// One of the catalogue is read from its source first.
async fn opened(hub: &Hub, source: crate::comfy_ready::Source) -> Answer<crate::comfy_ready::Source> {
    let crate::comfy_ready::Source::Market { id, inside } = &source else { return Ok(source) };
    let site = if id.starts_with("civitai/") { civitai_signed(hub).await? } else { civitai(hub) };
    let one = crate::comfy_market::open(&hub.comfy().market(), id, inside, &site).await?;
    Ok(crate::comfy_ready::Source::Opened(Box::new(one)))
}

/// What a workflow needs and what is here of it. Nothing is downloaded yet.
#[tauri::command]
async fn workflow_plan(hub: State<'_, Hub>, source: crate::comfy_ready::Source) -> Answer<crate::comfy_ready::Plan> {
    let source = opened(&hub, source).await?;
    hub.comfy().plan(&hub.comfy_provider(), &source, hugging_face_key(&hub).await.as_deref()).await
}

/// Gets what is missing and makes a model of it. Ends when it is ready; gives the full name of the model,
/// or "" when it lies in the window of ComfyUI.
#[tauri::command]
async fn workflow_set_up(hub: State<'_, Hub>, source: crate::comfy_ready::Source) -> Answer<String> {
    let source = opened(&hub, source).await?;
    let model = set_up_workflow(&hub, &source).await?;
    Ok(model.map(|m| format!("{}/{m}", hub.comfy_provider().id)).unwrap_or_default())
}

async fn set_up_workflow(hub: &Hub, source: &crate::comfy_ready::Source) -> Answer<Option<String>> {
    let Some(name) = hub.comfy().set_up(&hub.comfy_provider(), source, hugging_face_key(hub).await.as_deref()).await? else { return Ok(None) };
    turn_on_workflow(hub, &name)?;
    Ok(Some(format!("workflow/{name}")))
}

fn turn_on_workflow(hub: &Hub, name: &str) -> Answer<()> {
    let id = format!("workflow/{name}");
    let services = hub.comfy().own_models().into_iter().find(|m| m.id == id).map_or_else(|| vec!["images".into()], |m| m.services);
    let mut provider = hub.comfy_provider();
    provider.add_model(ModelEntry { id, services, ..Default::default() });
    hub.save_provider(provider, &KeyChange::Keep, "")?;
    Ok(())
}

/// Looks through the disks for copies of ComfyUI, and says how many there are.
#[tauri::command]
async fn comfy_search(hub: State<'_, Hub>) -> Answer<usize> {
    Ok(hub.comfy().search().await.len())
}

/// ComfyUI's own window, in the browser.
#[tauri::command]
async fn comfy_open(app: AppHandle, hub: State<'_, Hub>) -> Answer<()> {
    let address = hub.comfy().open(&hub.comfy_provider()).await.map_err(|e| e.message)?;
    app.opener().open_url(address, None::<&str>).map_err(|e| format!("Your browser could not be opened: {e}"))
}

#[derive(serde::Serialize)]
struct LorasView {
    loras: Vec<crate::comfy_loras::Lora>,
    bases: Vec<(&'static str, &'static str)>,
    folder: String,
    /// The family of each model that is here, and what it is good for.
    models: Vec<(String, &'static str, &'static str)>,
}

#[tauri::command]
async fn loras_view(hub: State<'_, Hub>) -> Answer<LorasView> {
    let provider = hub.comfy_provider();
    let loras = hub.comfy().loras(&provider).await;
    let models = provider.models.iter().filter(|m| !m.id.starts_with("workflow/")).map(|m| (m.id.clone(), crate::comfy_loras::base_of(&m.id), crate::comfy_loras::good_for(&m.id))).collect();
    Ok(LorasView { loras, bases: crate::comfy_loras::BASES.to_vec(), folder: hub.comfy().loras_folder().map(|f| f.display().to_string()).unwrap_or_default(), models })
}

#[tauri::command(async)]
fn lora_set(hub: State<'_, Hub>, id: String, chosen: crate::comfy_loras::Chosen) -> Answer<()> {
    if chosen.base.as_ref().is_some_and(|b| !crate::comfy_loras::BASES.iter().any(|(id, _)| id == b)) {
        return Err("Unknown kind of model".into());
    }
    hub.store.update(|config| {
        let about = chosen.about.clone().or_else(|| config.loras.get(&id)?.about.clone());
        let before = config.loras.get(&id);
        let new_only = before.and_then(|l| l.new_only);
        // Not said: as it was.
        let base = chosen.base.clone().or_else(|| before?.base.clone());
        config.loras.insert(id, crate::comfy_loras::Chosen { base, strength: chosen.strength.clamp(-400, 400), about, new_only, ..chosen });
        Ok(())
    })
}

fn civitai(hub: &Hub) -> crate::comfy_lora_shop::Site {
    let address = hub.store.config().civitai_address.clone();
    crate::comfy_lora_shop::Site { address: if address.is_empty() { crate::comfy_lora_shop::CIVITAI.into() } else { address }, key: hub.store.vault().get(crate::comfy_lora_shop::KEY), signed_in: false }
}

/// With the key of the sign-in. Who is signed in needs no other; when both are there the key is kept for the day the sign-in ends.
async fn civitai_signed(hub: &Hub) -> Answer<crate::comfy_lora_shop::Site> {
    let mut site = civitai(hub);
    match crate::site_login::CIVITAI.token(&crate::engine::client(), hub.store.vault()).await {
        Ok(Some(token)) => (site.key, site.signed_in) = (Some(token), true),
        Err(problem) if site.key.is_none() => return Err(problem),
        _ => {}
    }
    Ok(site)
}

#[derive(serde::Serialize)]
struct CivitaiView {
    address: String,
    own_address: &'static str,
    key_hint: String,
    /// Who is signed in; "" when only the name is not known.
    who: Option<String>,
    /// The sign-in was good until it ended, and has to be made again.
    ended: bool,
}

#[tauri::command]
async fn civitai_view(hub: State<'_, Hub>) -> Answer<CivitaiView> {
    // Renews one that has run out, so that the window tells the truth. Without internet it says what it knew.
    let _ = crate::site_login::CIVITAI.token(&crate::engine::client(), hub.store.vault()).await;
    let site = civitai(&hub);
    let vault = hub.store.vault();
    Ok(CivitaiView { address: site.address, own_address: crate::comfy_lora_shop::CIVITAI, key_hint: site.key.map(|k| key_hint(&k)).unwrap_or_default(), who: crate::site_login::CIVITAI.who(vault), ended: crate::site_login::CIVITAI.has_ended(vault) })
}

/// `key`: "" keeps the one there is. Saved only when the site takes it; says what the site said.
#[tauri::command]
async fn civitai_save(hub: State<'_, Hub>, address: String, key: String, remove: bool) -> Answer<String> {
    use crate::comfy_lora_shop::{address_of, Site, CIVITAI, KEY};
    let (address, key) = (address_of(&address)?, key.trim().to_string());
    if key.len() > 500 || key.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return Err("The key contains spaces or line breaks: paste only the key".into());
    }
    let new = if remove { None } else if key.is_empty() { civitai(&hub).key } else { Some(key.clone()) };
    let said = Site { address: address.clone(), key: new, signed_in: false }.check(&crate::engine::client()).await?;
    if remove {
        hub.store.vault().delete(KEY);
    } else if !key.is_empty() {
        hub.store.vault().set(KEY, &key)?;
    }
    hub.store.update(|config| {
        config.civitai_address = if address == CIVITAI { String::new() } else { address };
        Ok(())
    })?;
    Ok(said)
}

#[tauri::command]
async fn lora_search(hub: State<'_, Hub>, wanted: crate::comfy_lora_shop::Wanted) -> Answer<crate::comfy_lora_shop::Page> {
    crate::comfy_lora_shop::search(&crate::engine::client(), &civitai(&hub), &wanted).await
}

/// Language models for Ollama and LM Studio, looked for on Hugging Face.
#[tauri::command]
async fn models_find(wanted: crate::gguf::Wanted) -> Answer<crate::gguf::Page> {
    let machine = tokio::task::spawn_blocking(crate::machine::look).await.unwrap_or_default();
    crate::gguf::search(&crate::engine::client(), &wanted, &machine).await
}

/// Models with scores, from the list of all-uncensored-ai.
#[tauri::command]
async fn models_rated(hub: State<'_, Hub>, refresh: bool) -> Answer<crate::rated::View> {
    let machine = tokio::task::spawn_blocking(crate::machine::look).await.unwrap_or_default();
    crate::rated::view(&crate::engine::client(), crate::rated::beside(hub.store.path()), crate::rated::LIST, refresh, &machine).await
}

#[tauri::command]
async fn models_licences(ids: Vec<String>) -> Answer<serde_json::Map<String, serde_json::Value>> {
    Ok(crate::rated::licences(&crate::engine::client(), &ids).await)
}

/// The user signs in in the browser: nothing to copy.
#[tauri::command]
async fn civitai_sign_in(app: AppHandle, hub: State<'_, Hub>) -> Answer<()> {
    sign_in_at(&crate::site_login::CIVITAI, app, hub).await
}

#[derive(serde::Serialize)]
struct HuggingFaceView {
    key_hint: String,
    who: Option<String>,
    ended: bool,
}

#[tauri::command]
async fn hugging_face_view(hub: State<'_, Hub>) -> Answer<HuggingFaceView> {
    let (vault, place) = (hub.store.vault(), &crate::site_login::HUGGING_FACE);
    let _ = place.token(&crate::engine::client(), vault).await;
    Ok(HuggingFaceView { key_hint: vault.get(crate::comfy_lora_shop::HF_KEY).map(|k| key_hint(&k)).unwrap_or_default(), who: place.who(vault), ended: place.has_ended(vault) })
}

/// "" takes the key away. Saved only when Hugging Face takes it.
#[tauri::command]
async fn hugging_face_save(hub: State<'_, Hub>, key: String) -> Answer<String> {
    use crate::comfy_lora_shop::{hugging_face_check, HF_KEY};
    let key = key.trim();
    if key.is_empty() {
        hub.store.vault().delete(HF_KEY);
        return Ok("The key is gone from this computer.".into());
    }
    if key.len() > 500 || key.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return Err("The key contains spaces or line breaks: paste only the key".into());
    }
    let said = hugging_face_check(&crate::engine::client(), key).await?;
    hub.store.vault().set(HF_KEY, key)?;
    Ok(said)
}

#[tauri::command]
async fn hugging_face_sign_in(app: AppHandle, hub: State<'_, Hub>) -> Answer<()> {
    sign_in_at(&crate::site_login::HUGGING_FACE, app, hub).await
}

#[tauri::command(async)]
fn hugging_face_sign_out(hub: State<'_, Hub>) {
    crate::site_login::HUGGING_FACE.forget(hub.store.vault());
}

/// The sign-in when there is one, else the key. Neither: only what is open to everybody.
async fn hugging_face_key(hub: &Hub) -> Option<String> {
    let vault = hub.store.vault();
    let token = crate::site_login::HUGGING_FACE.token(&crate::engine::client(), vault).await.ok().flatten();
    token.or_else(|| vault.get(crate::comfy_lora_shop::HF_KEY))
}

async fn sign_in_at(place: &'static crate::site_login::Place, app: AppHandle, hub: State<'_, Hub>) -> Answer<()> {
    let login = crate::site_login::Login::begin(place).await?;
    let (stop, stopped) = oneshot::channel();
    *hub.signing.lock().unwrap() = Some(stop);
    app.opener().open_url(login.url.as_str(), None::<&str>).map_err(|e| format!("Your browser could not be opened: {e}"))?;
    let done = tokio::select! {
        done = login.finish(&hub.state.client, hub.store.vault(), signin::WAIT) => done,
        _ = stopped => return Err("The sign-in was cancelled.".into()),
    };
    show(&app);
    done
}

#[tauri::command(async)]
fn civitai_sign_out(hub: State<'_, Hub>) {
    crate::site_login::CIVITAI.forget(hub.store.vault());
}

/// What the file itself says counts more than the shelf it was on. The two Wan 14B look the same inside.
fn knows_its_model(all: &[crate::comfy_loras::Lora], id: &str, base: &str) -> bool {
    all.iter().any(|l| l.id == id && !l.base.is_empty() && !(l.base == "wan-14b" && base == "wan-14b-t2v"))
}

#[derive(serde::Serialize)]
struct Added {
    id: String,
    /// The kind of model it is for; "" = its file does not say.
    #[serde(rename = "for")]
    base: String,
}

/// The user chooses files of their own on this computer, for models of kind `base` ("" = as the files say). They are copied, and not turned on. Empty: the window was closed.
#[tauri::command]
async fn lora_add(app: AppHandle, hub: State<'_, Hub>, base: String) -> Answer<Vec<Added>> {
    if !crate::comfy_loras::BASES.iter().any(|(id, _)| *id == base) {
        return Err("Unknown kind of model".into());
    }
    let (send, chosen) = oneshot::channel();
    app.dialog().file().add_filter("LoRA", &["safetensors"]).pick_files(move |files| drop(send.send(files)));
    let files: Vec<_> = chosen.await.ok().flatten().unwrap_or_default().into_iter().filter_map(|f| f.into_path().ok()).collect();
    if files.is_empty() {
        return Ok(vec![]);
    }
    let ids = hub.comfy().add_loras(files).await?;
    let provider = hub.comfy_provider();
    let all = hub.comfy().loras(&provider).await;
    let unsaid: Vec<&String> = ids.iter().filter(|id| !base.is_empty() && !knows_its_model(&all, id, &base)).collect();
    hub.store.update(|config| {
        for id in &unsaid {
            config.loras.entry((*id).clone()).or_default().base = Some(base.clone());
        }
        Ok(())
    })?;
    let of = |id: &String| if unsaid.contains(&id) { base.clone() } else { all.iter().find(|l| l.id == *id).map(|l| l.base.clone()).unwrap_or_default() };
    Ok(ids.iter().map(|id| Added { id: id.clone(), base: of(id) }).collect())
}

/// Downloads one. It is not turned on: it would change every picture.
#[tauri::command]
async fn lora_get(hub: State<'_, Hub>, from: String, base: String, id: String) -> Answer<String> {
    let client = crate::engine::client();
    let mut site = if from == "civitai" { civitai_signed(&hub).await? } else { civitai(&hub) };
    if from == "huggingface" {
        (site.key, site.signed_in) = (hugging_face_key(&hub).await, false);
    }
    let chosen = match crate::comfy_lora_shop::choose(&client, &site, &from, &base, &id).await {
        // Taken back on the page of Civitai before its time: the window must know.
        Err(problem) if problem == crate::comfy_lora_shop::NOT_ACCEPTED && site.signed_in => {
            crate::site_login::CIVITAI.end(hub.store.vault());
            return Err(crate::site_login::CIVITAI.again.into());
        }
        chosen => chosen?,
    };
    let provider = hub.comfy_provider();
    let lora = hub.comfy().get_pack(&provider, &chosen.pack).await?;
    if let Some(address) = &chosen.picture {
        if let Some(raw) = crate::comfy_lora_shop::picture(&client, address).await {
            let _ = hub.comfy().keep_lora_picture(&lora, &raw);
        }
    }
    let known = knows_its_model(&hub.comfy().loras(&provider).await, &lora, &base);
    hub.store.update(|config| {
        let said = config.loras.entry(lora.clone()).or_default();
        said.words = Some(chosen.words).filter(|w| !w.is_empty()).or(said.words.take());
        said.about = Some(chosen.about).filter(|a| !a.is_empty());
        if !known {
            said.base = Some(base);
        }
        Ok(())
    })?;
    Ok(lora)
}

/// The small picture of one, as base64.
#[tauri::command]
async fn lora_picture(hub: State<'_, Hub>, id: String) -> Answer<Option<String>> {
    Ok(hub.comfy().lora_picture(&hub.comfy_provider(), &id).await.map(|raw| base64::engine::general_purpose::STANDARD.encode(raw)))
}

/// The user gives it a picture of their own.
#[tauri::command(async)]
fn lora_picture_set(hub: State<'_, Hub>, id: String, base64: String) -> Answer<()> {
    let raw = base64::engine::general_purpose::STANDARD.decode(base64).map_err(|_| "The picture could not be read")?;
    hub.comfy().keep_lora_picture(&id, &raw)
}

/// What can be set for a picture or a video with this model, or with the first one behind a name.
#[tauri::command]
async fn model_options(hub: State<'_, Hub>, model: String) -> Answer<crate::takes::Takes> {
    let config = hub.state.store.config();
    let full = config.alias(&model).and_then(|a| a.targets.first()).map_or(model, |t| t.model.clone());
    let (provider, name) = split_model(&full).and_then(|(p, name)| Some((config.provider(p)?, name))).ok_or("This model is not there any more.")?;
    crate::control::takes(&hub.state, provider, name).await
}

#[tauri::command(async)]
fn loras_folder(app: AppHandle, hub: State<'_, Hub>) -> Answer<()> {
    let folder = hub.comfy().loras_folder().ok_or("Choose your ComfyUI under Setup first.")?;
    std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    app.opener().open_path(folder.display().to_string(), None::<&str>).map_err(|e| e.to_string())
}

/// Deletes LoRAs from the disk. The user has seen their names.
#[tauri::command]
async fn loras_delete(hub: State<'_, Hub>, ids: Vec<String>) -> Answer<()> {
    hub.comfy().delete_loras(&hub.comfy_provider(), &ids).await
}

/// Files no model here needs any more.
#[tauri::command]
async fn comfy_left_over(hub: State<'_, Hub>) -> Answer<Vec<comfy::ModelFile>> {
    hub.comfy().left_over(&hub.comfy_provider()).await
}

#[tauri::command]
async fn comfy_left_over_delete(hub: State<'_, Hub>, paths: Vec<String>) -> Answer<()> {
    hub.comfy().delete_left_over(&hub.comfy_provider(), &paths).await
}

/// What would go with a model.
#[tauri::command]
async fn comfy_model_files(hub: State<'_, Hub>, id: String) -> Answer<comfy::ModelFiles> {
    hub.comfy().files_of(&hub.comfy_provider(), &id).await
}

#[tauri::command]
async fn comfy_model_delete(hub: State<'_, Hub>, id: String, paths: Vec<String>) -> Answer<()> {
    hub.comfy().delete_model(&hub.comfy_provider(), &id, &paths).await?;
    let mut provider = hub.comfy_provider();
    provider.models.retain(|m| m.id != id);
    hub.save_provider(provider, &KeyChange::Keep, "").map(drop)
}

#[tauri::command(async)]
fn comfy_delete_workflow(hub: State<'_, Hub>, name: String) -> Answer<()> {
    hub.comfy().delete_workflow(&name)?;
    let mut provider = hub.comfy_provider();
    provider.models.retain(|m| m.id != format!("workflow/{name}"));
    hub.save_provider(provider, &KeyChange::Keep, "").map(drop)
}

/// Downloads a set of files for ComfyUI. Ends when the model is there and turned on; `comfy_view` tells how far it is.
#[tauri::command]
async fn comfy_get(hub: State<'_, Hub>, id: String) -> Answer<String> {
    get_set(&hub, &id).await
}

async fn get_set(hub: &Hub, id: &str) -> Answer<String> {
    let model = hub.comfy().get_set(&hub.comfy_provider(), id).await?;
    let mut provider = hub.comfy_provider();
    let video = crate::comfy_get::PACKS.iter().any(|p| p.id == id && p.video);
    provider.add_model(ModelEntry { id: model.clone(), services: comfy::offer(model.clone(), video).services, ..Default::default() });
    hub.save_provider(provider, &KeyChange::Keep, "")?;
    Ok(model)
}

#[tauri::command]
fn comfy_cancel(hub: State<'_, Hub>, id: String) {
    hub.comfy().downloads.cancel(&id);
}

/// Keeps a picture or a video of the Playground as a file, and says where it is.
#[tauri::command(async)]
fn keep_made(hub: State<'_, Hub>, kind: String, session: String, base64: String) -> Answer<String> {
    let raw = base64::engine::general_purpose::STANDARD.decode(base64).map_err(|_| "The file could not be read")?;
    crate::made::keep(&hub.made, &kind, &session, &raw).map(|p| p.display().to_string())
}

#[tauri::command(async)]
fn made_list(hub: State<'_, Hub>) -> Vec<String> {
    crate::made::list(&hub.made, 60)
}

#[tauri::command(async)]
fn library(hub: State<'_, Hub>) -> Vec<crate::sessions::Shelf> {
    crate::sessions::library(&hub.made)
}

#[tauri::command(async)]
fn read_made(hub: State<'_, Hub>, path: String) -> Answer<String> {
    crate::made::read(&hub.made, &path).map(|raw| base64::engine::general_purpose::STANDARD.encode(raw))
}

#[tauri::command]
async fn delete_made(hub: State<'_, Hub>, path: String) -> Answer<()> {
    crate::made::delete(&hub.made, &path, &hub.comfy().copies_made().await)
}

/// In the program of the user for such files, or in its folder.
#[tauri::command(async)]
fn show_made(app: AppHandle, hub: State<'_, Hub>, path: String, folder: bool) -> Answer<()> {
    let path = crate::made::ours(&hub.made, &path)?;
    let shown = if folder { app.opener().reveal_item_in_dir(&path) } else { app.opener().open_path(path.display().to_string(), None::<&str>) };
    shown.map_err(|e| e.to_string())
}

/// A picture or a video over the whole monitor, and back.
#[tauri::command(async)]
fn full_screen(window: tauri::WebviewWindow, on: bool) -> Answer<()> {
    window.set_fullscreen(on).map_err(|e| e.to_string())
}

#[tauri::command(async)]
fn sessions(hub: State<'_, Hub>) -> Vec<crate::chats::Entry> {
    crate::sessions::list(&hub.made)
}

#[tauri::command(async)]
fn read_session(hub: State<'_, Hub>, id: String) -> Answer<crate::sessions::Session> {
    crate::sessions::read(&hub.made, &id)
}

#[tauri::command(async)]
fn save_session(hub: State<'_, Hub>, id: String, kept: Value) -> Answer<()> {
    crate::sessions::save(&hub.made, &id, &kept)
}

#[tauri::command]
async fn delete_session(hub: State<'_, Hub>, id: String) -> Answer<()> {
    crate::sessions::delete(&hub.made, &id, &hub.comfy().copies_made().await)
}

#[tauri::command(async)]
fn chats(hub: State<'_, Hub>) -> Vec<crate::chats::Entry> {
    crate::chats::list(&hub.made)
}

#[tauri::command(async)]
fn read_chat(hub: State<'_, Hub>, id: String) -> Answer<Value> {
    crate::chats::read(&hub.made, &id)
}

#[tauri::command(async)]
fn save_chat(hub: State<'_, Hub>, id: String, chat: Value) -> Answer<()> {
    crate::chats::save(&hub.made, &id, &chat)
}

#[tauri::command]
async fn delete_chat(hub: State<'_, Hub>, id: String) -> Answer<Vec<String>> {
    crate::sessions::delete_chat(&hub.made, &id, &hub.comfy().copies_made().await)
}

#[tauri::command(async)]
fn open_made(app: AppHandle, hub: State<'_, Hub>, kind: String, session: Option<String>) -> Answer<()> {
    let place = crate::made::place(&hub.made, &kind, session.as_deref())?;
    app.opener().open_path(place.display().to_string(), None::<&str>).map_err(|e| e.to_string())
}

#[tauri::command]
fn forget_unknown(hub: State<'_, Hub>, model: String) {
    hub.state.forget_unknown(&model);
}

fn clean_app(mut app: AppEntry) -> Answer<AppEntry> {
    app.name = app.name.trim().chars().take(60).collect();
    if app.name.is_empty() {
        return Err("The app needs a name".into());
    }
    if let Some(services) = &mut app.services {
        services.retain(|s| SERVICES.contains(&s.as_str()));
    }
    Ok(app)
}

/// Saves an app; one without an id is new and gets a key.
#[tauri::command(async)]
fn save_app(hub: State<'_, Hub>, app: AppEntry) -> Answer<AppEntry> {
    let app = clean_app(app)?;
    if app.id.is_empty() {
        return hub.add_app(app);
    }
    hub.store.update(|config| {
        let slot = config.apps.iter_mut().find(|a| a.id == app.id).ok_or("This app was deleted")?;
        *slot = AppEntry { key_sha256: slot.key_sha256.clone(), program: slot.program.clone(), settings: slot.settings.clone(), ..app };
        Ok(slot.clone())
    })
}

#[tauri::command(async)]
fn delete_app(hub: State<'_, Hub>, id: String) -> Answer<()> {
    hub.store.update(|config| {
        config.apps.retain(|a| a.id != id);
        Ok(())
    })?;
    hub.store.vault().delete(&app_vault_id(&id));
    Ok(())
}

/// The key an app uses with this gateway. It opens nothing but the gateway on this computer.
#[tauri::command(async)]
fn app_key(hub: State<'_, Hub>, id: String) -> Answer<String> {
    hub.store.vault().get(&app_vault_id(&id)).ok_or_else(|| "The key is not in the key store any more. Make a new one.".into())
}

#[tauri::command(async)]
fn new_key(hub: State<'_, Hub>, id: String) -> Answer<String> {
    hub.renew_key(&id)
}

/// The user's answer to a program that wants to use a tool.
#[tauri::command]
fn answer_wish(hub: State<'_, Hub>, id: u64, word: crate::tool_door::Word) -> Answer<()> {
    hub.state.wishes.answer(id, word)
}

/// Gets a model a program asked for and turns it on. None: the user has to do something first.
async fn get_model(hub: &Hub, wish: &crate::control::Wish) -> Result<Option<String>, String> {
    use crate::control::{entry, fetch_lmstudio, on, provider_of, pull, root_of, OLLAMA};
    // Two programs may ask for the same: the second one finds it there.
    static GETTING: Mutex<BTreeMap<String, Arc<tokio::sync::Mutex<()>>>> = Mutex::new(BTreeMap::new());
    let getting = GETTING.lock().unwrap().entry(wish.key.clone()).or_default().clone();
    let _one_at_a_time = getting.lock().await;
    let name = |model: &str| on(&hub.store.config(), wish.preset, model).ok_or_else(|| format!("{} is there, but it could not be turned on.", wish.name));
    if crate::speech::ENGINES.contains(&wish.preset) {
        add_known(hub, wish.preset, String::new()).await?;
        if !wish.voice.is_empty() {
            hub.speech()?.fetch_voice(wish.preset, &wish.voice).await?;
        }
        return name(&wish.model).map(Some);
    }
    if wish.preset == comfy::PRESET {
        if comfy::mine(&hub.store.config()).is_none() || hub.comfy().models_folder().is_none() {
            let Some(folder) = hub.comfy().only_one(&hub.comfy_provider()).await else { return Ok(None) };
            use_comfy(hub, &folder).await?;
        }
        let model = match wish.model.strip_prefix(crate::control::READY) {
            Some(id) => set_up_workflow(hub, &crate::comfy_ready::Source::Ready { id: id.into() }).await?.ok_or("It was put in the window of ComfyUI: it cannot be a model of the Hub.")?,
            None => get_set(hub, &wish.model).await?,
        };
        return name(&model).map(Some);
    }
    let preset = preset_for(wish.preset).ok_or("Unknown provider")?;
    if let Some(there) = on(&hub.store.config(), wish.preset, &wish.model) {
        return Ok(Some(there));
    }
    let provider = provider_of(&hub.store.config(), preset);
    let (client, key) = (crate::engine::client(), hub.store.key(&provider.id));
    let before = if wish.preset == OLLAMA || wish.installed { vec![] } else { list_models(&client, &provider, &key).await.map_err(|e| e.message)?.into_iter().map(|m| m.id).collect() };
    if !wish.installed {
        if wish.preset == OLLAMA {
            pull(&client, &hub.tools.history, root_of(&provider), &wish.model, wish.size).await?;
        } else {
            fetch_lmstudio(&client, &hub.tools.history, root_of(&provider), &key, &wish.model).await?;
        }
    }
    let offered = list_models(&client, &provider, &key).await.map_err(|e| e.message)?;
    let new = entry(offered, &before, wish.preset, &wish.model).ok_or_else(|| format!("{} is not in the list of {}.", wish.name, preset.name))?;
    let id = new.id.clone();
    // As it is now: the download took its time.
    let known = hub.store.config().providers.iter().find(|p| p.preset == wish.preset).cloned();
    let mut provider = known.unwrap_or_else(|| Provider { id: hub.free_id(&crate::config::slugify(preset.name)), kind: "llm".into(), ..provider });
    provider.add_model(new);
    hub.save_provider(provider, &KeyChange::Keep, "")?;
    name(&id).map(Some)
}

/// Which of these models are on, with their full names. For the Handbook.
#[tauri::command]
fn models_ready(hub: State<'_, Hub>, ids: Vec<String>) -> BTreeMap<String, String> {
    let config = hub.store.config();
    ids.into_iter().filter_map(|id| crate::control::ready(&config, &id).map(|full| (id, full))).collect()
}

/// Downloads a model the user has pressed the button for, and turns it on. The full name it has then.
#[tauri::command]
async fn model_get(hub: State<'_, Hub>, id: String) -> Answer<String> {
    match crate::control::wish(&hub.state, &id, "", "").await.map_err(|e| e.message)? {
        crate::control::Found::Here(full) => Ok(full),
        crate::control::Found::ToGet(wish) => get_model(&hub, &wish).await?.ok_or_else(|| "Show the Hub your ComfyUI first: Providers, ComfyUI.".into()),
    }
}

/// Does what was allowed, and says how it ended.
async fn carry_out(app: AppHandle, want: crate::offering::Want) {
    let hub = app.state::<Hub>();
    let (stage, problem) = match fulfil(&hub, &want).await {
        Ok(stage) => (stage, String::new()),
        Err(problem) => (crate::offering::Stage::Failed, problem),
    };
    hub.state.wants.finish(want.id, stage, &problem);
    let _ = app.emit("asking", ());
}

/// Installs what a program asked for, turns it on and gives it to that program.
async fn fulfil(hub: &Hub, want: &crate::offering::Want) -> Result<crate::offering::Stage, String> {
    use crate::offering::{one_click, Kind, Stage};
    if let Some(wish) = &want.wish {
        let Some(model) = get_model(hub, wish).await? else { return Ok(Stage::NeedsUser) };
        hub.state.wants.has(want.id, model);
        return Ok(Stage::Done);
    }
    if want.kind == Kind::Provider {
        let preset = preset_for(&want.what).ok_or("Unknown provider")?;
        if !one_click(preset) {
            return Ok(Stage::NeedsUser);
        }
        if preset.id == comfy::PRESET {
            // Which of several copies, or where it is, only the user knows.
            let Some(folder) = hub.comfy().only_one(&hub.comfy_provider()).await else { return Ok(Stage::NeedsUser) };
            return use_comfy(hub, &folder).await.map(|_| Stage::Done);
        }
        if !hub.store.config().providers.iter().any(|p| p.preset == preset.id) {
            add_known(hub, preset.id, String::new()).await?;
        }
        return Ok(Stage::Done);
    }
    let there = hub.store.config().tools.iter().find(|s| if want.installed { s.id == want.what } else { s.ready == want.what }).map(|s| s.id.clone());
    let id = match there {
        Some(id) => id,
        None => hub.tools.install(tool_specs::ready().iter().find(|o| o.id == want.what).ok_or("This tool is not here any more")?)?,
    };
    hub.tools.switch(&id, true).await?;
    hub.store.update(|config| {
        let app = config.apps.iter_mut().find(|a| a.id == want.app).ok_or("This app was deleted")?;
        app.tools.entry(id.clone()).or_default();
        Ok(())
    })?;
    let Err(problem) = hub.tools.start(&id).await else { return Ok(Stage::Done) };
    let state = serde_json::to_value(hub.tools.view()).unwrap_or_default();
    let status = state["servers"].as_array().and_then(|l| l.iter().find(|s| s["id"] == id.as_str())).map(|s| s["status"]["state"].clone()).unwrap_or_default();
    if status == "set_up" || status == "sign_in" { Ok(Stage::NeedsUser) } else { Err(problem) }
}

/// The user's answer to a program that wants something installed. The work goes on by itself.
#[tauri::command]
fn answer_want(app: AppHandle, hub: State<'_, Hub>, id: u64, allow: bool, always: Option<bool>) -> Answer<()> {
    let want = hub.state.wants.answer(id, allow).ok_or("The program stopped waiting")?;
    if allow && always == Some(true) {
        hub.store.update(|config| {
            config.apps.iter_mut().find(|a| a.id == want.app).ok_or("This app was deleted")?.may_get = true;
            Ok(())
        })?;
    }
    if allow {
        tauri::async_runtime::spawn(carry_out(app, want));
    }
    Ok(())
}

/// Closes the note about one.
#[tauri::command]
fn forget_want(hub: State<'_, Hub>, id: u64) {
    hub.state.wants.forget(id);
}

/// The user's answer to a program that asked to connect.
#[tauri::command(async)]
fn answer_program(hub: State<'_, Hub>, id: u64, allow: bool) -> Answer<()> {
    let requests = &hub.state.requests;
    if !allow {
        requests.deny(id);
        return Ok(());
    }
    let asking = requests.waiting().into_iter().find(|a| a.id == id).ok_or("The program stopped waiting. Press Connect in it again.")?;
    let (app, key) = hub.connect(&asking)?;
    requests.allow(id, app, key);
    Ok(())
}

/// The programs that can connect by themselves, and which are on this computer.
#[tauri::command(async)]
fn programs() -> Vec<ProgramView> {
    crate::programs::list()
}

#[tauri::command(async)]
fn open_program(app: AppHandle, id: String) -> Answer<()> {
    let starter = crate::programs::known(&id).and_then(|p| p.starter()).ok_or("This program was not found")?;
    match starter {
        Starter::Address(url) => app.opener().open_url(url, None::<&str>),
        Starter::File(file) => app.opener().open_path(file.display().to_string(), None::<&str>),
    }
    .map_err(|e| e.to_string())
}

/// Moves the gateway to another port, or starts it again. The old port works until the new one does.
#[tauri::command]
async fn set_port(hub: State<'_, Hub>, port: u16) -> Answer<()> {
    if port < 1024 {
        return Err("Choose a port from 1024 to 65535".into());
    }
    let same = {
        let gateway = hub.gateway.lock().unwrap();
        gateway.stop.is_some() && gateway.port == port
    };
    if !same {
        hub.listen(port).await?;
    }
    hub.store.update(|config| {
        config.settings.port = port;
        Ok(())
    })
}

#[tauri::command]
async fn free_port(hub: State<'_, Hub>) -> Answer<u16> {
    let from = hub.store.config().settings.port;
    for port in (from.saturating_add(1)..=from.saturating_add(200)).filter(|p| *p >= 1024) {
        if tokio::net::TcpListener::bind(("127.0.0.1", port)).await.is_ok() {
            return Ok(port);
        }
    }
    Err("No free port was found".into())
}

#[tauri::command(async)]
#[allow(clippy::too_many_arguments)] // each is one setting of the window
fn save_settings(
    hub: State<'_, Hub>,
    welcomed: Option<bool>,
    update_prices: Option<bool>,
    look_for_updates: Option<bool>,
    make_room: Option<bool>,
    one_choice: Option<bool>,
    rest_minutes: Option<u64>,
    speech_threads: Option<u64>,
) -> Answer<()> {
    hub.store.update(|config| {
        config.settings.welcomed = welcomed.unwrap_or(config.settings.welcomed);
        config.settings.update_prices = update_prices.unwrap_or(config.settings.update_prices);
        config.settings.look_for_updates = look_for_updates.unwrap_or(config.settings.look_for_updates);
        config.settings.make_room = make_room.unwrap_or(config.settings.make_room);
        config.settings.one_choice = one_choice.unwrap_or(config.settings.one_choice);
        config.settings.rest_minutes = rest_minutes.unwrap_or(config.settings.rest_minutes).clamp(1, 240);
        config.settings.speech_threads = speech_threads.unwrap_or(config.settings.speech_threads).clamp(1, 64);
        Ok(())
    })
}

#[tauri::command]
async fn update_prices(hub: State<'_, Hub>) -> Answer<()> {
    crate::prices::update(&hub.store).await.map_err(|e| format!("The prices were not updated: {e}"))
}

/// True when there is a newer version of the app.
#[tauri::command]
async fn look_for_update(app: AppHandle, hub: State<'_, Hub>) -> Answer<bool> {
    update::look(&app, &hub.updates).await
}

/// Installs it. The page hears how much is downloaded: [so far, all or 0].
#[tauri::command]
async fn install_update(app: AppHandle, hub: State<'_, Hub>, progress: Channel<(u64, u64)>) -> Answer<()> {
    let what = crate::downloads::What { name: "A new version of Omni AI Hub".into(), kind: "update", from: "https://github.com", ..Default::default() };
    let get = Mutex::new(Some(hub.tools.history.begin(what)));
    let seen = |done, all| {
        if let Some(get) = get.lock().unwrap().as_ref() {
            get.size(all);
            get.seen(done);
        }
        let _ = progress.send((done, all));
    };
    let ended = |result: Result<(), String>| {
        if let Some(get) = get.lock().unwrap().take() {
            get.end(&result);
        }
    };
    // When the installer takes over, this program ends: the download is over before that.
    let result = update::install(&app, &hub.updates, seen, || {
        ended(Ok(()));
        hub.usage.flush();
    });
    let result = result.await;
    ended(result.clone());
    result
}

#[tauri::command(async)]
fn set_autostart(app: AppHandle, on: bool) -> Answer<()> {
    let launch = app.autolaunch();
    if on { launch.enable() } else { launch.disable() }.map_err(|e| format!("Could not change it: {e}"))
}

#[tauri::command(async)]
fn usage_report(hub: State<'_, Hub>, filter: Filter) -> Answer<Report> {
    hub.usage.report(&filter)
}

#[tauri::command(async)]
fn usage_recent(hub: State<'_, Hub>, limit: u32, app: Option<String>, provider: Option<String>) -> Answer<Vec<Row>> {
    hub.usage.recent(limit.min(500), &app.unwrap_or_default(), &provider.unwrap_or_default())
}

#[tauri::command(async)]
fn usage_clear(hub: State<'_, Hub>) -> Answer<()> {
    hub.usage.flush();
    hub.usage.clear()
}

/// Saves the statistics in Downloads and shows the file.
#[tauri::command(async)]
fn usage_csv(app: AppHandle, hub: State<'_, Hub>) -> Answer<String> {
    let csv = hub.usage.csv()?;
    let dir = app.path().download_dir().map_err(|e| e.to_string())?;
    let name = |n: u32| if n == 0 { "omni-ai-hub-usage.csv".into() } else { format!("omni-ai-hub-usage-{n}.csv") };
    let path = (0..1000).map(|n| dir.join(name(n))).find(|p| !p.exists()).ok_or("Too many exports in Downloads")?;
    std::fs::write(&path, csv).map_err(|e| format!("Could not save the file: {e}"))?;
    let _ = app.opener().reveal_item_in_dir(&path);
    Ok(path.display().to_string())
}

#[derive(Deserialize)]
pub struct Play {
    id: u32,
    /// Under /v1
    path: String,
    #[serde(default)]
    json: Option<Value>,
    /// A recording
    #[serde(default)]
    audio: Option<String>,
    #[serde(default)]
    content_type: Option<String>,
}

#[derive(Clone, Serialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum Played {
    Start { status: u16, content_type: String, model: String, attempts: u32 },
    Text { text: String },
    Data { base64: String },
    End { row: Option<Box<Row>> },
}

/// One request of the Playground, through the same gateway every app uses, without leaving the program.
#[tauri::command]
async fn play(hub: State<'_, Hub>, request: Play, events: Channel<Played>) -> Answer<()> {
    if !request.path.starts_with('/') || request.path.contains("..") {
        return Err("Wrong address".into());
    }
    let engine = base64::engine::general_purpose::STANDARD;
    let (method, content_type, body) = match (&request.json, &request.audio) {
        (Some(json), _) => (Method::POST, "application/json".to_string(), Body::from(json.to_string())),
        (_, Some(audio)) => (
            Method::POST,
            request.content_type.clone().unwrap_or_else(|| "audio/wav".into()),
            Body::from(engine.decode(audio).map_err(|_| "The recording could not be read")?),
        ),
        _ => (Method::GET, "application/json".into(), Body::empty()),
    };
    let http = Request::builder()
        .method(method)
        .uri(format!("/v1{}", request.path))
        .header(header::AUTHORIZATION, format!("Bearer {}", hub.state.token()))
        .header(header::CONTENT_TYPE, content_type)
        .body(body)
        .map_err(|e| e.to_string())?;
    let (stop, mut stopped) = oneshot::channel();
    hub.playing.lock().unwrap().insert(request.id, stop);
    let began = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0);
    let answered_by = Mutex::new(String::new());
    let work = async {
        let Ok(response) = router(hub.state.clone()).oneshot(http).await;
        let headers = response.headers().clone();
        let text = |name: &str| headers.get(name).and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
        let kind = text("content-type");
        *answered_by.lock().unwrap() = text("x-omni-model");
        let _ = events.send(Played::Start {
            status: response.status().as_u16(),
            model: text("x-omni-model"),
            attempts: text("x-omni-attempts").parse().unwrap_or(0),
            content_type: kind.clone(),
        });
        let is_text = kind.starts_with("text/") || kind.contains("json");
        let mut body = response.into_body().into_data_stream();
        let mut waiting: Vec<u8> = Vec::new();
        while let Some(chunk) = body.next().await {
            waiting.extend_from_slice(&chunk.map_err(|_| "The answer was cut off")?);
            if is_text {
                // A letter may be split between two chunks: its first part waits.
                let whole = match std::str::from_utf8(&waiting) {
                    Ok(_) => waiting.len(),
                    Err(e) if e.error_len().is_none() => e.valid_up_to(),
                    Err(_) => waiting.len(),
                };
                let part: Vec<u8> = waiting.drain(..whole).collect();
                let _ = events.send(Played::Text { text: String::from_utf8_lossy(&part).into_owned() });
            }
        }
        if !is_text {
            let _ = events.send(Played::Data { base64: engine.encode(&waiting) });
        }
        Ok::<(), String>(())
    };
    let result = tokio::select! {
        result = work => result,
        _ = &mut stopped => Ok(()),
    };
    hub.playing.lock().unwrap().remove(&request.id);
    let usage = hub.usage.clone();
    let model = answered_by.into_inner().unwrap();
    let row = tauri::async_runtime::spawn_blocking(move || {
        usage.flush();
        // Two may run side by side, and other programs too: the line of this one.
        let mine = |r: &Row| r.app == "playground" && r.at >= began && (model.is_empty() || format!("{}/{}", r.provider, r.model) == model);
        usage.recent(50, "", "").ok()?.into_iter().filter(mine).min_by_key(|r| r.at)
    });
    let _ = events.send(Played::End { row: row.await.ok().flatten().map(Box::new) });
    result
}

#[tauri::command]
fn play_stop(hub: State<'_, Hub>, id: u32) {
    hub.playing.lock().unwrap().remove(&id);
}

/// Opens a provider's key or price page in the browser: https only.
#[tauri::command]
fn open_link(app: AppHandle, url: String) -> Answer<()> {
    if !url.starts_with("https://") || url.contains(char::is_whitespace) {
        return Err("Only https links open".into());
    }
    app.opener().open_url(url, None::<&str>).map_err(|e| e.to_string())
}

#[tauri::command]
fn quit(app: AppHandle) {
    leave(&app);
}

fn leave(app: &AppHandle) {
    if let Some(hub) = app.try_state::<Hub>() {
        hub.usage.flush();
        hub.comfy().end();
        if let Some(edge) = hub.state.edge.get() {
            edge.end();
        }
        if let Some(speech) = hub.state.speech.get() {
            speech.end();
        }
        hub.tools.end();
    }
    app.exit(0);
}

fn show(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        // Tests of the window (debug builds only) must not take the screen or the keyboard of
        // whoever works on this computer: it opens outside every monitor and never takes the focus.
        if cfg!(debug_assertions) && std::env::var_os("OMNI_HUB_OFFSCREEN").is_some() {
            let _ = window.set_focusable(false);
            let _ = window.set_skip_taskbar(true);
            let _ = window.set_size(tauri::PhysicalSize::new(1920, 1009));
            let _ = window.set_position(tauri::PhysicalPosition::new(-20000, -20000));
            let _ = window.show();
            return;
        }
        if !app.state::<Hub>().shown.swap(true, Ordering::Relaxed) {
            let _ = window.maximize();
        }
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

fn tray(app: &AppHandle) -> tauri::Result<()> {
    use tauri::menu::{Menu, MenuItem};
    use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
    let open = MenuItem::with_id(app, "open", "Open Omni AI Hub", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
    let mut tray = TrayIconBuilder::with_id("main")
        .tooltip("Omni AI Hub")
        .menu(&Menu::with_items(app, &[&open, &quit])?)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "open" => show(app),
            "quit" => leave(app),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                show(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app).map(|_| ())
}

fn random_token() -> String {
    new_app_key().replacen("omni-", "playground-", 1)
}

pub fn run(store: Store, usage: Usage, local_dir: std::path::PathBuf, args: &[String]) {
    let has = |args: &[String], name: &str| args.iter().any(|a| a == name);
    let (hidden, from_pal) = (has(args, "--hidden"), has(args, "--settings"));
    let (store, usage) = (Arc::new(store), Arc::new(usage));
    let state = AppState::new(store.clone(), Some(usage.clone()), random_token(), false).expect("the token is long enough");
    let history = crate::downloads::History::open(local_dir.join("downloads.json"));
    let comfy = Arc::new(Comfy::new(local_dir.join("comfyui"), store.clone(), history.clone()));
    let _ = state.comfy.set(comfy.clone());
    let made = local_dir.clone();
    let tools = Arc::new(Tools::new(local_dir.join("tools"), store.clone(), history));
    let _ = state.tools.set(tools.clone());
    let _ = state.edge.set(crate::edge::Edge::new(tools.clone()));
    let _ = state.speech.set(crate::speech::Speech::new(tools.clone(), store.clone(), local_dir.join("speech")));
    let hub = Hub { going: Mutex::default(), made, tools, store, usage, state, gateway: Mutex::default(), stays: AtomicBool::new(!from_pal), playing: Mutex::default(), signing: Mutex::default(), updates: Updates::default(), announces: !from_pal, shown: AtomicBool::new(false) };
    let mut builder = tauri::Builder::default();
    // A trial copy with a home of its own runs beside the user's own Hub, and must not bring its window up.
    if !(cfg!(debug_assertions) && std::env::var_os("OMNI_HUB_HOME").is_some()) {
        builder = builder.plugin(tauri_plugin_single_instance::init(move |app, args, _cwd| {
            if !has(&args, "--settings") {
                app.state::<Hub>().stays.store(app.tray_by_id("main").is_some(), Ordering::Relaxed);
            }
            if !has(&args, "--hidden") {
                show(app);
            }
        }));
    }
    builder
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_autostart::init(tauri_plugin_autostart::MacosLauncher::LaunchAgent, Some(vec!["--hidden"])))
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(hub)
        .setup(move |app| {
            let handle = app.handle().clone();
            let hub = app.state::<Hub>();
            let config = hub.store.config();
            if config.apps.is_empty() && !config.settings.welcomed && hub.store.problem().is_none() {
                if let Err(problem) = hub.add_app(AppEntry { name: "My apps".into(), enabled: true, ..Default::default() }) {
                    warn!("{problem}");
                }
            }
            if let Err(problem) = tauri::async_runtime::block_on(hub.listen(config.settings.port)) {
                warn!("{problem}");
            }
            tauri::async_runtime::spawn(crate::prices::keep_fresh(hub.store.clone()));
            let speaking = hub.state.clone();
            tauri::async_runtime::spawn(async move {
                loop {
                    tokio::time::sleep(Duration::from_secs(60)).await;
                    let idle = speaking.store.config().settings.rest_minutes.max(1);
                    if let Some(speech) = speaking.speech.get() {
                        let config = speaking.store.config();
                        speech.rest_when_idle(idle, |engine| speaking.presence.holds(&config, engine));
                    }
                    comfy.notice_new().await;
                    if !speaking.presence.holds(&speaking.store.config(), crate::comfy::PRESET) {
                        comfy.rest_when_idle(idle).await;
                    }
                }
            });
            tauri::async_runtime::spawn(crate::presence::watch(hub.state.clone()));
            let window = handle.clone();
            tauri::async_runtime::spawn(async move {
                tokio::time::sleep(Duration::from_secs(5)).await;
                own_voice(&window.state::<Hub>()).await;
            });
            // Pal Engine replaces its own copy itself.
            if hub.announces {
                let tools = hub.tools.clone();
                tauri::async_runtime::spawn(async move { tools.start_chosen().await });
                tauri::async_runtime::spawn(update::keep_looking(handle.clone(), hub.store.clone()));
            }
            let (state, window) = (hub.state.clone(), handle.clone());
            tauri::async_runtime::spawn(async move {
                loop {
                    state.requests.bell.notified().await;
                    show(&window);
                    let _ = window.emit("asking", ());
                }
            });
            let state = hub.state.clone();
            tauri::async_runtime::spawn(async move { crate::control::tidy(&state).await });
            let (state, window) = (hub.state.clone(), handle.clone());
            tauri::async_runtime::spawn(async move {
                loop {
                    state.wants.bell.notified().await;
                    for want in state.wants.to_begin() {
                        tauri::async_runtime::spawn(carry_out(window.clone(), want));
                    }
                    let _ = window.emit("asking", ());
                }
            });
            let (state, window) = (hub.state.clone(), handle.clone());
            tauri::async_runtime::spawn(async move {
                loop {
                    state.window.bell.notified().await;
                    for news in state.window.take() {
                        match news {
                            crate::offering::News::Open(program) => {
                                if program.is_some() {
                                    *window.state::<Hub>().going.lock().unwrap() = program;
                                }
                                show(&window);
                                let _ = window.emit("open", ());
                            }
                            crate::offering::News::Changed => drop(window.emit("changed", ())),
                        }
                    }
                }
            });
            if let Err(error) = tray(&handle) {
                // Without a tray icon a hidden window could not be found again.
                warn!("No tray icon: {error}");
                hub.stays.store(false, Ordering::Relaxed);
            }
            if !hidden {
                show(&handle);
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                if window.state::<Hub>().stays.load(Ordering::Relaxed) {
                    let _ = window.hide();
                } else {
                    leave(window.app_handle());
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            catalog, load, save_provider, delete_provider, fetch_models, quick_add, openrouter_sign_in, cancel_sign_in, detect_local, set_voice, forget_settings, save_alias, delete_alias, use_model, switch_model, switch_models,
            context_size, market_view, market_find, workflow_plan, workflow_set_up, model_options, loras_delete, comfy_left_over, comfy_left_over_delete, lora_picture, lora_picture_set,
            models_ready, models_find, models_rated, models_licences, model_get, speech_view, speech_shelf, speech_get_voices, speech_drop_voice, speech_run_on, speech_language, own_voices, learn_voice, forget_voice, load_model, doings, doing_stop, downloads, download_stop, downloads_clear, download_folder, status, unload, comfy_view, comfy_search, comfy_open, comfy_use, comfy_rest, comfy_save_workflow, comfy_delete_workflow, comfy_model_files, comfy_model_delete, loras_view, lora_set, lora_add, loras_folder, civitai_view, civitai_save, civitai_sign_in, civitai_sign_out, hugging_face_view, hugging_face_save, hugging_face_sign_in, hugging_face_sign_out, lora_search, lora_get, comfy_get, comfy_cancel, keep_made, made_list, library, sessions, read_session, save_session, delete_session, read_made, delete_made, show_made, full_screen, open_made, chats, read_chat, save_chat, delete_chat,
            answer_wish, answer_want, forget_want, going, programs_open, tools_view, tools_read, tools_add, tools_install, tools_set_up, pick_folder, tools_bundle, tools_search, tools_remove, tools_switch, tools_auto_start, tools_set, tools_start, tools_stop, tools_sign_in, tool_call, tool_call_stop,
            forget_unknown, save_app, delete_app, app_key, new_key, answer_program, programs, open_program, set_port, free_port, save_settings, update_prices, look_for_update, install_update, set_autostart,
            usage_report, usage_recent, usage_clear, usage_csv, play, play_stop, open_link, quit
        ])
        .build(tauri::generate_context!())
        .expect("Omni AI Hub could not open its window")
        .run(|_app, _event| {
            // A click on the Dock icon while the window is hidden.
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Reopen { .. } = _event {
                show(_app);
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pasted_keys_are_trimmed_and_checked() {
        assert_eq!(clean_key("  sk-abc123  \n").unwrap(), "sk-abc123");
        assert!(clean_key("").is_err());
        assert!(clean_key("sk-abc 123").is_err());
        assert!(clean_key(&"x".repeat(MAX_KEY_CHARS + 1)).is_err());
    }
}
