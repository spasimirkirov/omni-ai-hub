//! Tools for models: MCP servers a person added in the window. They run on this computer, with the
//! Hub's own `uv` or Node, or on the internet. A server is started when it is needed and ends with
//! the Hub. Nothing is used without the user's word: that is checked here, not in the window.
//! https://modelcontextprotocol.io/specification/2026-07-28

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use rmcp::model::{CallToolRequestParams, ClientCapabilities, ClientConfig, ContentBlock, Implementation, ProtocolVersion, ResourceContents, Tool};
use rmcp::service::{ClientInitializeError, ClientLifecycleMode, ClientServiceExt, RoleClient, RunningService};
use rmcp::transport::auth::{AuthClient, AuthError, AuthorizationManager, AuthorizationRequest, CredentialStore, OAuthState, StoredCredentials};
use rmcp::transport::streamable_http_client::StreamableHttpClientTransportConfig;
use rmcp::transport::StreamableHttpClientTransport;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::config::{host_kind, sha256_hex, HostKind, ToolServer};
use crate::downloads::{Get, History, What};
use crate::engine::{self, Package};
use crate::store::Store;
use crate::tool_specs::{self, call_name, command_line, fetch_only, free_id, runtime, Drafts, Offer, OURS};
use crate::{info, warn};

const UV: &str = "0.14.0";
const NODE: &str = "26.15.1";
const REGISTRY: &str = "https://registry.modelcontextprotocol.io/v0.1/servers";
/// To answer that it is there. What it needs was downloaded before that.
const START: Duration = Duration::from_secs(60);
/// The first download of a big tool on a slow line.
const FETCH: Duration = Duration::from_secs(20 * 60);
/// A render or a video takes long; the user can stop it.
const CALL: Duration = Duration::from_secs(30 * 60);
/// Our own small tools, and what they share. Nixri runs the same files where there is no Hub.
const SCRIPTS: [(&str, &str); 4] = [
    ("mail.py", include_str!("mail.py")), ("calendar_tool.py", include_str!("calendar_tool.py")), ("news_tool.py", include_str!("news_tool.py")), ("tool_server.py", include_str!("tool_server.py")),
];
const MAX_TEXT: usize = 400_000;
const MAX_PICTURES: usize = 8;
const MAX_BUNDLE: usize = 200 * 1024 * 1024;

