//! ComfyUI as a maker of pictures: the user's own copy, installed or portable. The Hub finds it,
//! starts it without a window when it does not run, and speaks with it over HTTP.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use base64::Engine;
use serde::Serialize;
use serde_json::{json, Value};

use crate::comfy_flows::{self, Saved};
use crate::comfy_get::{self, Downloads};
use crate::comfy_recipes::{self as recipes, Files, Wish};
use crate::config::{host_kind, HostKind, Provider};
use crate::downloads::History;
use crate::engine::Running;
use crate::machine;
use crate::store::Store;
use crate::upstream::{read_limited, Failover, OfferedModel, UpstreamError};
use crate::{info, warn};

pub const PRESET: &str = "comfyui";
/// A big workflow on a slow card.
const LONGEST: Duration = Duration::from_secs(60 * 60);
/// The first start reads many files.
const START: Duration = Duration::from_secs(180);
const SOON: Duration = Duration::from_secs(20);
const MAX_PICTURE: usize = 100 * 1024 * 1024;
pub const OWN: &str = "workflow/";

/// One copy of ComfyUI on this computer.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Copy {
    /// "portable", "desktop", "old_desktop" (before 2026) or "folder" (made by hand).
    pub kind: &'static str,
    /// The folder the user would name.
    pub folder: PathBuf,
    #[serde(skip)]
    python: PathBuf,
    #[serde(skip)]
    main: PathBuf,
    #[serde(skip)]
    args: Vec<String>,
}

impl Copy {
    /// Where new models go: with Comfy Desktop the place all its copies share.
    pub fn models(&self) -> PathBuf {
        if self.kind == "old_desktop" {
            return self.folder.join("models");
        }
        let shared = self.folder.parent().and_then(Path::parent).map(|p| p.join("ComfyUI-Shared/models")).filter(|p| self.kind == "desktop" && p.is_dir());
        shared.unwrap_or_else(|| self.main.with_file_name("models"))
    }

    /// What is on the disk, whether it runs or not.
    fn files(&self) -> Files {
        crate::comfy_disk::files(&self.model_folders(), &self.settings())
    }

    fn model_folders(&self) -> [PathBuf; 2] {
        [self.models(), self.main.with_file_name("models")]
    }

    /// Where it puts what it makes, and what the Hub gave it. The user's own pictures in `input` are not in it.
    fn made(&self) -> Vec<PathBuf> {
        let mut homes: Vec<PathBuf> = [self.models(), self.main.clone()].iter().filter_map(|p| p.parent().map(Path::to_path_buf)).collect();
        homes.dedup();
        homes.iter().flat_map(|h| ["output", "temp", "input/omni-ai-hub"].map(|d| h.join(d))).collect()
    }

    fn settings(&self) -> Vec<PathBuf> {
        let mut settings = vec![self.main.with_file_name("extra_model_paths.yaml")];
        settings.extend(self.args.iter().skip_while(|a| *a != "--extra-model-paths-config").nth(1).map(PathBuf::from));
        settings
    }

    /// Where its own window saves workflows.
    fn flows(&self) -> PathBuf {
        let home = if self.kind == "old_desktop" { self.folder.clone() } else { self.main.parent().unwrap_or(&self.folder).to_path_buf() };
        home.join("user/default/workflows")
    }

    /// "0.43.0", from the file ComfyUI writes it in.
    fn version(&self) -> String {
        let text = std::fs::read_to_string(self.main.with_file_name("comfyui_version.py")).unwrap_or_default();
        text.lines().find_map(|l| l.strip_prefix("__version__")).and_then(|l| l.split('"').nth(1)).unwrap_or_default().to_string()
    }

    /// The folders of its add-ons.
    fn add_ons(&self) -> Vec<String> {
        let home = if self.kind == "old_desktop" { self.folder.clone() } else { self.main.parent().unwrap_or(&self.folder).to_path_buf() };
        std::fs::read_dir(home.join("custom_nodes")).into_iter().flatten().flatten().filter(|e| e.path().is_dir()).map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| !n.ends_with(".disabled") && n != "__pycache__").collect()
    }

    fn saved(&self) -> Vec<Saved> {
        comfy_flows::saved(&self.flows(), &crate::comfy_disk::names(&self.model_folders(), &self.settings()))
    }
}

fn python_in(dir: &Path) -> Option<PathBuf> {
    ["Scripts/python.exe", "bin/python3", "bin/python", "python.exe"].iter().map(|p| dir.join(p)).find(|p| p.is_file())
}

/// The first Comfy Desktop: the program in one place, the user's files in another (`folder`).
/// https://github.com/Comfy-Org/desktop
fn old_desktop(folder: &Path, program: &Path, data: &Path) -> Option<Copy> {
    let main = program.join("main.py");
    let python = python_in(&folder.join(".venv")).filter(|_| main.is_file() && folder.join("models").is_dir())?;
    let text = |p: PathBuf| p.to_string_lossy().into_owned();
    let mut args = vec!["--base-directory".into(), text(folder.into())];
    for (name, path) in [("--front-end-root", program.join("web_custom_versions/desktop_app")), ("--extra-model-paths-config", data.join("extra_models_config.yaml"))] {
        if path.exists() {
            args.extend([name.into(), text(path)]);
        }
    }
    Some(Copy { kind: "old_desktop", folder: folder.into(), python, main, args })
}

/// Where the first Comfy Desktop keeps its program and its settings.
fn old_places() -> Option<(PathBuf, PathBuf)> {
    let program = if cfg!(windows) { PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("Programs/ComfyUI/resources/ComfyUI") } else { "/Applications/ComfyUI.app/Contents/Resources/ComfyUI".into() };
    Some((program, desktop_data()?.with_file_name("ComfyUI")))
}

fn find_old(program: &Path, data: &Path) -> Option<Copy> {
    let settings: Value = serde_json::from_slice(&std::fs::read(data.join("config.json")).ok()?).ok()?;
    old_desktop(Path::new(settings["basePath"].as_str()?), program, data)
}

/// Is there a ComfyUI in this folder? Its inner folder may be named too.
pub fn recognise(folder: &Path) -> Option<Copy> {
    let is_comfy = |dir: &Path| dir.join("main.py").is_file() && dir.join("comfy").is_dir() && dir.join("nodes.py").is_file();
    let text = |p: PathBuf| p.to_string_lossy().into_owned();
    // Someone may have shown the folder inside.
    let outer = if is_comfy(folder) && !folder.join("ComfyUI/main.py").is_file() { folder.parent().filter(|p| p.join("ComfyUI").join("main.py").is_file()) } else { None };
    for root in [Some(folder), outer].into_iter().flatten() {
        let inner = root.join("ComfyUI");
        if !is_comfy(&inner) {
            continue;
        }
        let main = inner.join("main.py");
        // The spelling is theirs.
        let embedded = root.join("python_embeded/python.exe");
        if embedded.is_file() {
            return Some(Copy { kind: "portable", folder: root.into(), python: embedded, main, args: vec!["--windows-standalone-build".into()] });
        }
        if root.join("standalone-env").is_dir() {
            let python = python_in(&inner.join(".venv")).or_else(|| python_in(&root.join("standalone-env")))?;
            // Comfy Desktop keeps the models of all its copies in one place.
            let shared = root.parent().and_then(Path::parent).map(|p| p.join("ComfyUI-Shared")).filter(|p| p.is_dir());
            let args = shared.iter().flat_map(|s| ["output", "input"].into_iter().filter(|d| s.join(d).is_dir()).flat_map(|d| [format!("--{d}-directory"), text(s.join(d))])).collect();
            return Some(Copy { kind: "desktop", folder: root.into(), python, main, args });
        }
    }
    if is_comfy(folder) {
        let python = ["venv", ".venv", "env"].iter().find_map(|v| python_in(&folder.join(v)))?;
        return Some(Copy { kind: "folder", folder: folder.into(), python, main: folder.join("main.py"), args: vec![] });
    }
    old_places().and_then(|(program, data)| old_desktop(folder, &program, &data))
}

