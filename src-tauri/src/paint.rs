//! Pictures without another program: stable-diffusion.cpp (MIT), run by the Hub as it runs
//! llama.cpp. One fixed version, only for the Hub, and it ends with the Hub.
//! https://github.com/leejet/stable-diffusion.cpp/blob/master/examples/server/api.md

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant};

use base64::Engine;
use serde::Serialize;
use serde_json::{json, Value};

use crate::comfy_get::{self, Downloads, JobView, Offer, Pack};
use crate::comfy_recipes::{id_of, Wish, FPS, NOT_IN_FILMS};
use crate::config::new_app_key;
use crate::engine::{self, Package, Running};
use crate::machine::{self, Machine};
use crate::store::Store;
use crate::upstream::{Failover, OfferedModel, UpstreamError};
use crate::{info, warn};

pub const PRESET: &str = "stable-diffusion";
const PROGRAM: &str = "sd-server";
const VERSION: &str = "master-1352-400a530";
const RELEASES: &str = "https://github.com/leejet/stable-diffusion.cpp/releases/download";
const START: Duration = Duration::from_secs(60);
const LONGEST: Duration = Duration::from_secs(60 * 60);
const SOON: Duration = Duration::from_secs(20);
/// Its models leave the memory after so many quiet seconds.
const RESTS: u32 = 300;

struct Build {
    id: &'static str,
    os: &'static str,
    arch: &'static str,
    /// Name, size and SHA-256 as GitHub gives them for the release.
    files: &'static [(&'static str, u64, &'static str)],
}

const BUILDS: [Build; 7] = [
    Build { id: "cuda12", os: "windows", arch: "x86_64", files: &[
        ("sd-master-400a530-bin-win-cuda12-x64.zip", 469140199, "5418d1f04722f90dcbe6355371769899b677ada42e02af088ad62c6f86093b54"),
        ("cudart-sd-bin-win-cu12-x64.zip", 563452046, "fe20366827d357c00797eebb58244dddab7fd9a348d70090c3871004c320f38d")] },
    Build { id: "vulkan", os: "windows", arch: "x86_64", files: &[
        ("sd-master-400a530-bin-win-vulkan-x64.zip", 23999917, "8deed846e8ca3d3aff009f64bbde37b23719b9484e8fd091382640bfecce694a")] },
    Build { id: "cpu", os: "windows", arch: "x86_64", files: &[
        ("sd-master-400a530-bin-win-cpu-x64.zip", 21088491, "3e33a8c40f7527dcf2a9e0942f44df200529badc1ba7e747c3bc023dcd7e4be0")] },
    Build { id: "cuda12", os: "linux", arch: "x86_64", files: &[
        ("sd-master-400a530-bin-Linux-Ubuntu-24.04-x86_64-cuda12.zip", 1110108999, "371de58a09cde25469771796e8d7fdd49d81d902bd8c722ec7bf110aa2abb4ef")] },
    Build { id: "vulkan", os: "linux", arch: "x86_64", files: &[
        ("sd-master-400a530-bin-Linux-Ubuntu-24.04-x86_64-vulkan.zip", 40653433, "62a5d3f3913ec80cda499c2d2bd52e6d2e49eff6aa021dfbb2a5aa2bb8193d61")] },
    Build { id: "cpu", os: "linux", arch: "x86_64", files: &[
        ("sd-master-400a530-bin-Linux-Ubuntu-24.04-x86_64.zip", 35499266, "d4ea6a1a1e3d98ae55efb136ea62c1e86406547896766fc14dd75cc75e9393dd")] },
    Build { id: "metal", os: "macos", arch: "aarch64", files: &[
        ("sd-master-400a530-bin-Darwin-macOS-26.7.3-arm64.zip", 49982121, "102e391f5a3cebfba1c31aa78d00bf3f26a6f5fcb013e5100797234af396a904")] },
];