/// Our own copies: (system, file, bytes, SHA-256), from the release pages on 2026-12-30.
type Build = (&'static str, &'static str, u64, &'static str);
const UV_BUILDS: [Build; 6] = [
    ("windows-x86_64", "uv-x86_64-pc-windows-msvc.zip", 15809813, "4599e5fcab7f4eb1c1524c2ead0a95f825971b5d32015cdc22477193b4b7e27f"),
    ("windows-aarch64", "uv-aarch64-pc-windows-msvc.zip", 16033577, "8499027486706f43a068b484e8ff22cc2eafe84d9207da46de848832544ff404"),
    ("macos-x86_64", "uv-x86_64-apple-darwin.tar.gz", 17705571, "07fdb9ee2c47f75a690aa112499a47795d16f4d4c6003e1fb039d129a7f75f45"),
    ("macos-aarch64", "uv-aarch64-apple-darwin.tar.gz", 14761448, "9f29a3f22aff771cb5695eb5e3f77e359177e6d09ea0278b0aa3928ec6b63fb1"),
    ("linux-x86_64", "uv-x86_64-unknown-linux-gnu.tar.gz", 17300110, "5ef099434875a9c9178db4c6d058b829f9b0619aaf9258ee38dec848acc216b9"),
    ("linux-aarch64", "uv-aarch64-unknown-linux-gnu.tar.gz", 16372297, "8c02faed8eca1fba99194a9ee56c4795ff78d894bb28559cc2898257d7a88fef"),
];
const NODE_BUILDS: [Build; 6] = [
    ("windows-x86_64", "node-v26.15.1-win-x64.zip", 41382715, "d2547f11d5f9b9d227c73ae32ce7c47ea9acfdf1fe77421268909c5e0c37de1e"),
    ("windows-aarch64", "node-v26.15.1-win-arm64.zip", 36992411, "41319cc1ed09ff2ec785fcc23343867d03e9479c5ebed3546a7fa50fb220729a"),
    ("macos-x86_64", "node-v26.15.1-darwin-x64.tar.gz", 60010689, "e03baed9ebdf74d98987bff133984d3546458ace517fe6669c6e995ff0c61a32"),
    ("macos-aarch64", "node-v26.15.1-darwin-arm64.tar.gz", 58495756, "61736b6519adcc3142aba5a7cffe0763cd750f96b58a27ea4c95f109d9fe6515"),
    ("linux-x86_64", "node-v26.15.1-linux-x64.tar.gz", 64168271, "1866b4e5a0116e006cdffd40c32980429760613406df18fa5e8900efd0a662cd"),
    ("linux-aarch64", "node-v26.15.1-linux-arm64.tar.gz", 63387939, "445cbe20f8dd106dabd470c81bcb0f7758684dac81dc2b68dffcb8af6de927b5"),
];

/// What a program may know of the user's environment. Keys of other programs often lie there.
const PASSED_ON: [&str; 32] = [
    "PATH", "PATHEXT", "SYSTEMROOT", "SYSTEMDRIVE", "WINDIR", "COMSPEC", "TEMP", "TMP", "TMPDIR", "HOME", "HOMEDRIVE", "HOMEPATH", "USERPROFILE", "APPDATA",
    "LOCALAPPDATA", "PROGRAMDATA", "PROGRAMFILES", "PROGRAMFILES(X86)", "PROGRAMW6432", "NUMBER_OF_PROCESSORS", "PROCESSOR_ARCHITECTURE", "LANG", "LC_ALL", "USER",
    "USERNAME", "SHELL", "DISPLAY", "WAYLAND_DISPLAY", "XAUTHORITY", "XDG_RUNTIME_DIR", "DBUS_SESSION_BUS_ADDRESS", "SSL_CERT_FILE",
];

/// A program that speaks with us; it ends with everything it started.
pub struct Process {
    pub child: tokio::process::Child,
    #[cfg(windows)]
    job: Arc<engine::job::Job>,
}

/// Looks at a program without holding it: which processes it consists of.
#[derive(Default)]
pub struct Watch {
    #[cfg(windows)]
    job: std::sync::Weak<engine::job::Job>,
}

impl Watch {
    /// Empty when it has ended, and on systems where this is not known.
    pub fn pids(&self) -> Vec<u32> {
        #[cfg(windows)]
        return self.job.upgrade().map(|job| job.pids()).unwrap_or_default();
        #[cfg(not(windows))]
        vec![]
    }
}

impl Process {
    pub fn watch(&self) -> Watch {
        Watch {
            #[cfg(windows)]
            job: Arc::downgrade(&self.job),
        }
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        // On Unix it leads a group of its own; on Windows the job ends all.
        #[cfg(unix)]
        if let Some(id) = self.child.id() {
            let _ = std::process::Command::new("kill").args(["-TERM", "--", &format!("-{id}")]).status();
        }
        let _ = self.child.start_kill();
    }
}

struct Live {
    client: RunningService<RoleClient, ClientConfig>,
    _process: Option<Process>,
}

#[derive(Default, Clone, Serialize)]
pub struct Status {
    /// "": not started, "downloading", "starting", "ready", "set_up", "sign_in" or "failed".
    pub state: String,
    pub problem: String,
    pub got: u64,
    pub size: u64,
}

#[derive(Default)]
struct One {
    live: tokio::sync::Mutex<Option<Live>>,
    /// Counts how often it was told to stop: a start that is going on, or waits its turn, gives up.
    stops: tokio::sync::watch::Sender<u64>,
    status: Mutex<Status>,
    /// As it listed them last.
    tools: Mutex<Vec<Tool>>,
}

#[derive(Serialize)]
pub struct ToolView {
    name: String,
    title: String,
    about: String,
    /// The name and the input as a model is told.
    call: String,
    input: Value,
    on: bool,
    /// Used without asking.
    allowed: bool,
    /// It was allowed, but looks different now.
    changed: bool,
    /// What the server says of itself; only a hint.
    reads_only: bool,
}

#[derive(Serialize)]
pub struct ServerView {
    id: String,
    name: String,
    on: bool,
    auto_start: bool,
    ready: String,
    runs: String,
    remote: bool,
    signed_in: bool,
    status: Status,
    /// What can be set, with the values that are not secret and the names of the secrets that are there.
    fields: Vec<tool_specs::Field>,
    values: std::collections::BTreeMap<String, String>,
    secrets: Vec<String>,
    note: String,
    steps: Vec<String>,
    tools: Vec<ToolView>,
}

#[derive(Serialize)]
pub struct View {
    servers: Vec<ServerView>,
    ready: &'static [Offer],
}

#[derive(Debug, Default, Serialize)]
pub struct Said {
    /// The user has to say yes first; nothing was done.
    pub ask: bool,
    pub changed: bool,
    pub failed: bool,
    pub text: String,
    /// Pictures as data: addresses.
    pub pictures: Vec<String>,
    /// Where what it says comes from, whatever the model tells of it.
    pub sources: Vec<crate::sources::Source>,
}

#[derive(Deserialize, Clone, Copy, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Allow {
    /// Only if it was always allowed before.
    Ask,
    Once,
    Always,
}

pub struct Tools {
    dir: PathBuf,
    store: Arc<Store>,
    running: Mutex<HashMap<String, Arc<One>>>,
    calls: Mutex<HashMap<u32, tokio::sync::oneshot::Sender<()>>>,
    /// Only one download of uv or Node at a time.
    runtimes: tokio::sync::Mutex<()>,
    adding: Mutex<()>,
    pub history: History,
}

/// The first run of a program, which downloads its libraries.
pub struct First {
    get: Get,
    mark: PathBuf,
    what: String,
    had: usize,
}

/// The sign-in of one server, in the key store. Windows takes at most 2560 bytes a key, so it is
/// cut in parts.
#[derive(Clone)]
struct Kept {
    store: Arc<Store>,
    id: String,
}

const PART: usize = 1000;
fn secret_id(server: &str, name: &str) -> String {
    format!("tool:{server}:{name}")
}

impl Kept {
    fn part(&self, n: usize) -> String {
        secret_id(&self.id, &format!("#sign-in-{n}"))
    }
    fn read(&self) -> Option<StoredCredentials> {
        let vault = self.store.vault();
        let first = vault.get(&self.part(0))?;
        let (count, first) = first.split_once(' ')?;
        let mut text = first.to_string();
        for n in 1..count.parse().ok()? {
            text += &vault.get(&self.part(n))?;
        }
        serde_json::from_str(&text).ok()
    }
    fn write(&self, credentials: &StoredCredentials) -> Result<(), String> {
        let text: Vec<char> = serde_json::to_string(credentials).map_err(|e| e.to_string())?.chars().collect();
        let parts: Vec<String> = text.chunks(PART).map(|c| c.iter().collect()).collect();
        self.delete();
        // The first says how many there are, so it goes last.
        for (n, part) in parts.iter().enumerate().skip(1) {
            self.store.vault().set(&self.part(n), part)?;
        }
        self.store.vault().set(&self.part(0), &format!("{} {}", parts.len(), parts.first().map_or("", |p| p)))
    }
    fn delete(&self) {
        let mut n = 0;
        while n == 0 || self.store.vault().get(&self.part(n)).is_some() {
            self.store.vault().delete(&self.part(n));
            n += 1;
        }
    }
}