/// Comfy Desktop's own list of its copies, with the file that tells each where the models are.
fn of_desktop(data: &Path) -> Vec<Copy> {
    let list: Value = std::fs::read(data.join("installations.json")).ok().and_then(|raw| serde_json::from_slice(&raw).ok()).unwrap_or_default();
    list.as_array().into_iter().flatten().filter_map(|entry| {
        let mut copy = recognise(Path::new(entry["installPath"].as_str()?))?;
        let paths = data.join("instance-model-paths").join(format!("{}.yaml", entry["id"].as_str().unwrap_or("-")));
        if paths.is_file() {
            copy.args.extend(["--extra-model-paths-config".into(), paths.to_string_lossy().into_owned()]);
        }
        Some(copy)
    }).collect()
}

fn desktop_data() -> Option<PathBuf> {
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from)?;
    let dir = if cfg!(windows) { PathBuf::from(std::env::var_os("APPDATA")?) } else if cfg!(target_os = "macos") { home.join("Library/Application Support") } else { home.join(".config") };
    Some(dir.join("Comfy Desktop"))
}

/// Those that say themselves where they are: nothing is searched for.
fn installed() -> Vec<Copy> {
    let mut found: Vec<Copy> = desktop_data().map(|d| of_desktop(&d)).unwrap_or_default();
    // Its newer version on Linux.
    if let (true, Some(home)) = (cfg!(target_os = "linux"), std::env::var_os("HOME")) {
        found.extend(of_desktop(&PathBuf::from(home).join(".local/share/comfyui-desktop-2")));
    }
    found.extend(old_places().and_then(|(program, data)| find_old(&program, &data)));
    found
}

/// The places where people keep it. Only names are looked at, nothing is read in depth.
pub fn find_copies() -> Vec<Copy> {
    let mut found = installed();
    let mut places: Vec<PathBuf> = Vec::new();
    if let Some(home) = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from) {
        places.extend(["", "Desktop", "Downloads", "Documents"].map(|d| home.join(d)));
    }
    if cfg!(windows) {
        for letter in 'C'..='Z' {
            places.extend(["", "AI", "Programs"].map(|d| PathBuf::from(format!("{letter}:\\{d}"))));
        }
    }
    for place in places {
        for entry in std::fs::read_dir(place).into_iter().flatten().flatten() {
            if entry.file_name().to_string_lossy().to_lowercase().starts_with("comfyui") {
                // The archive holds one folder with the same name.
                let copy = recognise(&entry.path()).or_else(|| recognise(&entry.path().join("ComfyUI_windows_portable")));
                found.extend(copy.filter(|c| !found.iter().any(|f| f.folder == c.folder)));
            }
        }
    }
    found
}

fn no(message: impl Into<String>, code: &'static str) -> UpstreamError {
    // No picture was made: a backup may try.
    UpstreamError::new(503, message, code, "api_error").failover(Failover::Safe)
}

struct Up {
    process: Running,
    port: u16,
    asked: Instant,
    /// The user works in its window: it is not ended by itself.
    open: bool,
}

pub struct Comfy {
    /// Workflows of the user, and the log.
    dir: PathBuf,
    store: Arc<Store>,
    client: reqwest::Client,
    up: tokio::sync::Mutex<Option<Up>>,
    working: Mutex<u32>,
    pub downloads: Downloads,
}