impl Build {
    fn here() -> impl Iterator<Item = &'static Build> {
        BUILDS.iter().filter(|b| b.os == std::env::consts::OS && b.arch == std::env::consts::ARCH)
    }
    fn size(&self) -> u64 {
        self.files.iter().map(|f| f.1).sum()
    }
    fn packages(&self) -> Vec<Package> {
        self.files.iter().map(|(name, size, sha256)| Package { url: format!("{RELEASES}/{VERSION}/{name}"), size: *size, sha256: sha256.to_string() }).collect()
    }
}

fn suits(machine: &Machine) -> &'static str {
    if cfg!(target_os = "macos") {
        return "metal";
    }
    match machine.cards.iter().max_by_key(|c| c.total) {
        Some(card) if card.nvidia && card.driver >= 551 => "cuda12",
        Some(_) => "vulkan",
        None => "cpu",
    }
}

pub static PACKS: LazyLock<Vec<Pack>> = LazyLock::new(|| serde_json::from_str(include_str!("../sd_models.json")).expect("sd_models.json is valid"));

/// A model that is there: its name for programs, whether it makes videos, the engine's recipe for it, and its files by their part.
#[derive(Debug, Clone, PartialEq)]
struct Model {
    id: String,
    video: bool,
    recipe: String,
    files: Vec<(&'static str, String)>,
}

/// A checkpoint says in its header which Stable Diffusion it is; other kinds are not guessed.
fn checkpoint_recipe(path: &Path) -> Option<&'static str> {
    use std::io::Read;
    let mut file = std::fs::File::open(path).ok()?;
    let mut size = [0; 8];
    file.read_exact(&mut size).ok()?;
    let size = u64::from_le_bytes(size).min(16 * 1024 * 1024);
    let mut head = Vec::new();
    file.take(size).read_to_end(&mut head).ok()?;
    crate::address::recipe(&head)
}

/// The sets that are whole, and checkpoints (.safetensors) the user put there.
fn scan(models: &Path) -> Vec<Model> {
    let there = |f: &comfy_get::File| std::fs::metadata(models.join(&f.folder).join(&f.name)).is_ok_and(|m| m.len() == f.size);
    let mut found: Vec<Model> = PACKS.iter().filter(|p| p.files.iter().all(there)).map(|p| Model {
        id: id_of(&p.files[0].name), video: p.video, recipe: p.recipe.clone(),
        files: p.files.iter().map(|f| (match f.folder.as_str() {
            "diffusion_models" => "diffusion_model",
            "text_encoders" if p.recipe.starts_with("wan") => "t5xxl",
            "text_encoders" => "llm",
            "vae" => "vae",
            _ => "model",
        }, format!("{}/{}", f.folder, f.name))).collect(),
    }).collect();
    for entry in std::fs::read_dir(models.join("checkpoints")).into_iter().flatten().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if !name.ends_with(".safetensors") || PACKS.iter().flat_map(|p| &p.files).any(|f| f.name == name) {
            continue;
        }
        if let Some(recipe) = checkpoint_recipe(&entry.path()) {
            found.push(Model { id: id_of(&name), video: false, recipe: recipe.into(), files: vec![("model", format!("checkpoints/{name}"))] });
        }
    }
    found.sort_by(|a, b| a.id.cmp(&b.id));
    found.dedup_by(|a, b| a.id == b.id);
    found
}

/// Words in a prompt that the engine would take as orders for itself.
fn clean(prompt: &str) -> String {
    prompt.replace("sd_cpp_extra_args", "").replace("<image:", "<image ")
}