#[async_trait::async_trait]
impl CredentialStore for Kept {
    async fn load(&self) -> Result<Option<StoredCredentials>, AuthError> {
        Ok(self.read())
    }
    async fn save(&self, credentials: StoredCredentials) -> Result<(), AuthError> {
        self.write(&credentials).map_err(AuthError::InternalError)
    }
    async fn clear(&self) -> Result<(), AuthError> {
        self.delete();
        Ok(())
    }
}

fn who() -> ClientConfig {
    ClientConfig::new(ClientCapabilities::default(), Implementation::new("omni-ai-hub", env!("CARGO_PKG_VERSION")))
}

fn lifecycle() -> ClientLifecycleMode {
    ClientLifecycleMode::Auto { preferred_versions: vec![ProtocolVersion::V_2026_07_28], legacy_version: Some(ProtocolVersion::LATEST_WITH_INITIALIZE) }
}

/// How a tool looks to a model. When this changes the user is asked again.
pub fn mark(tool: &Tool) -> String {
    sha256_hex(&json!([tool.name, tool.title, tool.description, tool.input_schema]).to_string())
}

/// The last lines a program wrote before it failed.
fn tail(log: &Path) -> String {
    let bytes = std::fs::read(log).unwrap_or_default();
    let text = String::from_utf8_lossy(&bytes[bytes.len().saturating_sub(4000)..]).into_owned();
    let lines: Vec<&str> = text.lines().map(str::trim_end).filter(|l| !l.is_empty()).collect();
    lines[lines.len().saturating_sub(6)..].join("\n")
}

fn build(builds: &[Build], from: String) -> Result<Package, String> {
    let here = format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH);
    let (_, file, size, sha256) = builds.iter().find(|b| b.0 == here).ok_or("There is no version of it for this computer")?;
    Ok(Package { url: format!("{from}/{file}"), size: *size, sha256: sha256.to_string() })
}

impl Tools {
    pub fn new(dir: PathBuf, store: Arc<Store>, history: History) -> Tools {
        Tools { dir, store, history, running: Default::default(), calls: Default::default(), runtimes: Default::default(), adding: Default::default() }
    }

    pub fn dir(&self) -> &std::path::Path {
        &self.dir
    }

    fn server(&self, id: &str) -> Result<ToolServer, String> {
        self.store.config().tools.iter().find(|s| s.id == id).cloned().ok_or_else(|| "This tool is not here any more".into())
    }

    fn one(&self, id: &str) -> Arc<One> {
        self.running.lock().unwrap().entry(id.into()).or_default().clone()
    }

    fn kept(&self, id: &str) -> Kept {
        Kept { store: self.store.clone(), id: id.into() }
    }

    pub fn view(&self) -> View {
        let config = self.store.config();
        let servers = config.tools.iter().map(|server| {
            let one = self.one(&server.id);
            let tools = one.tools.lock().unwrap().iter().map(|t| {
                let allowed = server.allowed.get(t.name.as_ref());
                ToolView {
                    title: t.title.clone().or_else(|| t.annotations.as_ref()?.title.clone()).unwrap_or_default(),
                    about: t.description.as_deref().unwrap_or("").into(), call: call_name(&server.id, &t.name), input: Value::Object((*t.input_schema).clone()),
                    on: !server.off.iter().any(|o| *o == t.name), allowed: allowed.is_some_and(|m| *m == mark(t)), changed: allowed.is_some_and(|m| *m != mark(t)),
                    reads_only: t.annotations.as_ref().and_then(|a| a.read_only_hint) == Some(true), name: t.name.to_string(),
                }
            }).collect();
            let mut status = one.status.lock().unwrap().clone();
            if !tool_specs::missing(server).is_empty() {
                status = Status { state: "set_up".into(), ..Default::default() };
            }
            let offer = server.offer.clone().unwrap_or_default();
            ServerView {
                id: server.id.clone(), name: server.name.clone(), on: server.on, auto_start: server.auto_start, ready: server.ready.clone(), runs: command_line(server), remote: !server.url.is_empty(),
                signed_in: !server.url.is_empty() && self.store.vault().get(&self.kept(&server.id).part(0)).is_some(), status, tools,
                fields: offer.fields, note: offer.note, steps: offer.steps, values: server.values.clone(), secrets: server.secrets.clone(),
            }
        }).collect();
        View { servers, ready: tool_specs::ready() }
    }

    /// Saves servers a person has just agreed to.
    pub fn add(&self, drafts: Drafts) -> Result<Vec<String>, String> {
        // Two quick clicks must not add it twice.
        let _one_at_a_time = self.adding.lock().unwrap();
        if let Some(there) = self.store.config().tools.iter().find(|s| drafts.iter().any(|(d, _)| tool_specs::same(s, d))) {
            return Err(format!("{} is installed already", there.name));
        }
        let mut ids = Vec::new();
        for (mut server, secrets) in drafts {
            tool_specs::check(&server)?;
            server.id = free_id(&server.name, &self.store.config().tools);
            (server.allowed, server.off) = Default::default();
            for (name, value) in &secrets {
                self.store.vault().set(&secret_id(&server.id, name), value)?;
            }
            info!("Tool added: {}", server.id);
            ids.push(server.id.clone());
            self.store.update(|config| {
                config.tools.push(server);
                Ok(())
            })?;
        }
        Ok(ids)
    }