#[derive(Serialize)]
pub struct View {
    copies: Vec<Copy>,
    /// The one the Hub starts.
    folder: String,
    pub running: bool,
    /// Started by the Hub.
    ours: bool,
    version: String,
    /// What it can make, asked from it or read from the disk.
    models: Vec<OfferedModel>,
    /// Models that lack a file, and which.
    missing: Vec<(String, &'static str)>,
    workflows: Vec<Flow>,
    /// Workflows saved in the window of the chosen copy.
    saved: Vec<Saved>,
    /// Sets of files that can be downloaded.
    sets: Vec<comfy_get::Offer>,
    jobs: Vec<comfy_get::JobView>,
}

/// A workflow the Hub runs as a model.
#[derive(Serialize)]
pub struct Flow {
    name: String,
    kind: &'static str,
}

/// The one the Hub starts and whose folders it knows: the first on this computer. The others are only asked.
pub fn mine(config: &crate::config::Config) -> Option<&Provider> {
    config.providers.iter().find(|p| p.preset == PRESET && p.is_here())
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ModelFile {
    pub name: String,
    pub path: String,
    pub size: u64,
    /// "model", "LoRA", "text encoder" or "VAE".
    pub kind: &'static str,
}

impl ModelFile {
    fn at(kind: &'static str, name: &str, path: &Path) -> ModelFile {
        ModelFile { name: name.into(), path: path.display().to_string(), size: path.metadata().map_or(0, |m| m.len()), kind }
    }
}

type Part = (&'static str, String, PathBuf);

/// The text encoders and VAEs that none of the models that stay needs. `written`: all workflows; what they name is needed too.
fn spare(parts: &[Part], stay: &[&(String, PathBuf)], written: &str) -> Vec<ModelFile> {
    let last = |name: &str| name.rsplit(['/', '\\']).next().unwrap_or(name).to_string();
    let same = |a: &str, b: &str| recipes::same_model(&recipes::id_of(&last(a)), &recipes::id_of(&last(b)));
    // Which set each belongs to. Of one we do not know, nobody can say what it needs: then all stay.
    let mut needed = vec![];
    for (model, _) in stay {
        let mut sets = comfy_get::PACKS.iter().filter(|p| p.files.iter().any(|f| f.folder == "diffusion_models" && same(&f.name, model))).peekable();
        if sets.peek().is_none() {
            return vec![];
        }
        needed.extend(sets.flat_map(|p| &p.files).map(|f| f.name.as_str()));
    }
    let known = |name: &str| stay.is_empty() || comfy_get::PACKS.iter().flat_map(|p| &p.files).any(|f| same(&f.name, name));
    parts.iter().filter(|(_, name, _)| known(name) && !needed.iter().any(|n| same(n, name)) && !written.contains(&last(name))).map(|(kind, name, path)| ModelFile::at(kind, name, path)).collect()
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct ModelFiles {
    pub files: Vec<ModelFile>,
    /// Other models that can use its LoRAs: then they stay.
    pub shared: Vec<String>,
    /// Workflows of the user that need the model.
    pub workflows: Vec<String>,
}

/// The files of a model, both halves of a big Wan, and the LoRAs, the text encoder and the VAE nothing else can use.
fn goes_with(model: &str, whole: &[(String, PathBuf)], parts: &[Part], written: &str, loras: &[crate::comfy_loras::Lora], flows: &[(String, String)]) -> ModelFiles {
    let id = |name: &str| recipes::id_of(name);
    let other_half = model.replace("high_noise", "low_noise");
    let (its, others): (Vec<_>, Vec<_>) = whole.iter().partition(|(name, _)| id(name) == model || id(name) == other_half);
    let mut files: Vec<ModelFile> = its.iter().map(|(name, path)| ModelFile::at("model", name, path)).collect();
    let last = |name: &str| name.rsplit(['/', '\\']).next().unwrap_or(name).to_string();
    let workflows = flows.iter().filter(|(text, _)| its.iter().any(|(name, _)| text.contains(&last(name)))).map(|(_, name)| name.clone()).collect();
    let mut shared = vec![];
    if let Some(base) = crate::comfy_loras::surely(model).filter(|_| !files.is_empty()) {
        let fit: Vec<_> = loras.iter().filter(|l| l.base == base).filter_map(|l| Some(ModelFile::at("LoRA", &l.file, l.path.as_deref()?))).collect();
        shared = others.iter().map(|(name, _)| id(name)).filter(|m| crate::comfy_loras::base_of(m) == base).collect();
        shared.dedup();
        if fit.is_empty() {
            shared.clear();
        } else if shared.is_empty() {
            files.extend(fit);
        }
    }
    if !files.is_empty() {
        files.extend(spare(parts, &others, written));
    }
    ModelFiles { files, shared, workflows }
}

pub fn is_mine(config: &crate::config::Config, provider: &Provider) -> bool {
    mine(config).map_or_else(|| provider.is_here(), |p| p.id == provider.id)
}

fn base(provider: &Provider) -> &str {
    provider.base_url.trim_end_matches('/').trim_end_matches("/v1").trim_end_matches('/')
}

/// Does anything listen there? On this computer Windows lets one wait two seconds for a "no".
async fn listens(base: &str) -> bool {
    let Ok(url) = url::Url::parse(base) else { return false };
    if host_kind(&url) != HostKind::Loopback {
        return true;
    }
    let port = url.port_or_known_default().unwrap_or(8188);
    let knock = |host: &'static str| async move { tokio::time::timeout(Duration::from_millis(250), tokio::net::TcpStream::connect((host, port))).await.is_ok_and(|r| r.is_ok()) };
    let (four, six) = tokio::join!(knock("127.0.0.1"), knock("::1"));
    four || six
}

async fn get(client: &reqwest::Client, url: String) -> Option<Value> {
    let answer = client.get(url).timeout(SOON).send().await.ok().filter(|r| r.status().is_success())?;
    serde_json::from_slice(&read_limited(answer, 64 * 1024 * 1024).await.ok()?).ok()
}

async fn files(client: &reqwest::Client, base: &str) -> Option<Files> {
    if !listens(base).await {
        return None;
    }
    let folder = |name: &'static str| async move {
        let list = get(client, format!("{base}/models/{name}")).await?;
        Some(list.as_array()?.iter().filter_map(|f| f.as_str().map(String::from)).collect::<Vec<_>>())
    };
    let (checkpoints, diffusion, encoders, vaes, loras) = tokio::join!(folder("checkpoints"), folder("diffusion_models"), folder("text_encoders"), folder("vae"), folder("loras"));
    Some(Files { checkpoints: checkpoints?, diffusion: diffusion.unwrap_or_default(), encoders: encoders.unwrap_or_default(), vaes: vaes.unwrap_or_default(), loras: loras.unwrap_or_default() })
}

/// What a running ComfyUI can make pictures with.
pub async fn list_models(client: &reqwest::Client, provider: &Provider) -> Result<Vec<OfferedModel>, UpstreamError> {
    let files = files(client, base(provider)).await.ok_or_else(|| no("ComfyUI does not answer. Start it, or show the Hub its folder.", "provider_unreachable"))?;
    Ok(offered(&files))
}

fn offered(files: &Files) -> Vec<OfferedModel> {
    recipes::offered(files).0.into_iter().map(|id| offer(id, false)).chain(recipes::films(files).into_iter().map(|id| offer(id, true))).collect()
}

pub fn offer(id: String, video: bool) -> OfferedModel {
    OfferedModel { id, free: false, services: vec![if video { "video" } else { "images" }.into()], price: None, recommended: true, released: String::new(), privacy: String::new() }
}

/// Takes a job back when nobody waits for it any more.
struct Job {
    client: reqwest::Client,
    base: String,
    id: String,
    done: bool,
}

impl Drop for Job {
    fn drop(&mut self) {
        if self.done {
            return;
        }
        let (client, base, id) = (self.client.clone(), self.base.clone(), std::mem::take(&mut self.id));
        if let Ok(runtime) = tokio::runtime::Handle::try_current() {
            runtime.spawn(async move {
                let _ = client.post(format!("{base}/queue")).json(&json!({"delete": [id]})).timeout(SOON).send().await;
                let _ = client.post(format!("{base}/interrupt")).json(&json!({"prompt_id": id})).timeout(SOON).send().await;
            });
        }
    }
}

struct Working<'a>(&'a Comfy, u32);
impl Drop for Working<'_> {
    fn drop(&mut self) {
        *self.0.working.lock().unwrap() -= self.1;
    }
}

impl Comfy {
    pub fn new(dir: PathBuf, store: Arc<Store>, history: History) -> Comfy {
        let client = reqwest::Client::builder().redirect(reqwest::redirect::Policy::none()).no_proxy().connect_timeout(Duration::from_secs(3)).build().expect("http client");
        Comfy { dir, store, client, up: Default::default(), working: Default::default(), downloads: Downloads::new(history) }
    }

    fn workflows(&self) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(self.dir.join("workflows")).into_iter().flatten().flatten()
            .filter_map(|e| e.path().file_name()?.to_string_lossy().strip_suffix(".json").map(String::from)).collect();
        names.sort_by_key(|n| n.to_lowercase());
        names
    }

    /// The user's own workflows, as models.
    pub fn own_models(&self) -> Vec<OfferedModel> {
        self.flows().into_iter().map(|f| offer(format!("{OWN}{}", f.name), f.kind == "video")).collect()
    }

    /// Another ComfyUI may lack what a workflow needs: there the user turns them on.
    pub fn own_models_for(&self, provider: &Provider) -> Vec<OfferedModel> {
        let mine = self.is_mine(provider);
        self.own_models().into_iter().map(|m| OfferedModel { recommended: mine, ..m }).collect()
    }

    pub fn is_mine(&self, provider: &Provider) -> bool {
        is_mine(&self.store.config(), provider)
    }

    fn read_workflow(&self, name: &str) -> Result<Value, String> {
        let text = std::fs::read(self.dir.join("workflows").join(format!("{name}.json"))).map_err(|e| e.to_string())?;
        Ok(serde_json::from_slice(&text).unwrap_or_default())
    }

    fn flows(&self) -> Vec<Flow> {
        self.workflows().into_iter().map(|name| Flow { kind: comfy_flows::kind(&self.read_workflow(&name).unwrap_or_default()), name }).collect()
    }

    fn packages(copy: &Copy) -> Vec<PathBuf> {
        let mut all = crate::comfy_ready::packages(&copy.python);
        // A copy of Comfy Desktop may have them only in the Python its own one was made from.
        all.extend(python_in(&copy.folder.join("standalone-env")).iter().flat_map(|p| crate::comfy_ready::packages(p)));
        all
    }

    /// The workflows that come with ComfyUI and can be set up here.
    pub async fn ready_ones(&self) -> Vec<crate::comfy_ready::Ready> {
        let Some(copy) = self.chosen().await else { return vec![] };
        let have = self.workflows();
        tokio::task::spawn_blocking(move || {
            let there = crate::comfy_disk::names(&copy.model_folders(), &copy.settings());
            crate::comfy_ready::offers(&Comfy::packages(&copy), &there, &have, &machine::look())
        }).await.unwrap_or_default()
    }

    pub async fn ready_picture(&self, id: String) -> Option<Vec<u8>> {
        let copy = self.chosen().await?;
        tokio::task::spawn_blocking(move || crate::comfy_ready::picture(&Comfy::packages(&copy), &id)).await.ok()?
    }

    /// The catalogue as it was read last.
    pub fn market(&self) -> crate::comfy_market::Market {
        std::fs::read(self.dir.join("market.json")).ok().and_then(|raw| serde_json::from_slice(&raw).ok()).unwrap_or_default()
    }