fn request(model: &Model, wish: &Wish, pictures: &[Vec<u8>]) -> Value {
    let files: serde_json::Map<String, Value> = model.files.iter().map(|(part, file)| (part.to_string(), json!(file))).collect();
    // Every recipe for pictures takes sides that are multiples of 64, and Wan too.
    let side = |n: u32| (n.clamp(256, 2048) + 32) / 64 * 64;
    let mut body = json!({
        "prompt": clean(&wish.prompt), "width": side(wish.width), "height": side(wish.height), "seed": wish.seed & 0x7fff_ffff, "output_format": "png",
        "embed_image_metadata": false, "model": {"recipe": model.recipe, "models": files},
    });
    if let Some(negative) = &wish.negative {
        body["negative_prompt"] = json!(clean(negative));
    }
    if let Some(steps) = wish.steps {
        body["sample_params"]["sample_steps"] = json!(steps.clamp(1, 100));
    }
    if let Some(cfg) = wish.cfg {
        body["sample_params"]["guidance"]["txt_cfg"] = json!(cfg);
    }
    if wish.frames > 0 {
        body["video_frames"] = json!(wish.frames);
        body["fps"] = json!(FPS);
        body["output_format"] = json!("webm");
        body["negative_prompt"] = json!(clean(wish.negative.as_deref().unwrap_or(NOT_IN_FILMS)));
        if let Some(first) = pictures.first() {
            body["init_image"] = json!(base64::engine::general_purpose::STANDARD.encode(first));
        }
    } else if !pictures.is_empty() {
        body["ref_images"] = pictures.iter().map(|p| json!(base64::engine::general_purpose::STANDARD.encode(p))).collect();
    }
    body
}

fn no(message: impl Into<String>, code: &'static str) -> UpstreamError {
    // Nothing was made: a backup may answer.
    UpstreamError::new(503, message, code, "api_error").failover(Failover::Safe)
}

#[derive(Clone)]
struct Address {
    base: String,
    key: String,
}

struct Up {
    process: Running,
    at: Address,
}

/// One picture being made. When nobody waits for it any more it is cancelled.
struct Making {
    client: reqwest::Client,
    at: Address,
    id: String,
    done: bool,
}

impl Drop for Making {
    fn drop(&mut self) {
        if let (false, Ok(runtime)) = (self.done, tokio::runtime::Handle::try_current()) {
            let request = self.client.post(format!("{}/sdcpp/v1/jobs/{}/cancel", self.at.base, self.id)).bearer_auth(&self.at.key).timeout(SOON);
            runtime.spawn(async move { drop(request.send().await) });
        }
    }
}

struct Working<'a>(&'a AtomicU64);
impl Drop for Working<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::Relaxed);
    }
}

#[derive(Serialize)]
struct BuildView {
    id: &'static str,
    size: u64,
    suits: bool,
}

#[derive(Serialize)]
pub struct View {
    /// The version for this computer that is there; "" = none yet.
    installed: String,
    builds: Vec<BuildView>,
    /// Bytes of the version that would come with the first model.
    engine: u64,
    running: bool,
    folder: String,
    sets: Vec<Offer>,
    /// Names of the models that are there.
    models: Vec<String>,
    jobs: Vec<JobView>,
}

pub struct Paint {
    dir: PathBuf,
    store: Arc<Store>,
    client: reqwest::Client,
    up: tokio::sync::Mutex<Option<Up>>,
    working: AtomicU64,
    /// Only one version of the engine is downloaded at a time.
    installing: tokio::sync::Mutex<()>,
    downloads: Downloads,
}

impl Paint {
    pub fn new(dir: PathBuf, store: Arc<Store>) -> Paint {
        let client = reqwest::Client::builder().redirect(reqwest::redirect::Policy::none()).no_proxy().connect_timeout(Duration::from_secs(3)).build().expect("http client");
        Paint { dir, store, client, up: Default::default(), working: Default::default(), installing: Default::default(), downloads: Default::default() }
    }

    pub fn folder(&self) -> PathBuf {
        self.dir.join("models")
    }

    fn engine_dir(&self, build: &str) -> PathBuf {
        self.dir.join(format!("sd-{VERSION}-{build}"))
    }