    /// The folder of a tool that was given none.
    fn own_folder(&self) -> PathBuf {
        self.dir.parent().unwrap_or(&self.dir).join("files")
    }

    /// Nothing is asked: what it needs is in its settings.
    pub fn install(&self, offer: &Offer) -> Result<String, String> {
        let own = self.own_folder();
        std::fs::create_dir_all(&own).map_err(|e| e.to_string())?;
        let draft = tool_specs::filled(offer, &Default::default(), &[], &own)?;
        Ok(self.add(vec![draft])?.remove(0))
    }

    /// Changes its settings. A secret that is left empty stays as it was. It has to be started again.
    pub async fn set_up(&self, id: &str, values: &std::collections::BTreeMap<String, String>) -> Result<(), String> {
        let old = self.server(id)?;
        let offer = old.offer.as_ref().ok_or("It has no settings")?;
        let (new, secrets) = tool_specs::filled(offer, values, &old.secrets, &self.own_folder())?;
        for (name, value) in &secrets {
            self.store.vault().set(&secret_id(id, name), value)?;
        }
        // A sign-in belongs to the client it was made with.
        if !old.url.is_empty() && (old.values != new.values || !secrets.is_empty()) {
            self.kept(id).delete();
        }
        self.change(id, |s| (s.args, s.settings, s.secrets, s.values) = (new.args, new.settings, new.secrets, new.values))?;
        self.stop(id).await;
        Ok(())
    }

    /// Unpacks a bundle and says what is in it. It is added only after the user agreed.
    pub fn open_bundle(&self, bytes: &[u8]) -> Result<Offer, String> {
        if bytes.len() > MAX_BUNDLE {
            return Err("This file is too big".into());
        }
        // The same file has the same place.
        let mark = engine::sha256(bytes);
        let dir = self.dir.join("bundles").join(&mark[..16]);
        let disk = |e: std::io::Error| format!("The file could not be unpacked: {e}");
        if !dir.join("manifest.json").is_file() {
            let work = dir.with_extension("part");
            let _ = std::fs::remove_dir_all(&work);
            std::fs::create_dir_all(&work).map_err(disk)?;
            let archive = work.join("bundle.zip");
            let out = work.join("out");
            let done = std::fs::write(&archive, bytes).map_err(disk).and_then(|_| engine::unpack(&archive, &out)).and_then(|_| {
                let _ = std::fs::remove_dir_all(&dir);
                std::fs::rename(&out, &dir).map_err(disk)
            });
            let _ = std::fs::remove_dir_all(&work);
            done?;
        }
        let manifest = std::fs::read_to_string(dir.join("manifest.json")).map_err(|_| "This is not a bundle with tools (.mcpb): it has no manifest.json")?;
        tool_specs::from_bundle(&manifest, &dir)
    }

    pub async fn remove(&self, id: &str) -> Result<(), String> {
        let server = self.server(id)?;
        self.stop(id).await;
        self.store.update(|config| {
            config.tools.retain(|s| s.id != id);
            // The next one with this name is another tool.
            config.apps.iter_mut().for_each(|a| drop(a.tools.remove(id)));
            Ok(())
        })?;
        for name in &server.secrets {
            self.store.vault().delete(&secret_id(id, name));
        }
        self.kept(id).delete();
        self.running.lock().unwrap().remove(id);
        let _ = std::fs::remove_file(self.log(id));
        // A bundle no other server uses.
        let bundles = self.dir.join("bundles");
        let used = |s: &ToolServer, dir: &Path| s.args.iter().chain([&s.program]).any(|a| a.contains(&*dir.to_string_lossy()));
        for entry in std::fs::read_dir(bundles).into_iter().flatten().flatten() {
            if used(&server, &entry.path()) && !self.store.config().tools.iter().any(|s| used(s, &entry.path())) {
                let _ = std::fs::remove_dir_all(entry.path());
            }
        }
        Ok(())
    }

    pub async fn switch(&self, id: &str, on: bool) -> Result<(), String> {
        self.change(id, |s| s.on = on)?;
        if !on {
            self.stop(id).await;
        }
        Ok(())
    }

    pub fn set_auto_start(&self, id: &str, on: bool) -> Result<(), String> {
        self.change(id, |s| s.auto_start = on)
    }

    /// With the Hub: those the user chose, side by side. The page Tools says why one did not start.
    pub async fn start_chosen(&self) {
        let chosen: Vec<String> = self.store.config().tools.iter().filter(|s| s.on && s.auto_start).map(|s| s.id.clone()).collect();
        futures_util::future::join_all(chosen.iter().map(|id| self.start(id))).await;
    }

    fn change(&self, id: &str, change: impl FnOnce(&mut ToolServer)) -> Result<(), String> {
        self.store.update(|config| {
            change(config.tools.iter_mut().find(|s| s.id == id).ok_or("This tool is not here any more")?);
            Ok(())
        })
    }

    /// One tool of a server: shown to models or not, used without asking or not.
    pub fn set(&self, id: &str, tool: &str, on: bool, allowed: bool) -> Result<(), String> {
        let looks = self.one(id).tools.lock().unwrap().iter().find(|t| t.name == tool).map(mark);
        self.change(id, |s| {
            s.off.retain(|t| t != tool);
            if !on {
                s.off.push(tool.into());
            }
            match looks {
                Some(looks) if allowed => drop(s.allowed.insert(tool.into(), looks)),
                _ => drop(s.allowed.remove(tool)),
            }
        })
    }

    fn log(&self, id: &str) -> PathBuf {
        self.dir.join(format!("{id}.log"))
    }

    fn say(&self, one: &One, state: &str, problem: &str) {
        *one.status.lock().unwrap() = Status { state: state.into(), problem: problem.into(), ..Default::default() };
    }