    /// The catalogue beside what is here. It is read from the internet when asked for, or when there is none yet.
    pub async fn market_view(&self, refresh: bool, civitai: &str) -> crate::comfy_market::View {
        let mut market = self.market();
        if refresh || market.at == 0 {
            market = crate::comfy_market::look(&market, civitai).await;
            if market.at > 0 {
                let _ = std::fs::create_dir_all(&self.dir).and_then(|_| std::fs::write(self.dir.join("market.json"), serde_json::to_vec(&market).unwrap_or_default()));
            }
        }
        let entries = self.beside(market.entries).await;
        crate::comfy_market::View { at: market.at, sources: market.sources, entries }
    }

    pub async fn beside(&self, entries: Vec<crate::comfy_market::Entry>) -> Vec<crate::comfy_market::Shown> {
        let (copy, flows) = (self.chosen().await, self.workflows());
        tokio::task::spawn_blocking(move || {
            let machine = machine::look();
            let files = copy.as_ref().map(|c| crate::comfy_disk::names(&c.model_folders(), &c.settings())).unwrap_or_default();
            // By their last names: a workflow may have them in a folder of its own.
            let files = files.iter().map(|f| f.rsplit(['/', '\\']).next().unwrap_or(f).to_string()).collect();
            let ready = copy.as_ref().map(|c| crate::comfy_ready::offers(&Comfy::packages(c), &files, &flows, &machine)).unwrap_or_default();
            let here = crate::comfy_market::Here {
                version: copy.as_ref().map(Copy::version).unwrap_or_default(), packs: copy.as_ref().map(Copy::add_ons).unwrap_or_default(),
                files: &files, flows: &flows, ready: ready.into_iter().map(|r| (r.id.clone(), r)).collect(), machine: &machine,
            };
            crate::comfy_market::shown(entries, &here)
        }).await.unwrap_or_default()
    }

    async fn info(&self, provider: &Provider) -> Result<Value, String> {
        self.ready(provider).await.map_err(|e| e.message)?;
        get(&self.client, format!("{}/object_info", base(provider))).await.ok_or("ComfyUI stopped answering.".into())
    }

    /// What it takes to use this workflow. ComfyUI is started for it, as only it knows its nodes.
    async fn planned(&self, provider: &Provider, source: &crate::comfy_ready::Source, key: Option<&str>) -> Result<(crate::comfy_ready::Plan, Value), String> {
        use crate::comfy_ready::Source::*;
        let copy = self.chosen().await.ok_or("Choose your ComfyUI first")?;
        let gone = "This workflow is not there any more";
        let (name, flow) = match source {
            Ready { id } => {
                let (packages, id) = (Comfy::packages(&copy), id.clone());
                tokio::task::spawn_blocking(move || {
                    let name = crate::comfy_ready::list(&packages).iter().find(|r| r.id == id)?.name.clone();
                    Some((name, crate::comfy_ready::open(&packages, &id)?))
                }).await.ok().flatten().ok_or(gone)?
            }
            Saved { name } => (name.clone(), comfy_flows::open(&copy.flows(), name).ok_or(gone)?),
            File { name, text } => (name.clone(), serde_json::from_str(text).map_err(|_| "This file is not valid JSON")?),
            Opened(one) => (one.name.clone(), one.flow.clone()),
            Market { .. } => return Err(gone.into()),
        };
        if !comfy_flows::is_from_the_window(&flow) {
            return Err("This one is made for programs already and does not say what it needs.".into());
        }
        let info = self.info(provider).await?;
        let known = self.market().files;
        let (needs, others) = crate::comfy_ready::all_needs(&flow, &known);
        let folders = needs.into_iter().map(|n| n.folder).chain(others.into_iter().map(|(folder, _)| folder)).collect();
        let there = tokio::task::spawn_blocking(move || crate::comfy_disk::by_folder(&folders, &copy.model_folders(), &copy.settings())).await.unwrap_or_default();
        let machine = tokio::task::spawn_blocking(machine::look).await.unwrap_or_default();
        let mut plan = crate::comfy_ready::plan(&crate::engine::client(), &name, &flow, &info, &there, &machine, key, &known).await;
        if let Opened(one) = source {
            (plan.page, plan.license, plan.choices, plan.inside) = (one.page.clone(), one.license.clone(), one.choices.clone(), one.inside.clone());
        }
        Ok((plan, flow))
    }

    pub async fn plan(&self, provider: &Provider, source: &crate::comfy_ready::Source, key: Option<&str>) -> Result<crate::comfy_ready::Plan, String> {
        Ok(self.planned(provider, source, key).await?.0)
    }

    /// Puts it where the window of ComfyUI lists its workflows. One that is there stays as the user left it.
    async fn put_in_window(&self, name: &str, flow: &Value) -> Result<(), String> {
        let dir = self.chosen().await.ok_or("Choose your ComfyUI first")?.flows().join("Omni AI Hub");
        let file = dir.join(format!("{name}.json"));
        if file.exists() {
            return Ok(());
        }
        std::fs::create_dir_all(&dir).and_then(|_| std::fs::write(file, flow.to_string())).map_err(|e| format!("It could not be put in ComfyUI: {e}"))
    }

    /// Downloads what is missing and makes a model of the workflow. Looked at again: what was shown is not believed.
    /// None: it cannot be a model, and lies in the window of ComfyUI now.
    pub async fn set_up(&self, provider: &Provider, source: &crate::comfy_ready::Source, key: Option<&str>) -> Result<Option<String>, String> {
        let (plan, flow) = self.planned(provider, source, key).await?;
        let pack = plan.pack.filter(|_| plan.problem.is_empty()).ok_or(plan.problem)?;
        if !pack.files.is_empty() {
            let models = self.models_folder().ok_or("Choose the folder of your ComfyUI first, so the Hub knows where the files go.")?;
            self.downloads.get(&pack, None, &models).await?;
        }
        if !plan.in_comfy.is_empty() {
            if !matches!(source, crate::comfy_ready::Source::Saved { .. }) {
                self.put_in_window(&plan.name, &flow).await?;
            }
            return Ok(None);
        }
        // It may have gone to rest meanwhile, and it has new files now.
        let info = self.info(provider).await?;
        let mut graph = comfy_flows::for_programs(&flow, &info)?;
        let lacks = crate::comfy_ready::settle(&mut graph, &info);
        if !lacks.is_empty() {
            return Err(format!("ComfyUI does not see {} yet. Start it again and press Set up once more: nothing is downloaded twice.", lacks.join(", ")));
        }
        if match source { crate::comfy_ready::Source::Ready { .. } => true, crate::comfy_ready::Source::Opened(one) => one.official, _ => false } {
            crate::comfy_ready::hurry(&mut graph);
        }
        self.keep_workflow(&plan.name, &graph).map(Some)
    }

    /// One from its window is rewritten for programs first; only ComfyUI itself knows the fields of its nodes, so it is started.
    pub async fn add_workflow(&self, provider: &Provider, name: &str, text: &str) -> Result<String, String> {
        let flow: Value = serde_json::from_str(text).map_err(|_| "This file is not valid JSON")?;
        if !comfy_flows::is_from_the_window(&flow) {
            return self.save_workflow(name, text);
        }
        let info = self.info(provider).await?;
        let mut graph = comfy_flows::for_programs(&flow, &info)?;
        crate::comfy_ready::settle(&mut graph, &info);
        self.keep_workflow(name, &graph)
    }

    pub fn save_workflow(&self, name: &str, text: &str) -> Result<String, String> {
        self.keep_workflow(name, &serde_json::from_str(text).map_err(|_| "This file is not valid JSON")?)
    }