    fn installed(&self) -> Option<(&'static str, PathBuf)> {
        Build::here().find_map(|b| Some((b.id, engine::find_program(&self.engine_dir(b.id), PROGRAM)?)))
    }

    /// The models that can be used now.
    pub fn offers(&self) -> Vec<OfferedModel> {
        if self.installed().is_none() { vec![] } else { scan(&self.folder()).into_iter().map(|m| crate::comfy::offer(m.id, m.video)).collect() }
    }

    pub fn models(&self) -> Vec<String> {
        self.offers().into_iter().map(|m| m.id).collect()
    }

    pub async fn view(&self) -> View {
        let machine = tokio::task::spawn_blocking(machine::look).await.unwrap_or_default();
        let (best, installed) = (suits(&machine), self.installed().map(|i| i.0));
        let mut up = self.up.lock().await;
        View {
            installed: installed.unwrap_or("").into(), engine: if installed.is_some() { 0 } else { Build::here().find(|b| b.id == best).map_or(0, Build::size) },
            builds: Build::here().map(|b| BuildView { id: b.id, size: b.size(), suits: b.id == best }).collect(), running: up.as_mut().is_some_and(|u| u.process.ended().is_none()),
            folder: self.folder().display().to_string(), sets: comfy_get::offers(&PACKS, None, Some(&self.folder()), &machine), models: self.models(), jobs: self.downloads.view(),
        }
    }

    /// Downloads this version of the engine and uses it instead of the one before.
    pub async fn install(&self, build: &str) -> Result<(), String> {
        let build = Build::here().find(|b| b.id == build).ok_or("There is no such version for this computer")?;
        let _one = self.installing.lock().await;
        let dir = self.engine_dir(build.id);
        self.downloads.run("engine", build.size(), &self.dir, |cancel, done| async move {
            engine::install(&engine::client(), &build.packages(), &dir, PROGRAM, &cancel, |n| done.store(n, Ordering::Relaxed)).await.map(drop)
        }).await?;
        self.rest().await;
        // One is enough. Only folders this file made.
        for old in std::fs::read_dir(&self.dir).into_iter().flatten().flatten() {
            if old.path() != self.engine_dir(build.id) && old.file_name().to_string_lossy().starts_with("sd-master-") {
                let _ = std::fs::remove_dir_all(old.path());
            }
        }
        Ok(())
    }

    /// Downloads a set, with the engine when it is not there yet. Gives the name of the model.
    pub async fn get(&self, id: &str) -> Result<String, String> {
        self.get_pack(PACKS.iter().find(|p| p.id == id).ok_or("Unknown set")?).await
    }

    pub async fn get_pack(&self, pack: &Pack) -> Result<String, String> {
        if self.installed().is_none() {
            let machine = tokio::task::spawn_blocking(machine::look).await.unwrap_or_default();
            self.install(suits(&machine)).await?;
        }
        self.downloads.get(pack, None, &self.folder()).await?;
        Ok(id_of(&pack.files[0].name))
    }

    /// Stops a download. Before the model there may be the engine to stop.
    pub fn cancel(&self, id: &str) {
        if !self.downloads.view().iter().any(|j| j.id == id) {
            self.downloads.cancel("engine");
        }
        self.downloads.cancel(id);
    }