    /// Starts a server if it does not run, and reads what it can do.
    pub async fn start(&self, id: &str) -> Result<(), String> {
        let one = self.one(id);
        let mut stops = one.stops.subscribe();
        let mut live = one.live.lock().await;
        if live.as_ref().is_some_and(|l| !l.client.is_closed()) {
            return Ok(());
        }
        live.take();
        let server = self.server(id)?;
        if !server.on {
            return Err(format!("{} is turned off", server.name));
        }
        let missing = tool_specs::missing(&server);
        if !missing.is_empty() {
            return Err(format!("Fill in “{}” in the settings of {} first, on the page Tools", missing.join("” and “"), server.name));
        }
        self.say(&one, "starting", "");
        let started = async {
            let started = if server.url.is_empty() { self.run_program(&server, &one).await? } else { self.reach(&server).await? };
            let listed = tokio::time::timeout(START, started.client.list_all_tools_with_max_pages(20)).await;
            let listed = listed.map_err(|_| "It did not say what it can do".to_string())?.map_err(|e| format!("It did not say what it can do: {e}"))?;
            Ok::<_, String>((started, listed.items))
        };
        let started = tokio::select! {
            // What was started so far ends with the dropped future.
            _ = stops.changed() => {
                self.say(&one, "", "");
                return Err(format!("{} was stopped", server.name));
            }
            started = started => started,
        };
        match started {
            Ok((started, tools)) => {
                info!("Tools of {id}: {}", tools.len());
                *one.tools.lock().unwrap() = tools;
                *live = Some(started);
                self.say(&one, "ready", "");
                Ok(())
            }
            Err(problem) if problem == SIGN_IN => {
                self.say(&one, "sign_in", "");
                Err(format!("Sign in to {} first, on the page Tools", server.name))
            }
            Err(problem) => {
                warn!("Tool {id} did not start");
                self.say(&one, "failed", &problem);
                Err(problem)
            }
        }
    }

    pub async fn stop(&self, id: &str) {
        let one = self.one(id);
        one.stops.send_modify(|n| *n += 1);
        if let Some(live) = one.live.lock().await.take() {
            let _ = tokio::time::timeout(Duration::from_secs(3), live.client.cancel()).await;
        }
        self.say(&one, "", "");
    }

    /// The Hub is closing: at once.
    pub fn end(&self) {
        for one in self.running.lock().unwrap().values() {
            if let Ok(mut live) = one.live.try_lock() {
                live.take();
            }
        }
    }

    /// Our own `uv` or Node, downloaded when the first tool needs it.
    async fn runtime(&self, name: &str, one: &One) -> Result<PathBuf, String> {
        let (version, package, program) = match name {
            "uv" => (UV, build(&UV_BUILDS, format!("https://github.com/astral-sh/uv/releases/download/{UV}"))?, "uv"),
            _ => (NODE, build(&NODE_BUILDS, format!("https://nodejs.org/dist/v{NODE}"))?, "node"),
        };
        let dir = self.dir.join(format!("{name}-{version}"));
        let _one_at_a_time = self.runtimes.lock().await;
        if let Some(found) = engine::find_program(&dir, program) {
            return Ok(found);
        }
        *one.status.lock().unwrap() = Status { state: "downloading".into(), size: package.size, ..Default::default() };
        let cancel = Arc::new(AtomicBool::new(false));
        let title = if name == "uv" { "uv, which runs tools made with Python" } else { "Node.js, which runs tools made with JavaScript" };
        let get = self.history.begin(What { name: title.into(), key: format!("tools/{name}"), kind: "tool", from: &package.url, folder: Some(&dir), size: package.size, cancel: Some(cancel.clone()) });
        let seen = |got| {
            one.status.lock().unwrap().got = got;
            get.seen(got);
        };
        let result = engine::install(&engine::client(), std::slice::from_ref(&package), &dir, program, &cancel, seen).await;
        get.end(&result);
        result
    }

    /// The program and its first arguments, with our own copies in place of `uvx`, `npx` and the like.
    async fn resolve(&self, server: &ToolServer, one: &One) -> Result<(PathBuf, Vec<String>, Option<PathBuf>), String> {
        let Some(kind) = runtime(&server.program) else { return Ok((server.program.clone().into(), server.args.clone(), None)) };
        let own = self.runtime(kind, one).await?;
        let folder = own.parent().map(Path::to_path_buf);
        let asked = server.program.to_lowercase();
        let first = if asked.starts_with("uvx") {
            vec!["tool".into(), "run".into()]
        } else if asked.starts_with("npx") {
            vec![npx(&own)?]
        } else {
            vec![]
        };
        Ok((own, [first, server.args.clone()].concat(), folder))
    }

    /// A program of our own run by our `uv`, spoken to over its input and output. Not a tool of a model.
    pub async fn with_uv(&self, args: &[&str], name: &str) -> Result<Process, String> {
        let program = self.runtime("uv", &One::default()).await?;
        let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
        let log = self.log(name);
        let _ = std::fs::remove_file(&log);
        self.spawn(self.command(&program, &args, program.parent(), &log)?, name)
    }

    /// How many packages are there: `uv` and `npx` do not say what they download.
    fn packages(&self) -> usize {
        ["uv-cache/archive-v0", "npm-cache/_npx"].iter().filter_map(|f| std::fs::read_dir(self.dir.join(f)).ok()).map(Iterator::count).sum()
    }