    fn keep_workflow(&self, name: &str, workflow: &Value) -> Result<String, String> {
        if matches!(comfy_flows::kind(workflow), "audio" | "3d") {
            return Err("The Hub runs workflows that make pictures or videos. This one makes something else.".into());
        }
        recipes::fill_in(workflow, &Wish { prompt: "test".into(), width: 1024, height: 1024, pictures: vec!["a.png".into(); 10], ..Default::default() })?;
        let name: String = name.trim().trim_end_matches(".json").chars().map(|c| if c.is_alphanumeric() || "-_. ".contains(c) { c } else { '-' }).take(60).collect();
        let name = name.trim_matches([' ', '.']).to_string();
        if name.is_empty() {
            return Err("Give it a name".into());
        }
        let dir = self.dir.join("workflows");
        std::fs::create_dir_all(&dir).and_then(|_| std::fs::write(dir.join(format!("{name}.json")), workflow.to_string())).map_err(|e| format!("It could not be saved: {e}"))?;
        Ok(name)
    }

    pub fn delete_workflow(&self, name: &str) -> Result<(), String> {
        // Only a name from our own list, never a path.
        let name = self.workflows().into_iter().find(|w| w == name).ok_or("There is no such workflow")?;
        std::fs::remove_file(self.dir.join("workflows").join(format!("{name}.json"))).map_err(|e| e.to_string())
    }

    /// All that goes with a model when it is deleted, and why something stays.
    pub async fn files_of(&self, provider: &Provider, model: &str) -> Result<ModelFiles, String> {
        let copy = if self.is_mine(provider) { self.chosen().await } else { None }.ok_or("Choose the folder of your ComfyUI under Setup first.")?;
        let (whole, parts, written, flows) = self.disk_of(copy).await?;
        Ok(goes_with(model, &whole, &parts, &written, &self.loras(provider).await, &flows))
    }

    #[allow(clippy::type_complexity)]
    async fn disk_of(&self, copy: Copy) -> Result<(Vec<(String, PathBuf)>, Vec<Part>, String, Vec<(String, String)>), String> {
        let flows = self.workflows().into_iter().filter_map(|name| Some((self.read_workflow(&name).ok()?.to_string(), name))).collect::<Vec<_>>();
        let (whole, parts, theirs) = tokio::task::spawn_blocking(move || {
            let (folders, settings) = (copy.model_folders(), copy.settings());
            (crate::comfy_disk::models_at(&folders, &settings), crate::comfy_disk::parts_at(&folders, &settings), crate::comfy_disk::texts(&copy.flows(), 0))
        }).await.map_err(|e| e.to_string())?;
        let written = flows.iter().map(|(text, _)| text.as_str()).chain([theirs.as_str()]).collect();
        Ok((whole, parts, written, flows))
    }

    /// Text encoders and VAEs left behind by models that are gone.
    pub async fn left_over(&self, provider: &Provider) -> Result<Vec<ModelFile>, String> {
        let Some(copy) = (if self.is_mine(provider) { self.chosen().await } else { None }) else { return Ok(vec![]) };
        let (whole, parts, written, _) = self.disk_of(copy).await?;
        Ok(spare(&parts, &whole.iter().collect::<Vec<_>>(), &written))
    }

    /// `paths`: what the user has seen. What is needed again by now stays.
    pub async fn delete_left_over(&self, provider: &Provider, paths: &[String]) -> Result<(), String> {
        self.may_delete()?;
        let going = self.left_over(provider).await?.into_iter().filter(|f| paths.contains(&f.path)).collect();
        self.erase(provider, going).await.map(drop)
    }

    fn may_delete(&self) -> Result<(), String> {
        if self.is_working() {
            return Err("ComfyUI is making a picture or a video now. Delete it when that is ready.".into());
        }
        if self.downloads.view().iter().any(|j| j.problem.is_none()) {
            return Err("Something is being downloaded for ComfyUI now. Delete it when that is ready.".into());
        }
        Ok(())
    }

    /// Only LoRAs, by their ids.
    pub async fn delete_loras(&self, provider: &Provider, ids: &[String]) -> Result<(), String> {
        self.may_delete()?;
        let going: Vec<ModelFile> = self.loras(provider).await.into_iter().filter(|l| ids.contains(&l.id))
            .filter_map(|l| Some(ModelFile { path: l.path?.display().to_string(), name: l.file, size: l.size, kind: "LoRA" })).collect();
        if going.is_empty() {
            return Err("These files are not there any more, or they are on another computer.".into());
        }
        self.erase(provider, going).await.map(drop)
    }

    /// `paths`: what the user has seen and agreed to. Nothing else is touched, whatever is there now.
    pub async fn delete_model(&self, provider: &Provider, model: &str, paths: &[String]) -> Result<Vec<String>, String> {
        self.may_delete()?;
        let going: Vec<ModelFile> = self.files_of(provider, model).await?.files.into_iter().filter(|f| paths.contains(&f.path)).collect();
        if !going.iter().any(|f| f.kind == "model") {
            return Err("The files of this model are not there any more.".into());
        }
        self.erase(provider, going).await
    }

    /// Gives the ids of the LoRAs among them.
    async fn erase(&self, provider: &Provider, going: Vec<ModelFile>) -> Result<Vec<String>, String> {
        // Windows does not delete a file that is in use.
        self.rest(Some(provider)).await;
        let kept = self.lora_pictures();
        let (mut gone, mut stayed) = (vec![], vec![]);
        for file in going {
            match std::fs::remove_file(&file.path) {
                Ok(()) if file.kind == "LoRA" => {
                    let id = recipes::id_of(&file.name);
                    let _ = std::fs::remove_file(crate::comfy_loras::own_picture(&kept, &id));
                    gone.push(id);
                }
                Ok(()) => {}
                Err(e) => stayed.push(format!("{} ({e})", file.name)),
            }
        }
        self.store.update(|config| {
            config.loras.retain(|id, _| !gone.contains(id));
            Ok(())
        })?;
        if stayed.is_empty() { Ok(gone) } else { Err(format!("These could not be deleted, maybe ComfyUI still uses them: {}. Stop it and try again.", stayed.join(", "))) }
    }

    async fn stats(&self, base: &str) -> Option<Value> {
        if !listens(base).await {
            return None;
        }
        get(&self.client, format!("{base}/system_stats")).await.filter(|s| s["system"]["comfyui_version"].is_string() || s["system"]["comfy_version"].is_string())
    }

    /// Of the copy the user chose.
    pub fn models_folder(&self) -> Option<PathBuf> {
        let folder = self.store.config().comfy_folder.clone();
        if folder.is_empty() { None } else { recognise(Path::new(&folder)).map(|c| c.models()) }
    }

    /// Downloads a set, and gives the name of the model that is there now.
    pub async fn get_set(&self, provider: &Provider, id: &str) -> Result<String, String> {
        self.get_pack(provider, comfy_get::PACKS.iter().find(|p| p.id == id).ok_or("Unknown set")?).await
    }

    pub async fn get_pack(&self, provider: &Provider, pack: &comfy_get::Pack) -> Result<String, String> {
        let models = self.models_folder().ok_or("Choose the folder of your ComfyUI first, so the Hub knows where the files go.")?;
        let seen = self.seen(provider).await;
        self.downloads.get(pack, seen.as_ref(), &models).await?;
        Ok(recipes::id_of(&pack.files[0].name))
    }

    /// The installed ones and those that are known already. The disks are searched only by `search`, or when there is none.
    async fn copies(&self) -> Vec<Copy> {
        let config = self.store.config();
        let known: Vec<String> = std::iter::once(&config.comfy_folder).chain(&config.comfy_places).filter(|f| !f.is_empty()).cloned().collect();
        let mut found = tokio::task::spawn_blocking(move || {
            let mut found = installed();
            for copy in known.iter().filter_map(|f| recognise(Path::new(f))) {
                if !found.iter().any(|f| f.folder == copy.folder) {
                    found.push(copy);
                }
            }
            found
        }).await.unwrap_or_default();
        if found.is_empty() {
            found = self.search().await;
        }
        found
    }