    /// Deletes the files of a set that no other set here needs.
    pub async fn delete(&self, id: &str) -> Result<(), String> {
        let pack = PACKS.iter().find(|p| p.id == id).ok_or("Unknown set")?;
        self.rest().await;
        let there = scan(&self.folder());
        let own = id_of(&pack.files[0].name);
        for file in &pack.files {
            let named = format!("{}/{}", file.folder, file.name);
            if there.iter().any(|m| m.id != own && m.files.iter().any(|(_, f)| *f == named)) {
                continue;
            }
            match std::fs::remove_file(self.folder().join(&named)) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(format!("{} could not be deleted: {e}", file.name)),
                _ => {}
            }
        }
        Ok(())
    }

    /// Ends it, and with it what it holds on the card.
    pub async fn rest(&self) {
        self.up.lock().await.take();
    }

    /// The Hub is closing: at once.
    pub fn end(&self) {
        if let Ok(mut up) = self.up.try_lock() {
            up.take();
        }
    }

    pub fn is_working(&self) -> bool {
        self.working.load(Ordering::Relaxed) > 0
    }

    async fn ready(&self) -> Result<Address, UpstreamError> {
        let mut up = self.up.lock().await;
        up.take_if(|u| u.process.ended().is_some());
        if let Some(up) = up.as_ref() {
            return Ok(up.at.clone());
        }
        let (build, program) = self.installed().ok_or_else(|| no("Stable Diffusion is not downloaded yet. Open Omni AI Hub, Providers, This computer.", "local_not_running"))?;
        let failed = |e: std::io::Error| no(format!("Stable Diffusion could not start: {e}"), "local_not_running");
        let port = std::net::TcpListener::bind("127.0.0.1:0").and_then(|l| l.local_addr()).map_err(failed)?.port();
        let (key, key_file, log) = (new_app_key(), self.dir.join("key.txt"), self.dir.join("engine.log"));
        for folder in ["models", "scripts", "output"] {
            std::fs::create_dir_all(self.dir.join(folder)).map_err(failed)?;
        }
        // Not on the command line, which every program can read.
        std::fs::write(&key_file, &key).map_err(failed)?;
        let path = |name: &str| self.dir.join(name).display().to_string();
        let args = [
            "--listen-ip", "127.0.0.1", "--listen-port", &port.to_string(), "--model-dir", &path("models"), "--api-key-file", &path("key.txt"), "--dgl-dir", &path("scripts"),
            "--output-dir", &path("output"), "--no-media-view", "--weight-residency-ttl", &RESTS.to_string(),
        ].map(String::from);
        let started = self.start(&program, &args, &log, Address { base: format!("http://127.0.0.1:{port}"), key }).await;
        let _ = std::fs::remove_file(key_file);
        let started = started.inspect_err(|_| warn!("stable-diffusion.cpp ({build}) did not start"))?;
        info!("stable-diffusion.cpp ({build}) runs on 127.0.0.1:{port}");
        Ok(up.insert(started).at.clone())
    }

    async fn start(&self, program: &Path, args: &[String], log: &Path, at: Address) -> Result<Up, UpstreamError> {
        let mut process = Running::start(program, args, &[], log).map_err(|e| no(e, "local_not_running"))?;
        let began = Instant::now();
        while began.elapsed() < START {
            tokio::time::sleep(Duration::from_millis(100)).await;
            if let Some(code) = process.ended() {
                return Err(no(format!("Stable Diffusion ended at once (code {code}). Another version of it may work: Providers, This computer.\n{}", crate::comfy::tail(log)), "local_not_running"));
            }
            let health = self.client.get(format!("{}/sdcpp/v1/capabilities", at.base)).bearer_auth(&at.key).timeout(Duration::from_secs(2)).send().await;
            if health.is_ok_and(|r| r.status() == 200) {
                return Ok(Up { process, at });
            }
        }
        Err(no(format!("Stable Diffusion did not start in time.\n{}", crate::comfy::tail(log)), "local_not_running"))
    }

    /// Makes one picture, or a video when `frames` are wished, and gives it back as base64.
    pub async fn make(&self, model: &str, wish: &Wish, pictures: &[Vec<u8>]) -> Result<Vec<String>, UpstreamError> {
        let settings = self.store.config().local.clone();
        if settings.paused {
            return Err(no("Gaming mode is on: no model runs on this computer.", "local_paused"));
        }
        let found = scan(&self.folder()).into_iter().find(|m| m.id == model).ok_or_else(|| no(format!("The files of \"{model}\" are not on this computer any more."), "model_not_found"))?;
        let pack = PACKS.iter().find(|p| id_of(&p.files[0].name) == model);
        if found.video != (wish.frames > 0) {
            let message = format!("\"{model}\" makes {}.", if found.video { "videos, not pictures" } else { "pictures, not videos" });
            return Err(UpstreamError::new(400, message, "unsupported_service", "invalid_request_error").failover(Failover::Safe));
        }
        if !pictures.is_empty() && !found.video && !pack.is_some_and(|p| p.changes) {
            return Err(UpstreamError::new(400, format!("\"{model}\" only makes new pictures. FLUX.2 Klein changes them too."), "unsupported_service", "invalid_request_error").failover(Failover::Safe));
        }
        if settings.care != "off" {
            let machine = tokio::task::spawn_blocking(machine::look).await.unwrap_or_default();
            if pack.is_some_and(|p| comfy_get::fit(p, &machine) == "too_big") {
                return Err(no(format!("\"{model}\" is too big for this computer. How strict this is, is set under Providers, This computer."), "model_too_big"));
            }
        }
        self.working.fetch_add(1, Ordering::Relaxed);
        let _working = Working(&self.working);
        let at = self.ready().await?;
        self.ask(at, if found.video { "vid_gen" } else { "img_gen" }, request(&found, wish, pictures), Duration::from_millis(400)).await
    }

    async fn ask(&self, at: Address, what: &str, body: Value, pause: Duration) -> Result<Vec<String>, UpstreamError> {
        let lost = || no(format!("Stable Diffusion ended while it was working.\n{}", crate::comfy::tail(&self.dir.join("engine.log"))), "local_failed");
        let answer = self.client.post(format!("{}/sdcpp/v1/{what}", at.base)).bearer_auth(&at.key).json(&body).timeout(Duration::from_secs(60)).send().await.map_err(|_| lost())?;
        let status = answer.status().as_u16();
        let said: Value = answer.json().await.unwrap_or_default();
        let reason = |v: &Value| [&v["error"]["message"], &v["error"], &v["message"]].iter().find_map(|v| v.as_str()).unwrap_or("it gave no reason").to_string();
        let Some(id) = said["id"].as_str().filter(|_| status == 202) else {
            return Err(no(format!("Stable Diffusion did not take it: {}", reason(&said)), "local_failed"));
        };
        let mut making = Making { client: self.client.clone(), at: at.clone(), id: id.into(), done: false };
        let began = Instant::now();
        let mut silent = 0;
        while began.elapsed() < LONGEST {
            tokio::time::sleep(pause).await;
            let look = self.client.get(format!("{}/sdcpp/v1/jobs/{}", at.base, making.id)).bearer_auth(&at.key).timeout(SOON).send().await;
            let job: Value = match look {
                Ok(answer) if answer.status().is_success() => answer.json().await.map_err(|_| lost())?,
                _ => {
                    silent += 1;
                    if silent > 5 {
                        return Err(lost());
                    }
                    continue;
                }
            };
            silent = 0;
            match job["status"].as_str() {
                Some("completed") => {
                    making.done = true;
                    let result = &job["result"];
                    let made: Vec<String> = result["images"].as_array().into_iter().flatten().chain([result]).filter_map(|i| i["b64_json"].as_str().map(String::from)).collect();
                    return if made.is_empty() { Err(no("Stable Diffusion gave nothing back.", "local_failed")) } else { Ok(made) };
                }
                Some("failed" | "cancelled") => {
                    making.done = true;
                    let problem = reason(&job);
                    return Err(no(format!("It was not made: {problem}"), "local_failed"));
                }
                _ => {}
            }
        }
        Err(no("It took more than an hour, so it was stopped.", "local_failed"))
    }
}

#[cfg(test)]
#[path = "paint_tests.rs"]
mod tests;