    /// None when exactly this has run before: then nothing is downloaded.
    pub fn first(&self, name: &str, title: &str, kind: &str, args: &[String]) -> Option<First> {
        let mut what = args.join("\n");
        // The head of a script names the libraries it needs.
        for script in args.iter().filter(|a| a.ends_with(".py")) {
            what += &std::fs::read_to_string(script).unwrap_or_default().lines().take_while(|l| l.starts_with('#')).collect::<String>();
        }
        let mark = self.dir.join("ran").join(name);
        let what = engine::sha256(what.as_bytes());
        if std::fs::read_to_string(&mark).is_ok_and(|before| before == what) {
            return None;
        }
        let get = self.history.libraries(title, kind);
        Some(First { get, mark, what, had: self.packages() })
    }

    pub fn ran(&self, first: First, result: &Result<(), String>) {
        if result.is_ok() {
            let _ = std::fs::create_dir_all(self.dir.join("ran")).and_then(|_| std::fs::write(&first.mark, &first.what));
            if self.packages() == first.had {
                return first.get.forget();
            }
        }
        first.get.end(result);
    }

    pub fn log_end(&self, name: &str) -> String {
        tail(&self.log(name))
    }

    fn command(&self, program: &Path, args: &[String], path: Option<&Path>, log: &Path) -> Result<tokio::process::Command, String> {
        std::fs::create_dir_all(&self.dir).map_err(|e| e.to_string())?;
        let mut command = std::process::Command::new(program);
        command.args(args).env_clear().envs(std::env::vars_os().filter(|(k, _)| PASSED_ON.iter().any(|p| k.to_string_lossy().eq_ignore_ascii_case(p))));
        // Everything our copies download stays in our folder.
        for (name, folder) in [("UV_CACHE_DIR", "uv-cache"), ("UV_PYTHON_INSTALL_DIR", "python"), ("UV_TOOL_DIR", "uv-tools"), ("npm_config_cache", "npm-cache")] {
            command.env(name, self.dir.join(folder));
        }
        command.env("UV_PYTHON_PREFERENCE", "only-managed").env("UV_NO_CONFIG", "1").env("npm_config_update_notifier", "false").env("npm_config_fund", "false").env("PYTHONUTF8", "1");
        if let Some(first) = path {
            let old = std::env::var_os("PATH").unwrap_or_default();
            let all = std::iter::once(first.to_path_buf()).chain(std::env::split_paths(&old));
            command.env("PATH", std::env::join_paths(all).map_err(|e| e.to_string())?);
        }
        let log = std::fs::OpenOptions::new().create(true).append(true).open(log).map_err(|e| e.to_string())?;
        command.current_dir(&self.dir).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(log);
        #[cfg(windows)]
        std::os::windows::process::CommandExt::creation_flags(&mut command, windows_sys::Win32::System::Threading::CREATE_NO_WINDOW);
        #[cfg(unix)]
        std::os::unix::process::CommandExt::process_group(&mut command, 0);
        let mut command = tokio::process::Command::from(command);
        command.kill_on_drop(true);
        Ok(command)
    }

    fn spawn(&self, mut command: tokio::process::Command, name: &str) -> Result<Process, String> {
        let failed = |e: std::io::Error| match e.kind() {
            std::io::ErrorKind::NotFound => format!("There is no program {name} on this computer"),
            _ => format!("{name} did not start: {e}"),
        };
        #[cfg(windows)]
        let job = engine::job::Job::new().map_err(failed)?;
        let child = command.spawn().map_err(failed)?;
        #[cfg(windows)]
        if let Some(handle) = child.raw_handle() {
            job.hold_handle(handle).map_err(failed)?;
        }
        Ok(Process {
            child,
            #[cfg(windows)]
            job: Arc::new(job),
        })
    }

    /// Only downloads what the tool needs.
    async fn fetch(&self, server: &ToolServer, program: &Path, path: Option<&Path>, log: &Path, fetch: Vec<String>) -> Result<(), String> {
        let first = if server.program.to_lowercase().starts_with("npx") { vec![npx(program)?] } else { vec![] };
        let mut process = self.spawn(self.command(program, &[first, fetch].concat(), path, log)?, &server.program)?;
        drop(process.child.stdin.take());
        // A full pipe would stop it.
        let mut out = process.child.stdout.take().ok_or("no output")?;
        let ended = tokio::time::timeout(FETCH, async {
            let _ = tokio::io::copy(&mut out, &mut tokio::io::sink()).await;
            process.child.wait().await
        });
        let ended = ended.await.map_err(|_| "The download took too long. Try again: it goes on where it stopped.")?;
        if !ended.is_ok_and(|s| s.success()) {
            return Err(format!("What it needs could not be downloaded.\n{}", tail(log)));
        }
        Ok(())
    }