    /// Looks through the usual places on all disks, and remembers what is there.
    pub async fn search(&self) -> Vec<Copy> {
        let found = tokio::task::spawn_blocking(find_copies).await.unwrap_or_default();
        let new: Vec<String> = found.iter().map(|c| c.folder.display().to_string()).filter(|f| !self.store.config().comfy_places.contains(f)).collect();
        if !new.is_empty() {
            let _ = self.store.update(|config| {
                config.comfy_places.extend(new.clone());
                Ok(())
            });
        }
        found
    }

    /// The chosen copy; one from Comfy Desktop also knows where its models are.
    /// Its own files of what was made with it.
    pub async fn copies_made(&self) -> crate::made::Copies {
        let places = self.chosen().await.map(|c| c.made()).unwrap_or_default();
        tokio::task::spawn_blocking(move || crate::made::Copies::look(&places)).await.unwrap_or_default()
    }

    async fn chosen(&self) -> Option<Copy> {
        let folder = PathBuf::from(&self.store.config().comfy_folder);
        if folder.as_os_str().is_empty() {
            return None;
        }
        self.copies().await.into_iter().find(|c| c.folder == folder).or_else(|| recognise(&folder))
    }

    /// The model files, from ComfyUI when it runs and else from the disk. It is not started for this.
    async fn seen(&self, provider: &Provider) -> Option<Files> {
        match files(&self.client, base(provider)).await {
            None if self.is_mine(provider) => self.on_disk().await,
            files => files,
        }
    }

    /// The LoRAs it has, with what the user said about each.
    pub async fn loras(&self, provider: &Provider) -> Vec<crate::comfy_loras::Lora> {
        let (chosen, kept) = (self.store.config().loras.clone(), self.lora_pictures());
        let copy = if self.is_mine(provider) { self.chosen().await } else { None };
        let names = if copy.is_none() { self.seen(provider).await.map(|f| f.loras).unwrap_or_default() } else { vec![] };
        tokio::task::spawn_blocking(move || {
            let files = match copy {
                Some(copy) => crate::comfy_disk::loras(&copy.model_folders(), &copy.settings()),
                None => names.into_iter().map(|n| (n, None)).collect(),
            };
            crate::comfy_loras::all(&files, &chosen, &kept)
        }).await.unwrap_or_default()
    }

    /// The pictures of LoRAs the Hub keeps itself.
    fn lora_pictures(&self) -> PathBuf {
        self.dir.join("lora-pictures")
    }

    pub async fn lora_picture(&self, provider: &Provider, id: &str) -> Option<Vec<u8>> {
        let lora = self.loras(provider).await.into_iter().find(|l| l.id == id)?;
        let kept = self.lora_pictures();
        tokio::task::spawn_blocking(move || crate::comfy_loras::picture(&kept, &lora)).await.ok()?
    }

    pub fn keep_lora_picture(&self, id: &str, raw: &[u8]) -> Result<(), String> {
        if !crate::comfy_loras::is_picture(raw) || raw.len() > 4 * 1024 * 1024 {
            return Err("This is not a small picture.".into());
        }
        let kept = self.lora_pictures();
        std::fs::create_dir_all(&kept).and_then(|()| std::fs::write(crate::comfy_loras::own_picture(&kept, id), raw)).map_err(|e| format!("The picture could not be kept: {e}"))
    }

    /// What can be set for this model. None: ComfyUI does not have it, or cannot be asked now.
    pub async fn takes(&self, provider: &Provider, model: &str, film: bool) -> Option<crate::takes::Takes> {
        if let Some(name) = model.strip_prefix(OWN) {
            let flow = self.read_workflow(self.workflows().iter().find(|w| *w == name)?).ok()?;
            return crate::takes::of_workflow(model, film, |wish| recipes::fill_in(&flow, wish));
        }
        let files = self.seen(provider).await?;
        crate::takes::of_workflow(model, film, |wish| recipes::workflow(model, &files, wish))
    }

    /// Where the user puts new ones.
    pub fn loras_folder(&self) -> Option<PathBuf> {
        self.models_folder().map(|m| m.join("loras"))
    }

    /// Copies files of the user in the folder for LoRAs. Gives their ids. What is there already stays as it is.
    pub async fn add_loras(&self, files: Vec<PathBuf>) -> Result<Vec<String>, String> {
        let folder = self.loras_folder().ok_or("Choose your ComfyUI under Setup first.")?;
        tokio::task::spawn_blocking(move || crate::comfy_loras::copy_in(&files, &folder)).await.map_err(|e| e.to_string())?
    }

    async fn on_disk(&self) -> Option<Files> {
        let copy = self.chosen().await?;
        tokio::task::spawn_blocking(move || copy.files()).await.ok()
    }

    /// What it can make, running or not.
    pub async fn models(&self, provider: &Provider) -> Option<Vec<OfferedModel>> {
        Some(offered(&self.seen(provider).await?).into_iter().chain(self.own_models_for(provider)).collect())
    }