    async fn run_program(&self, server: &ToolServer, one: &One) -> Result<Live, String> {
        let log = self.log(&server.id);
        let _ = std::fs::remove_file(&log);
        let (program, args, path) = self.resolve(server, one).await?;
        if let Some(fetch) = fetch_only(server) {
            *one.status.lock().unwrap() = Status { state: "downloading".into(), ..Default::default() };
            let first = self.first(&server.id, &server.name, "tool", &fetch);
            let result = self.fetch(server, &program, path.as_deref(), &log, fetch).await;
            if let Some(first) = first {
                self.ran(first, &result);
            }
            result?;
            self.say(one, "starting", "");
        }
        let mut args = args;
        // Ours are written anew each time, so they are those of this version.
        for arg in args.iter_mut() {
            let Some(name) = arg.strip_prefix(OURS).map(str::to_string) else { continue };
            for (file, text) in SCRIPTS.iter().filter(|(file, _)| *file == name || *file == "tool_server.py") {
                std::fs::write(self.dir.join(file), text).map_err(|e| e.to_string())?;
            }
            *arg = self.dir.join(name).to_string_lossy().into_owned();
        }
        let mut secrets = Vec::new();
        for name in &server.secrets {
            let value = self.store.vault().get(&secret_id(&server.id, name)).ok_or("Its key is missing. Write it again in its settings, or remove it and add it again.")?;
            args.iter_mut().for_each(|a| *a = a.replace(&format!("{{{name}}}"), &value));
            secrets.push((name, value));
        }
        let mut command = self.command(&program, &args, path.as_deref(), &log)?;
        command.envs(&server.settings).envs(secrets);
        let mut process = self.spawn(command, &server.program)?;
        let (Some(output), Some(input)) = (process.child.stdout.take(), process.child.stdin.take()) else { return Err("It cannot be spoken to".into()) };
        match tokio::time::timeout(START, who().serve_with_lifecycle((output, input), lifecycle())).await {
            Ok(Ok(client)) => Ok(Live { client, _process: Some(process) }),
            Ok(Err(error)) => Err(format!("It ended or answered with something else.\n{}", [tail(&log), short(&error.to_string())].iter().find(|t| !t.is_empty()).unwrap())),
            // It connects to whatever listens there, and waits for an answer the other add-on never gives.
            Err(_) if server.ready == "blender" => Err("Blender did not answer it. This tool needs the add-on “MCP for Blender”; the official add-on of Blender Lab uses the same port and does not understand it. Turn on the right add-on in Blender, or remove this tool and add the official one with “Add your own”.".into()),
            Err(_) => Err(format!("It did not answer in {} seconds.\n{}", START.as_secs(), tail(&log))),
        }
    }

    fn web_client() -> Result<reqwest::Client, String> {
        // No redirects: one could carry a key to another host.
        reqwest::Client::builder().redirect(reqwest::redirect::Policy::none()).connect_timeout(Duration::from_secs(20)).build().map_err(|e| e.to_string())
    }

    async fn manager(&self, server: &ToolServer) -> Result<AuthorizationManager, String> {
        let at_home = url::Url::parse(&server.url).is_ok_and(|u| host_kind(&u) != HostKind::Public);
        let made = if at_home { AuthorizationManager::new_allowing_private_addresses(server.url.as_str()).await } else { AuthorizationManager::new(server.url.as_str()).await };
        let mut manager = made.map_err(|e| e.to_string())?;
        manager.set_credential_store(self.kept(&server.id));
        Ok(manager)
    }

    async fn reach(&self, server: &ToolServer) -> Result<Live, String> {
        let mut config = StreamableHttpClientTransportConfig::with_uri(server.url.as_str());
        let mut headers = HashMap::new();
        // The client of a sign-in is not a header.
        let own = |name: &str| name != "client_id" && name != "client_secret";
        let secrets = server.secrets.iter().filter(|n| own(n)).filter_map(|n| Some((n.clone(), self.store.vault().get(&secret_id(&server.id, n))?)));
        for (name, value) in server.settings.iter().filter(|(n, _)| own(n)).map(|(n, v)| (n.clone(), v.clone())).chain(secrets) {
            let name = reqwest::header::HeaderName::try_from(name).map_err(|_| "A header has a name that is not valid")?;
            let mut value = reqwest::header::HeaderValue::try_from(value).map_err(|_| "A header has a value that is not valid")?;
            value.set_sensitive(true);
            headers.insert(name, value);
        }
        config.custom_headers = headers;
        let client = Self::web_client()?;
        let connected = if self.kept(&server.id).read().is_some() {
            let mut manager = self.manager(server).await?;
            manager.initialize_from_store().await.map_err(|_| SIGN_IN)?;
            let transport = StreamableHttpClientTransport::with_client(AuthClient::new(client, manager), config);
            tokio::time::timeout(START, who().serve_with_lifecycle(transport, lifecycle())).await
        } else {
            let transport = StreamableHttpClientTransport::with_client(client, config);
            tokio::time::timeout(START, who().serve_with_lifecycle(transport, lifecycle())).await
        };
        match connected {
            Ok(Ok(client)) => Ok(Live { client, _process: None }),
            Ok(Err(error)) if wants_sign_in(&error) => Err(SIGN_IN.into()),
            Ok(Err(error)) => Err(format!("{} did not answer as it should: {}", host(&server.url), short(&error.to_string()))),
            Err(_) => Err(format!("{} did not answer", host(&server.url))),
        }
    }

    /// The user signs in in their own browser. `open` gets the address of the page.
    pub async fn sign_in(&self, id: &str, open: impl FnOnce(&str) -> Result<(), String>, wait: Duration) -> Result<(), String> {
        let server = self.server(id)?;
        self.stop(id).await;
        let failed = |e: AuthError| format!("The sign-in did not work: {}", short(&e.to_string()));
        let mut back = crate::signin::Back::open().await?;
        let mut request = AuthorizationRequest::new(back.address.clone()).with_client_name("Omni AI Hub").with_application_type("native").with_initial_scope_selection();
        if let Some(client) = server.settings.get("client_id") {
            request = request.with_preregistered_client(client.clone());
            if let Some(secret) = self.store.vault().get(&secret_id(id, "client_secret")) {
                request = request.with_client_secret(secret);
            }
        }
        if let Some(offer) = server.offer.as_ref().filter(|o| !o.scopes.is_empty()) {
            request = request.with_scopes(offer.scopes.clone());
        }
        let mut state = OAuthState::Unauthorized(self.manager(&server).await?);
        state.start_authorization(request).await.map_err(failed)?;
        let page = state.get_authorization_url().await.map_err(failed)?;
        let url = url::Url::parse(&page).map_err(|_| "The server gave a page that is not valid")?;
        if url.scheme() != "https" && host_kind(&url) == HostKind::Public {
            return Err("The server gave a page that is not safe, so it was not opened".into());
        }
        open(url.as_str())?;
        let answer = back.wait(wait).await?;
        state.handle_callback_url(&answer).await.map_err(failed)?;
        self.start(id).await
    }