    /// `say` hears each step as it is done, and what it found.
    pub async fn view(&self, provider: &Provider, say: impl Fn(&'static str, String)) -> View {
        let base = base(provider);
        let version = |s: &Value| s["system"]["comfyui_version"].as_str().unwrap_or_default().to_string();
        let copies = async {
            let copies = self.copies().await;
            say("copies", match copies.len() { 0 => "none found".into(), 1 => "1 found".into(), n => format!("{n} found") });
            copies
        };
        let stats = async {
            let stats = self.stats(base).await;
            say("running", stats.as_ref().map_or("not now, it starts when it is needed".into(), |s| format!("it runs, version {}", version(s))));
            stats
        };
        let (copies, stats) = tokio::join!(copies, stats);
        let seen = if stats.is_some() { self.seen(provider).await } else { self.on_disk().await };
        let models: Vec<_> = seen.iter().flat_map(offered).chain(self.own_models()).collect();
        say("models", match models.len() { 1 => "1 model".into(), n => format!("{n} models") });
        let missing = seen.as_ref().map(|f| recipes::offered(f).1).unwrap_or_default();
        let saved = match self.chosen().await {
            Some(copy) => tokio::task::spawn_blocking(move || copy.saved()).await.unwrap_or_default(),
            None => vec![],
        };
        let flows = self.flows();
        say("workflows", format!("{} in ComfyUI, {} in the Hub", saved.len(), flows.len()));
        let folder = self.models_folder();
        let sets = tokio::task::spawn_blocking(move || comfy_get::offers(seen.as_ref(), folder.as_deref(), &machine::look())).await.unwrap_or_default();
        say("sets", format!("{} of {} are here", sets.iter().filter(|s| s.missing == 0).count(), sets.len()));
        View {
            copies, folder: self.store.config().comfy_folder.clone(), running: stats.is_some(),
            ours: self.up.lock().await.as_mut().is_some_and(|u| u.process.ended().is_none()), models, missing, workflows: flows, saved, sets, jobs: self.downloads.view(),
            version: stats.as_ref().map(version).unwrap_or_default(),
        }
    }

    /// The folder to use when there is nothing to choose; "" is one that runs already and was not found.
    pub async fn only_one(&self, provider: &Provider) -> Option<String> {
        let named = self.store.config().comfy_folder.clone();
        if !named.is_empty() {
            return Some(named);
        }
        let copies = tokio::task::spawn_blocking(find_copies).await.unwrap_or_default();
        match copies.as_slice() {
            [one] => Some(one.folder.display().to_string()),
            [] if self.stats(base(provider)).await.is_some() => Some(String::new()),
            _ => None,
        }
    }

    /// Makes sure ComfyUI answers, and starts the user's copy when it does not.
    pub async fn ready(&self, provider: &Provider) -> Result<(), UpstreamError> {
        let base = base(provider);
        if !self.is_mine(provider) {
            return if self.stats(base).await.is_some() { Ok(()) } else {
                Err(no(format!("{} does not answer. Start ComfyUI there with --listen, and let its port through the firewall of that computer.", provider.name), "comfyui_not_running"))
            };
        }
        let mut up = self.up.lock().await;
        if let Some(up) = up.as_mut() {
            up.asked = Instant::now();
        }
        if self.stats(base).await.is_some() {
            return Ok(());
        }
        let folder = self.store.config().comfy_folder.clone();
        if folder.is_empty() {
            return Err(no("ComfyUI does not run. Start it, or show the Hub its folder under Providers.", "comfyui_not_running"));
        }
        let url = url::Url::parse(base).map_err(|_| no("The address of ComfyUI is not valid", "comfyui_not_running"))?;
        // One from Comfy Desktop also knows where its models are.
        let copy = self.chosen().await.ok_or_else(|| no(format!("There is no ComfyUI in {folder} any more"), "comfyui_not_running"))?;
        up.take();
        let port = url.port_or_known_default().unwrap_or(8188);
        let _ = std::fs::create_dir_all(&self.dir);
        let log = self.dir.join("comfyui.log");
        let mut args: Vec<String> = ["-s", &copy.main.to_string_lossy()].map(String::from).into();
        args.extend(copy.args.clone());
        args.extend(["--listen", "127.0.0.1", "--port", &port.to_string(), "--disable-auto-launch"].map(String::from));
        info!("ComfyUI is started ({})", copy.kind);
        let mut process = Running::start(&copy.python, &args, &[("PYTHONUTF8", "1")], &log).map_err(|e| no(e, "comfyui_not_running"))?;
        let began = Instant::now();
        while began.elapsed() < START {
            tokio::time::sleep(Duration::from_millis(500)).await;
            if process.ended().is_some() {
                warn!("ComfyUI ended while it was starting");
                return Err(no(format!("ComfyUI did not start. The end of its log ({}):\n{}", log.display(), tail(&log)), "comfyui_not_running"));
            }
            if self.stats(base).await.is_some() {
                *up = Some(Up { process, port, asked: Instant::now(), open: false });
                return Ok(());
            }
        }
        Err(no(format!("ComfyUI did not answer in {} seconds.\n{}", START.as_secs(), tail(&log)), "comfyui_not_running"))
    }

    /// Ends the copy the Hub started. One the user started is only asked to free its memory.
    pub async fn rest(&self, provider: Option<&Provider>) {
        if self.up.lock().await.take().is_none() {
            if let Some(provider) = provider {
                self.free(provider).await;
            }
        }
    }

    /// Ends ours: another copy is to be used from now on.
    pub async fn leave(&self) {
        self.up.lock().await.take();
    }

    /// Starts it for the user's own work in it, and gives its address.
    pub async fn open(&self, provider: &Provider) -> Result<String, UpstreamError> {
        self.ready(provider).await?;
        if let Some(up) = self.up.lock().await.as_mut().filter(|_| self.is_mine(provider)) {
            up.open = true;
        }
        Ok(base(provider).to_string())
    }

    pub async fn free(&self, provider: &Provider) {
        let _ = self.client.post(format!("{}/free", base(provider))).json(&json!({"unload_models": true, "free_memory": true})).timeout(SOON).send().await;
    }

    pub fn is_working(&self) -> bool {
        *self.working.lock().unwrap() > 0
    }

    /// Looks at one that runs already; it is not started for this, and its rest is not put off.
    pub async fn notice_new(&self) {
        let Some(provider) = mine(&self.store.config()).cloned() else { return };
        let Ok(models) = list_models(&self.client, &provider).await else { return };
        let models: Vec<_> = models.into_iter().map(|m| (m.id, m.services)).collect();
        if (*self.store.config()).clone().comfy_has(&models) {
            let _ = self.store.update(|config| {
                config.comfy_has(&models);
                Ok(())
            });
        }
    }

    /// After so many idle minutes our copy ends.
    pub async fn rest_when_idle(&self, minutes: u64) {
        let idle = !self.is_working();
        let mut up = self.up.lock().await;
        if idle && minutes > 0 && up.as_ref().is_some_and(|u| !u.open && u.asked.elapsed() > Duration::from_secs(minutes * 60)) {
            info!("ComfyUI on port {} ends: nobody asks for it", up.as_ref().map_or(0, |u| u.port));
            up.take();
        }
    }

    /// No open program needs it: our copy ends. One the user opened stays and only forgets its models.
    pub async fn not_needed(&self) {
        let mut up = self.up.lock().await;
        if self.is_working() {
            return;
        }
        if up.as_ref().is_some_and(|u| !u.open) {
            info!("ComfyUI ends: the programs that used it are closed");
            up.take();
        } else if let Some(provider) = mine(&self.store.config()) {
            self.free(provider).await;
        }
    }

    /// The Hub is closing: at once.
    pub fn end(&self) {
        if let Ok(mut up) = self.up.try_lock() {
            up.take();
        }
    }

    async fn upload(&self, base: &str, picture: &[u8], n: usize) -> Result<String, UpstreamError> {
        let ending = if picture.starts_with(b"\x89PNG") { "png" } else if picture.starts_with(b"\xff\xd8") { "jpg" } else if picture.starts_with(b"RIFF") { "webp" } else {
            return Err(UpstreamError::new(400, "The picture must be PNG, JPEG or WebP.", "invalid_image", "invalid_request_error"));
        };
        let part = reqwest::multipart::Part::bytes(picture.to_vec()).file_name(format!("omni-{:x}-{n}.{ending}", rand::random::<u64>()));
        let form = reqwest::multipart::Form::new().part("image", part).text("type", "input").text("subfolder", "omni-ai-hub");
        let answer = self.client.post(format!("{base}/upload/image")).multipart(form).timeout(Duration::from_secs(60)).send().await;
        let answer = answer.ok().filter(|a| a.status().is_success()).ok_or_else(|| no("ComfyUI did not take the picture.", "comfyui_error"))?;
        let said: Value = answer.json().await.unwrap_or_default();
        let name = said["name"].as_str().ok_or_else(|| no("ComfyUI did not take the picture.", "comfyui_error"))?;
        Ok(match said["subfolder"].as_str().filter(|s| !s.is_empty()) {
            Some(folder) => format!("{folder}/{name}"),
            None => name.into(),
        })
    }

    /// Makes one picture, or a video when `frames` are wished, and gives it back as base64.
    pub async fn make(&self, provider: &Provider, model: &str, mut wish: Wish, pictures: &[Vec<u8>]) -> Result<Vec<String>, UpstreamError> {
        // What another one does is no reason to keep ours awake.
        let _working = Working(self, u32::from(self.is_mine(provider)));
        *self.working.lock().unwrap() += _working.1;
        self.ready(provider).await?;
        let base = base(provider);
        let mut first = Vec::new();
        if wish.frames > 0 && pictures.is_empty() && recipes::starts_from_a_picture(model) {
            let files = files(&self.client, base).await.ok_or_else(|| no("ComfyUI stopped answering.", "comfyui_error"))?;
            let maker = recipes::for_a_first_picture(&files).ok_or_else(|| {
                UpstreamError::new(400, "This model starts from a picture. Add one, or get a model for pictures.", "invalid_request", "invalid_request_error")
            })?;
            let wish = Wish { prompt: wish.prompt.clone(), width: wish.width, height: wish.height, seed: wish.seed, ..Default::default() };
            let made = Box::pin(self.make(provider, &maker, wish, &[])).await?;
            first.extend(made.first().and_then(|b64| base64::engine::general_purpose::STANDARD.decode(b64).ok()));
        }
        for (n, picture) in pictures.iter().chain(&first).enumerate() {
            wish.pictures.push(self.upload(base, picture, n).await?);
        }
        let wrong = |message: String| UpstreamError::new(400, message, "invalid_request", "invalid_request_error");
        let graph = match model.strip_prefix(OWN) {
            Some(name) => {
                let name = self.workflows().into_iter().find(|w| w == name).ok_or_else(|| wrong(format!("There is no workflow \"{name}\" any more")))?;
                let flow = self.read_workflow(&name).map_err(wrong)?;
                if (comfy_flows::kind(&flow) == "video") != (wish.frames > 0) {
                    return Err(wrong(format!("The workflow \"{name}\" makes {}", if wish.frames > 0 { "pictures, not videos" } else { "videos, not pictures" })));
                }
                if wish.loose && wish.width * wish.height > 832 * 480 && recipes::made_for("", &flow.to_string()).is_some_and(|m| m.small) {
                    (wish.width, wish.height) = recipes::like_size((wish.width, wish.height), 832 * 480);
                }
                recipes::fill_in(&flow, &wish).map_err(wrong)?
            }
            None => {
                let files = files(&self.client, base).await.ok_or_else(|| no("ComfyUI stopped answering.", "comfyui_error"))?;
                let mut loras = crate::comfy_loras::for_picture(model, &self.loras(provider).await, wish.loras.as_deref(), !pictures.is_empty()).map_err(wrong)?;
                // One that ComfyUI does not see would spoil the whole picture.
                loras.retain(|l| files.loras.contains(&l.file));
                wish.prompt = crate::comfy_loras::with_words(&wish.prompt, &loras);
                crate::comfy_loras::put_in(recipes::workflow(model, &files, &wish).map_err(wrong)?, &loras)
            }
        };
        let listener = crate::comfy_progress::listen(base).await;
        let mut order = json!({"prompt": graph});
        if let Some(listener) = &listener {
            order["client_id"] = json!(listener.client);
        }
        let answer = self.client.post(format!("{base}/prompt")).json(&order).timeout(Duration::from_secs(60)).send().await;
        let answer = answer.map_err(|_| no("ComfyUI stopped answering.", "comfyui_error"))?;
        let good = answer.status().is_success();
        let said: Value = answer.json().await.unwrap_or_default();
        let Some(id) = said["prompt_id"].as_str().filter(|_| good) else { return Err(no(refused(&said), "comfyui_error")) };
        let mut job = Job { client: self.client.clone(), base: base.into(), id: id.into(), done: false };
        let began = Instant::now();
        let mut looked: Option<Instant> = None;
        let wait = async { loop {
            tokio::time::sleep(Duration::from_millis(if began.elapsed() < Duration::from_secs(20) { 250 } else { 1000 })).await;
            if began.elapsed() > LONGEST {
                return Err(UpstreamError::bad_answer("ComfyUI took too long.".into()));
            }
            let Some(history) = get(&self.client, format!("{base}/history/{id}")).await else {
                if self.stats(base).await.is_none() {
                    job.done = true;
                    return Err(no("ComfyUI stopped while it was making the picture.", "comfyui_error"));
                }
                continue;
            };
            let entry = &history[id];
            if entry.is_null() {
                // Somebody else's work may be before ours.
                if looked.is_none_or(|l| l.elapsed() > Duration::from_secs(1)) {
                    looked = Some(Instant::now());
                    if let Some(queue) = get(&self.client, format!("{base}/queue")).await {
                        crate::doings::waits(stands_in(&queue, id));
                    }
                }
                continue;
            }
            job.done = true;
            if entry["status"]["status_str"] == "error" {
                return Err(failed(entry));
            }
            break Ok(entry["outputs"].clone());
        } };
        let tell = async {
            match listener {
                Some(listener) => listener.tell(id, &order["prompt"]).await,
                None => std::future::pending().await,
            }
        };
        let outputs = tokio::select! { ready = wait => ready?, () = tell => return Err(UpstreamError::bad_answer("ComfyUI stopped answering.".into())) };
        let mut made = Vec::new();
        // Pictures the workflow only shows count when it saves none.
        for wanted in ["output", "temp"] {
            for query in pictures_in(&outputs, wanted) {
                let answer = self.client.get(format!("{base}/view")).query(&query).timeout(Duration::from_secs(60)).send().await;
                let answer = answer.ok().filter(|a| a.status().is_success()).ok_or_else(|| UpstreamError::bad_answer("ComfyUI made the picture but did not give it.".into()))?;
                let raw = read_limited(answer, MAX_PICTURE).await.map_err(|_| UpstreamError::bad_answer("The picture is too big.".into()))?;
                made.push(base64::engine::general_purpose::STANDARD.encode(raw));
            }
            if !made.is_empty() {
                break;
            }
        }
        if let Some(up) = self.up.lock().await.as_mut().filter(|_| self.is_mine(provider)) {
            up.asked = Instant::now();
        }
        if made.is_empty() { Err(UpstreamError::bad_answer("The workflow ended without a picture.".into())) } else { Ok(made) }
    }
}

/// Is this job in the queue of ComfyUI, and not yet the one it works on?
fn stands_in(queue: &Value, id: &str) -> bool {
    queue["queue_pending"].as_array().is_some_and(|q| q.iter().any(|job| job[1] == id))
}

type Address = [(&'static str, String); 3];

/// Where the pictures of a finished job are: "output" are saved ones, "temp" only shown ones.
fn pictures_in(outputs: &Value, wanted: &str) -> Vec<Address> {
    let mut found = Vec::new();
    for node in outputs.as_object().into_iter().flat_map(|o| o.values()) {
        // Some nodes of others call their videos "gifs".
        for picture in ["images", "gifs", "video"].iter().flat_map(|k| node[*k].as_array().into_iter().flatten()).filter(|p| p["type"] == wanted) {
            found.push(["filename", "subfolder", "type"].map(|k| (k, picture[k].as_str().unwrap_or("").to_string())));
        }
    }
    found
}

/// Why ComfyUI did not take a workflow, in one line.
fn refused(said: &Value) -> String {
    let node = said["node_errors"].as_object().and_then(|n| n.values().next()).map(|n| {
        let error = &n["errors"][0];
        format!("{}: {} ({})", n["class_type"].as_str().unwrap_or("a node"), error["message"].as_str().unwrap_or(""), error["details"].as_str().unwrap_or(""))
    });
    let own = said["error"]["message"].as_str().or(said["error"].as_str()).unwrap_or("it gave no reason");
    format!("ComfyUI did not take the workflow: {}", node.unwrap_or_else(|| own.into()))
}

fn failed(entry: &Value) -> UpstreamError {
    let message = entry["status"]["messages"].as_array().into_iter().flatten().find(|m| m[0] == "execution_error").map(|m| m[1].clone()).unwrap_or_default();
    let text = message["exception_message"].as_str().unwrap_or("it gave no reason").trim();
    let kind = message["exception_type"].as_str().unwrap_or("");
    if kind.contains("OutOfMemory") || text.to_lowercase().contains("out of memory") {
        return no("The graphics card has too little free memory for this picture. Close other programs, or choose a smaller size or model.", "model_too_big");
    }
    no(format!("ComfyUI failed in {}: {}", message["node_type"].as_str().unwrap_or("a node"), text.chars().take(400).collect::<String>()), "comfyui_error")
}

fn tail(log: &Path) -> String {
    let text = std::fs::read(log).map(|raw| String::from_utf8_lossy(&raw).into_owned()).unwrap_or_default();
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    lines[lines.len().saturating_sub(6)..].join("\n")
}

#[cfg(test)]
#[path = "comfy_tests.rs"]
mod tests;