    pub fn call_stop(&self, call: u32) {
        if let Some(stop) = self.calls.lock().unwrap().remove(&call) {
            let _ = stop.send(());
        }
    }

    /// The tools of a server that are on, as it listed them last.
    pub fn known(&self, id: &str) -> Vec<Tool> {
        let off = self.server(id).map(|s| s.off).unwrap_or_default();
        self.one(id).tools.lock().unwrap().iter().filter(|t| !off.iter().any(|o| *o == t.name)).cloned().collect()
    }

    /// Uses a tool, if the user allows it.
    pub async fn call(&self, call: u32, id: &str, tool: &str, input: Value, allow: Allow) -> Result<Said, String> {
        self.start(id).await?;
        let server = self.server(id)?;
        let Some(found) = self.known(id).into_iter().find(|t| t.name == tool) else { return Err(format!("{} has no tool {tool}", server.name)) };
        let before = server.allowed.get(tool);
        let looks = mark(&found);
        match allow {
            Allow::Ask if before != Some(&looks) => return Ok(Said { ask: true, changed: before.is_some(), ..Default::default() }),
            Allow::Always => self.set(id, tool, true, true)?,
            _ => {}
        }
        let (stop, stopped) = tokio::sync::oneshot::channel();
        self.calls.lock().unwrap().insert(call, stop);
        info!("Tool used: {id}, {tool}");
        let said = tokio::select! {
            said = self.run(id, tool, input) => said,
            _ = stopped => Err("Stopped".into()),
        };
        self.calls.lock().unwrap().remove(&call);
        said
    }

    /// Uses a tool the user has said yes to.
    pub async fn run(&self, id: &str, tool: &str, input: Value) -> Result<Said, String> {
        let one = self.one(id);
        let mut params = CallToolRequestParams::new(tool.to_string());
        params.arguments = match input {
            Value::Object(map) => Some(map),
            Value::Null => None,
            _ => return Err("The input of a tool must be an object".into()),
        };
        let peer = {
            let live = one.live.lock().await;
            live.as_ref().ok_or("It is not running")?.client.peer().clone()
        };
        let answer = tokio::time::timeout(CALL, peer.call_tool(params)).await.map_err(|_| "It took too long".to_string())?.map_err(|e| short(&e.to_string()))?;
        let mut said = Said { failed: answer.is_error == Some(true), ..Default::default() };
        let mut texts = Vec::new();
        for block in answer.content {
            match block {
                ContentBlock::Text(t) => texts.push(t.text),
                ContentBlock::Image(i) if said.pictures.len() < MAX_PICTURES && i.mime_type.starts_with("image/") && !i.mime_type.contains("svg") => said.pictures.push(format!("data:{};base64,{}", i.mime_type, i.data)),
                ContentBlock::Resource(r) => match r.resource {
                    ResourceContents::TextResourceContents { uri, text, .. } => texts.push(format!("{uri}\n{text}")),
                    ResourceContents::BlobResourceContents { uri, .. } => texts.push(format!("[a file: {uri}]")),
                    _ => {}
                },
                ContentBlock::ResourceLink(r) => texts.push(format!("[{}: {}]", r.name, r.uri)),
                _ => texts.push("[something this chat cannot show]".into()),
            }
        }
        if texts.iter().all(|t| t.is_empty()) {
            texts.extend(answer.structured_content.map(|v| v.to_string()));
        }
        said.text = texts.join("\n\n");
        if said.text.len() > MAX_TEXT {
            let end = (0..=MAX_TEXT).rev().find(|i| said.text.is_char_boundary(*i)).unwrap_or(0);
            said.text.truncate(end);
            said.text += "\n[cut: it was longer]";
        }
        if !said.failed {
            said.sources = crate::sources::read(&said.text);
        }
        Ok(said)
    }

    /// The official list. It is not checked for safety by anyone, so the window says so.
    pub async fn search(&self, words: &str) -> Result<Vec<Offer>, String> {
        let problem = "The list of the MCP project did not answer. Try again later.";
        let client = Self::web_client()?;
        let answer = client.get(REGISTRY).query(&[("search", words), ("limit", "40"), ("version", "latest")]).timeout(Duration::from_secs(20)).send().await.map_err(|_| problem)?;
        if !answer.status().is_success() {
            return Err(problem.into());
        }
        let bytes = crate::upstream::read_limited(answer, 4 * 1024 * 1024).await.map_err(|_| problem)?;
        let data: Value = serde_json::from_slice(&bytes).map_err(|_| problem)?;
        Ok(data["servers"].as_array().into_iter().flatten().filter_map(tool_specs::from_registry).collect())
    }
}

const SIGN_IN: &str = "sign-in";

fn wants_sign_in(error: &ClientInitializeError) -> bool {
    error.auth_challenge().is_some() || error.to_string().contains("401")
}

fn host(url: &str) -> String {
    url::Url::parse(url).ok().and_then(|u| u.host_str().map(String::from)).unwrap_or_default()
}

fn short(text: &str) -> String {
    text.chars().take(400).collect()
}

/// npm's own script: `npx.cmd` would need a shell, where an argument could become a command.
fn npx(node: &Path) -> Result<String, String> {
    let home = node.parent().ok_or("Node is missing")?;
    let places = [home.join("node_modules/npm/bin/npx-cli.js"), home.join("../lib/node_modules/npm/bin/npx-cli.js")];
    places.into_iter().find(|p| p.is_file()).map(|p| p.to_string_lossy().into_owned()).ok_or_else(|| "npm is missing from Node".into())
}
