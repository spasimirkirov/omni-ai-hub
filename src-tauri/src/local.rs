//! "This computer": the models the Hub runs itself, with llama.cpp. The engine is downloaded when
//! the user asks for it and starts at the first request. Programs never see it: they ask the Hub, as
//! for any other provider, and one loaded model serves them all.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use serde::Serialize;
use serde_json::{json, Value};

use crate::config::{new_app_key, unique_id, LocalSettings, ModelEntry, Provider};
use crate::engine::{self, Package, Running};
use crate::fit::{gb, needs, Fit, Room};
use crate::gguf::{self, Header};
use crate::machine::{self, Machine, MB};
use crate::routing::Target;
use crate::server::AppState;
use crate::store::Store;
use crate::upstream::{Failover, OfferedModel, UpstreamError};
use crate::{info, warn};

pub const PRESET: &str = "this-computer";
const PROGRAM: &str = "llama-server";
/// The version of llama.cpp this Hub was made with.
const VERSION: &str = "b13805";
const RELEASES: &str = "https://github.com/ggml-org/llama.cpp/releases/download";
const START_TIME: Duration = Duration::from_secs(60);

struct Build {
    id: &'static str,
    os: &'static str,
    arch: &'static str,
    /// Name, size and SHA-256 as GitHub gives them for the release.
    files: &'static [(&'static str, u64, &'static str)],
}

const BUILDS: [Build; 12] = [
    Build { id: "cuda", os: "windows", arch: "x86_64", files: &[
        ("llama-b13805-bin-win-cuda-13.5-x64.zip", 230797161, "7d44b7b48cba7247c4cc21b34ce04cd071a17c5bdbfd1fbbf0d3f094398fe8df"),
        ("cudart-llama-bin-win-cuda-13.5-x64.zip", 426314199, "c2bf4cc202bfbaaa7a0b75f5082457c3811326947bb216059b72839d844e9cba")] },
    Build { id: "cuda12", os: "windows", arch: "x86_64", files: &[
        ("llama-b13805-bin-win-cuda-12.4-x64.zip", 393033897, "267ebf4f6ea3cf84976d3cfdf3f70db975bfe555985054765849256aa8a0448a"),
        ("cudart-llama-bin-win-cuda-12.4-x64.zip", 391443627, "8c79a9b226de4b3cacfd1f83d24f962d0773be79f1e7b75c6af4ded7e32ae1d6")] },
    Build { id: "vulkan", os: "windows", arch: "x86_64", files: &[
        ("llama-b13805-bin-win-vulkan-x64.zip", 31227265, "e1a5108f431c6aa7547f0b26a6470044854f774dbb8fc7f61ae4b87241736241")] },
    Build { id: "cpu", os: "windows", arch: "x86_64", files: &[
        ("llama-b13805-bin-win-cpu-x64.zip", 27822940, "af28a189f4e95251f042aae6cca8a7574164f8bab1f3884db5403ef808d5a1fd")] },
    Build { id: "cpu", os: "windows", arch: "aarch64", files: &[
        ("llama-b13805-bin-win-cpu-arm64.zip", 15644157, "ad5066d04ace45dd487d3dd31ad6818aad78d29d0331bc9c002c999f61869c2a")] },
    Build { id: "cuda", os: "linux", arch: "x86_64", files: &[
        ("llama-b13805-bin-ubuntu-cuda-13.5-x64.tar.gz", 228696837, "5e173005db1c1880d938f358ee34d69fbf6b96677d6ac4f8199f2018ad83b3f9"),
        ("cudart-llama-b13805-bin-ubuntu-cuda-13.5-x64.tar.gz", 444080249, "9e8f3e39e58e0e5384ac88d05193feee60b74523a85bdd69bcd196923a5ef721")] },
    Build { id: "cuda12", os: "linux", arch: "x86_64", files: &[
        ("llama-b13805-bin-ubuntu-cuda-12.8-x64.tar.gz", 244723000, "68dd56b199591dfd5d419baea99a0be0dbb041e9ff3540a1a6ff020e2c3c4237"),
        ("cudart-llama-b13805-bin-ubuntu-cuda-12.8-x64.tar.gz", 594373746, "3bce49b7b9fec24e23727eaf4e3b8e0e78d565878d44a41a1ddc1605b86f35fd")] },
    Build { id: "vulkan", os: "linux", arch: "x86_64", files: &[
        ("llama-b13805-bin-ubuntu-vulkan-x64.tar.gz", 33069590, "8122a82201d9d6e543b0ab4e7e43754e73900172c7ebc9a38a6e78dddaec67d3")] },
    Build { id: "cpu", os: "linux", arch: "x86_64", files: &[
        ("llama-b13805-bin-ubuntu-x64.tar.gz", 24877904, "6c2631f792b1e86b9da1f8b9863b8013029a0a435f6091ce5f2c0c598261fad4")] },
    Build { id: "vulkan", os: "linux", arch: "aarch64", files: &[
        ("llama-b13805-bin-ubuntu-vulkan-arm64.tar.gz", 28481009, "525bde7e100da0aad868b21db72b9d2c9be58f7f016595c65a372f58493788da")] },
    Build { id: "cpu", os: "linux", arch: "aarch64", files: &[
        ("llama-b13805-bin-ubuntu-arm64.tar.gz", 20310927, "85e09dc2a07146a566c801566b8dc3a3f5461b163ee95e4d1c32ab0abfd6af36")] },
    Build { id: "metal", os: "macos", arch: "aarch64", files: &[
        ("llama-b13805-bin-macos-arm64.tar.gz", 17971972, "5b5650479549b1f7d0d0a72d3155908a367d853402b3793b78609d8e15c6841b")] },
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

/// The build that suits this computer best.
fn suits(machine: &Machine) -> &'static str {
    if cfg!(target_os = "macos") {
        return "metal";
    }
    let Some(card) = machine.cards.iter().max_by_key(|c| c.total) else { return "cpu" };
    let has = |id: &str| Build::here().any(|b| b.id == id);
    // CUDA 13 needs driver 580 and has left the GTX 900 and 1000 cards behind.
    let old = ["GTX 9", "GTX 10", "TITAN X", "Quadro P", "Quadro M", "Tesla P", "Tesla M", "Tesla V"].iter().any(|n| card.name.contains(n));
    match () {
        _ if card.nvidia && card.driver >= 580 && !old && has("cuda") => "cuda",
        _ if card.nvidia && card.driver >= 551 && has("cuda12") => "cuda12",
        _ if has("vulkan") => "vulkan",
        _ => "cpu",
    }
}

/// A model we tried to choose well, ready to download: one file, and one more for the pictures.
struct Ready {
    id: &'static str,
    name: &'static str,
    about: &'static str,
    licence: &'static str,
    repo: &'static str,
    /// The exact version of the page the file comes from.
    revision: &'static str,
    size: u64,
    sha256: &'static str,
    /// mmproj-F16.gguf: size and SHA-256.
    eyes: Option<(u64, &'static str)>,
    /// What gguf.rs reads from its header.
    per_token: u64,
    fixed: u64,
    context: u64,
}

const READY: [Ready; 6] = [
    Ready { id: "Qwen3-1.7B-Q4_K_M", name: "Qwen3 1.7B", about: "Very small and quick. For weak computers and simple decisions.", licence: "Apache-2.0",
        repo: "unsloth/Qwen3-1.7B-GGUF", revision: "d7f544eead698dbd1f15126ef60b45a1e1933222",
        size: 1107409472, sha256: "b139949c5bd74937ad8ed8c8cf3d9ffb1e99c866c823204dc42c0d91fa181897",
        eyes: None, per_token: 114_688, fixed: 0, context: 40960 },
    Ready { id: "Qwen3.5-4B-Q4_K_M", name: "Qwen3.5 4B", about: "Small, and it sees pictures.", licence: "Apache-2.0",
        repo: "unsloth/Qwen3.5-4B-GGUF", revision: "e87f176479d0855a907a41277aca2f8ee7a09523",
        size: 2740937888, sha256: "00fe7986ff5f6b463e62455821146049db6f9313603938a70800d1fb69ef11a4",
        eyes: Some((672423616, "cd88edcf8d031894960bb0c9c5b9b7e1fea6ebee02b9f7ce925a00d12891f864")), per_token: 32768, fixed: 0, context: 262144 },
    Ready { id: "Qwen3.5-9B-Q4_K_M", name: "Qwen3.5 9B", about: "A good middle: clever enough for most things, and it sees pictures.", licence: "Apache-2.0",
        repo: "unsloth/Qwen3.5-9B-GGUF", revision: "3885219b6810b007914f3a7950a8d1b469d598a5",
        size: 5680522464, sha256: "03b74727a860a56338e042c4420bb3f04b2fec5734175f4cb9fa853daf52b7e8",
        eyes: Some((918166080, "f70dc3509053962b0d0d3ee8a7eacebf5d60aa560cad78254ae8698516ae029f")), per_token: 32768, fixed: 0, context: 262144 },
    Ready { id: "gemma-4-12b-it-Q4_K_M", name: "Gemma 4 12B", about: "By Google. Many languages, and it sees pictures.", licence: "Apache-2.0",
        repo: "unsloth/gemma-4-12b-it-GGUF", revision: "fc034cfff751157913579611efad8462ac1be606",
        size: 7121861440, sha256: "0a270ec9fe6b34f4a0d33992b6135117b484ebc4766ab76b51d4ae8c457e4c42",
        eyes: Some((175115840, "91f086971e56d7a7d8d39e271873fccdb49541bd259d6e02c401a4f1cb7a219e")), per_token: 16384, fixed: 503_316_480, context: 262144 },
    Ready { id: "Qwen3.8-27B-UD-Q4_K_M", name: "Qwen3.8 27B", about: "Strong. For a card with 24 GB.", licence: "Apache-2.0",
        repo: "unsloth/Qwen3.8-27B-GGUF", revision: "4af51b3542f775b0a8e4b310bfb3f17e01c306c9",
        size: 16564259744, sha256: "1bce504dfecd84153666928a41d8a66706f0158d3a317bc5196b72819d7dc529",
        eyes: Some((927607488, "cbb841a9ee0636b2ec172f5bb8df2ea8dfeb01e90fe7c6126581d662a0b4e43e")), per_token: 65536, fixed: 0, context: 262144 },
    Ready { id: "Qwen3.5-35B-A3B-Q4_K_M", name: "Qwen3.5 35B A3B", about: "Big, yet quick even when part of it is in the computer's memory.", licence: "Apache-2.0",
        repo: "unsloth/Qwen3.5-35B-A3B-GGUF", revision: "bc014a17be43adabd7066b7a86075ff935c6a4e2",
        size: 22016023168, sha256: "3b46d1066bc91cc2d613e3bc22ce691dd77e6f0d33c9060690d24ce6de494375",
        eyes: Some((899283648, "a516ab92e8240da4734d68352bdfba84c16e830ee40010b8fac80d69c77272ff")), per_token: 20480, fixed: 0, context: 262144 },
];

impl Ready {
    fn files(&self) -> u64 {
        self.size + self.eyes.map_or(0, |e| e.0)
    }
    fn packages(&self) -> Vec<(String, Package)> {
        let file = |name: String, size, sha256: &str| {
            let url = format!("https://huggingface.co/{}/resolve/{}/{name}", self.repo, self.revision);
            (name, Package { url, size, sha256: sha256.into() })
        };
        // The pictures' file first: a model is there once its own file is.
        let eyes = self.eyes.map(|(size, sha)| file("mmproj-F16.gguf".into(), size, sha));
        eyes.into_iter().chain([file(format!("{}.gguf", self.id), self.size, self.sha256)]).collect()
    }
}

/// A model file on this computer.
#[derive(Debug, Clone)]
struct Model {
    id: String,
    /// The first part, when it comes in several.
    path: PathBuf,
    parts: Vec<PathBuf>,
    eyes: Option<PathBuf>,
    size: u64,
    header: Header,
}

impl Model {
    fn services(&self) -> Vec<String> {
        let list: &[&str] = match self.header.pooling {
            Some(4) => &["rerank"],
            Some(_) => &["embeddings"],
            None if self.eyes.is_some() => &["chat", "vision"],
            None => &["chat"],
        };
        list.iter().map(|s| s.to_string()).collect()
    }
}

fn files_in(dir: &Path, depth: u32, out: &mut Vec<(PathBuf, u64)>) {
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() && depth > 0 {
            files_in(&path, depth - 1, out);
        } else if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("gguf")) {
            // Followed when it is a link, as other programs keep their downloads.
            out.extend(std::fs::metadata(&path).ok().map(|m| (path, m.len())));
        }
    }
}

/// "big-00001-of-00003" -> ("big", 1, 3)
fn part_of(stem: &str) -> Option<(&str, u32, u32)> {
    let (rest, all) = stem.rsplit_once("-of-")?;
    let (name, number) = rest.rsplit_once('-')?;
    (number.len() == 5 && all.len() == 5).then_some(())?;
    Some((name, number.parse().ok()?, all.parse().ok()?))
}

/// The models in these folders. Of two with one name the first is taken.
fn scan(folders: &[PathBuf]) -> Vec<Model> {
    let mut models: Vec<Model> = Vec::new();
    for folder in folders {
        let mut files = Vec::new();
        files_in(folder, 4, &mut files);
        files.sort();
        for (path, size) in &files {
            let stem = path.file_stem().unwrap_or_default().to_string_lossy();
            let lower = stem.to_lowercase();
            if ["mmproj", "mtp", "dflash"].iter().any(|n| lower.starts_with(n)) {
                continue;
            }
            let (name, parts, size) = match part_of(&stem) {
                Some((_, number, _)) if number != 1 => continue,
                Some((name, _, all)) => {
                    let file = |n: u32| path.with_file_name(format!("{name}-{n:05}-of-{all:05}.gguf"));
                    let parts: Vec<_> = (1..=all).filter_map(|n| files.iter().find(|(p, _)| *p == file(n))).collect();
                    if parts.len() != all as usize {
                        continue;
                    }
                    (name.to_string(), parts.iter().map(|(p, _)| p.clone()).collect(), parts.iter().map(|(_, s)| s).sum())
                }
                None => (stem.to_string(), vec![path.clone()], *size),
            };
            // The name is a section of an .ini file and a part of an address.
            let id: String = name.chars().map(|c| if c.is_ascii_alphanumeric() || "._-".contains(c) { c } else { '-' }).collect();
            if id.is_empty() || models.iter().any(|m| m.id == id) {
                continue;
            }
            let Ok(header) = gguf::read(path) else { continue };
            if header.arch == "clip" || !matches!(header.kind.as_str(), "" | "model") {
                continue;
            }
            // In the folder itself it could belong to any of the models there.
            let beside = |p: &Path| p.parent() == path.parent() && path.parent() != Some(folder);
            let is_eyes = |p: &Path| p.file_name().is_some_and(|n| n.to_string_lossy().to_lowercase().starts_with("mmproj"));
            let mut eyes: Vec<_> = files.iter().filter(|(p, _)| is_eyes(p) && beside(p)).collect();
            eyes.sort_by_key(|(p, _)| !p.to_string_lossy().to_lowercase().contains("f16"));
            let eyes = eyes.first();
            models.push(Model { id, path: path.clone(), parts, eyes: eyes.map(|(p, _)| p.clone()), size: size + eyes.map_or(0, |(_, s)| *s), header });
        }
    }
    models.sort_by_key(|m| m.id.to_lowercase());
    models
}

fn context_for(settings: &LocalSettings, id: &str, most: u64) -> u64 {
    let wanted = settings.contexts.get(id).copied().unwrap_or(settings.context).max(1024);
    if most > 0 { wanted.min(most) } else { wanted }
}

/// What llama-server is told about each model.
fn presets(models: &[Model], settings: &LocalSettings) -> String {
    let mut out = String::from("version = 1\n");
    for model in models {
        // A name with a line break could say anything here.
        let files = [Some(&model.path), model.eyes.as_ref()];
        if files.iter().flatten().any(|p| p.to_string_lossy().contains(['\n', '\r'])) {
            continue;
        }
        out += &format!("\n[{}]\nmodel = {}\nctx-size = {}\n", model.id, model.path.display(), context_for(settings, &model.id, model.header.context));
        if let Some(eyes) = &model.eyes {
            out += &format!("mmproj = {}\n", eyes.display());
        }
        match model.header.pooling {
            Some(4) => out += "reranking = true\n",
            Some(_) => out += "embedding = true\n",
            None => {}
        }
    }
    out
}

/// What one model holds: on graphics cards, and in the computer's memory.
fn held(memory: &Value) -> Option<(u64, u64)> {
    let mut out = (0, 0);
    for device in memory["devices"].as_array()? {
        let size: u64 = ["model", "context", "compute"].iter().filter_map(|k| device[*k].as_u64()).sum();
        if device["kind"] == "device" { out.0 += size } else { out.1 += size }
    }
    Some(out)
}

/// What the engine says of a model.
#[derive(Debug, Clone, Default)]
struct Seen {
    state: String,
    /// Measured by the engine before it loads: exact.
    need: Option<u64>,
    held: Option<(u64, u64)>,
}

fn seen(list: &Value) -> HashMap<String, Seen> {
    let models = list["data"].as_array().map(Vec::as_slice).unwrap_or(&[]);
    let one = |m: &Value| {
        let memory = &m["memory"];
        let state = m["status"]["value"].as_str().unwrap_or("unloaded").to_string();
        Some((m["id"].as_str()?.to_string(), Seen { need: held(&memory["min"]).map(|(a, b)| a + b), held: held(&memory["effective"]).filter(|_| state == "loaded"), state }))
    };
    models.iter().filter_map(one).collect()
}

/// The engine while it runs.
struct Up {
    /// None in tests, where a small server stands in for it.
    process: Option<Running>,
    base: String,
    key: String,
    build: String,
}

/// A download: the engine ("engine") or a model.
struct Job {
    done: Arc<AtomicU64>,
    size: u64,
    cancel: Arc<AtomicBool>,
    problem: Option<String>,
}

pub struct Local {
    dir: PathBuf,
    store: Arc<Store>,
    client: reqwest::Client,
    up: tokio::sync::Mutex<Option<Up>>,
    jobs: Mutex<BTreeMap<String, Job>>,
    models: Mutex<Vec<Model>>,
    /// When each model was last asked for.
    asked: Mutex<HashMap<String, Instant>>,
    /// What the engine measured, kept while it does not run.
    measured: Mutex<HashMap<String, u64>>,
}

#[derive(Serialize)]
struct BuildView {
    id: &'static str,
    size: u64,
    suits: bool,
}

#[derive(Serialize)]
struct ModelView {
    id: String,
    size: u64,
    services: Vec<String>,
    /// "loaded", "loading", "sleeping", "unloaded"
    state: String,
    need: u64,
    fit: Fit,
    /// How much of it is on the graphics card, and in the computer's memory.
    held: Option<(u64, u64)>,
    context: u64,
    context_most: u64,
    /// In the Hub's own folder: may be deleted from here.
    ours: bool,
}

#[derive(Serialize)]
struct ReadyView {
    id: &'static str,
    name: &'static str,
    about: &'static str,
    licence: &'static str,
    page: String,
    size: u64,
    need: u64,
    fit: Fit,
    sees: bool,
}

#[derive(Serialize)]
struct JobView {
    id: String,
    done: u64,
    size: u64,
    problem: Option<String>,
}

#[derive(Serialize)]
pub struct View {
    /// The build that is there, if any.
    installed: Option<String>,
    /// An older version of the engine than the Hub knows.
    old: bool,
    running: bool,
    machine: Machine,
    room: (u64, u64),
    builds: Vec<BuildView>,
    models: Vec<ModelView>,
    ready: Vec<ReadyView>,
    jobs: Vec<JobView>,
    settings: LocalSettings,
    folder: String,
    disk_free: Option<u64>,
    /// Folders of other programs with models in them, not used yet.
    others: Vec<(&'static str, String)>,
}

fn no(message: impl Into<String>, code: &'static str) -> UpstreamError {
    // Nothing ran: a backup may answer.
    UpstreamError::new(503, message, code, "api_error").failover(Failover::Safe)
}

impl Local {
    pub fn new(dir: PathBuf, store: Arc<Store>) -> Local {
        let local = Local {
            dir, store, client: engine::client(), up: Default::default(), jobs: Default::default(), models: Default::default(), asked: Default::default(),
            measured: Default::default(),
        };
        local.end_lost_one();
        local
    }

    fn settings(&self) -> LocalSettings {
        self.store.config().local.clone()
    }

    fn folder(&self, settings: &LocalSettings) -> PathBuf {
        if settings.downloads.is_empty() { self.dir.join("models") } else { settings.downloads.clone().into() }
    }

    /// The build that is on this computer and its program; the newest version when there are two.
    fn installed(&self, settings: &LocalSettings) -> Option<(String, PathBuf, bool)> {
        let engines = self.dir.join("engines");
        let of = |dir: PathBuf, old: bool| engine::find_program(&dir, PROGRAM).map(|p| (settings.build.clone(), p, old));
        if settings.build.is_empty() {
            return None;
        }
        of(engines.join(format!("llama-{VERSION}-{}", settings.build)), false).or_else(|| {
            let mut dirs: Vec<PathBuf> = std::fs::read_dir(&engines).ok()?.flatten().map(|e| e.path()).collect();
            dirs.retain(|d| d.file_name().is_some_and(|n| n.to_string_lossy().ends_with(&format!("-{}", settings.build))));
            dirs.sort();
            of(dirs.pop()?, true)
        })
    }

    /// Looks at the folders again, and gives programs what is new there.
    /// How many tokens a model here is given.
    pub fn context(&self, id: &str) -> Option<u64> {
        let settings = self.settings();
        self.models.lock().unwrap().iter().find(|m| m.id == id).map(|m| context_for(&settings, id, m.header.context))
    }

    pub fn refresh(&self) -> Result<(), String> {
        let settings = self.settings();
        let folders: Vec<PathBuf> = std::iter::once(self.folder(&settings)).chain(settings.folders.iter().map(PathBuf::from)).collect();
        let models = scan(&folders);
        *self.models.lock().unwrap() = models.clone();
        let installed = self.installed(&settings).is_some();
        let mut next = (*self.store.config()).clone();
        let at = next.providers.iter().position(|p| p.preset == PRESET);
        if at.is_none() && (!installed || models.is_empty()) {
            return Ok(());
        }
        let at = at.unwrap_or_else(|| {
            let id = unique_id("This computer", &next.providers.iter().map(|p| p.id.clone()).collect::<Vec<_>>());
            // The real address changes with every start: prepare() puts it in.
            next.providers.push(Provider { id, name: "This computer".into(), base_url: "http://127.0.0.1/v1".into(), kind: "llm".into(), preset: PRESET.into(), ..Default::default() });
            next.providers.len() - 1
        });
        let there: HashSet<&str> = models.iter().map(|m| m.id.as_str()).collect();
        let provider = &mut next.providers[at];
        provider.models.retain(|m| there.contains(m.id.as_str()));
        let fresh: Vec<&Model> = models.iter().filter(|m| !next.local.known.contains(&m.id)).collect();
        provider.models.extend(fresh.iter().map(|m| ModelEntry { id: m.id.clone(), services: m.services(), ..Default::default() }));
        let id = provider.id.clone();
        next.local.known = models.iter().map(|m| m.id.clone()).collect();
        next.prune_uses();
        if !fresh.is_empty() {
            next.fill_uses(Some(&id));
        }
        if next == *self.store.config() {
            return Ok(());
        }
        self.store.update(|config| {
            (config.providers, config.uses, config.local.known) = (next.providers, next.uses, next.local.known);
            Ok(())
        })
    }

    async fn ask(&self, up: &Up, path: &str, body: Option<Value>) -> Option<Value> {
        let url = format!("{}{path}", up.base);
        let request = match body {
            Some(body) => self.client.post(url).json(&body),
            None => self.client.get(url),
        };
        let response = request.bearer_auth(&up.key).timeout(Duration::from_secs(20)).send().await.ok()?;
        let raw = response.error_for_status().ok()?.bytes().await.ok()?;
        serde_json::from_slice(&raw).ok().or(Some(Value::String(String::from_utf8_lossy(&raw).into_owned())))
    }

    async fn state(&self, up: &Up) -> HashMap<String, Seen> {
        let found = seen(&self.ask(up, "/models", None).await.unwrap_or_default());
        self.measured.lock().unwrap().extend(found.iter().filter_map(|(id, s)| Some((id.clone(), s.need?))));
        found
    }

    fn need(&self, settings: &LocalSettings, model: &Model) -> u64 {
        // The engine leaves out the part that sees.
        let eyes = model.eyes.as_ref().and_then(|p| std::fs::metadata(p).ok()).map_or(0, |m| m.len());
        let context = context_for(settings, &model.id, model.header.context);
        let need = match self.measured.lock().unwrap().get(&model.id) {
            Some(measured) => measured + eyes,
            None => needs(model.size, model.header.per_token, model.header.fixed, context),
        };
        careful(settings, need)
    }

    fn room(&self, settings: &LocalSettings, machine: &Machine, build: &str, state: &HashMap<String, Seen>) -> Room {
        let ours = state.values().filter_map(|s| s.held).fold((0, 0), |sum, h| (sum.0 + h.0, sum.1 + h.1));
        Room::of(machine, build != "cpu", ours, settings.keep_card * MB, settings.keep_ram * MB)
    }

    pub async fn view(&self) -> View {
        let settings = self.settings();
        let machine = tokio::task::spawn_blocking(machine::look).await.unwrap_or_default();
        let installed = self.installed(&settings);
        let suits = suits(&machine);
        let mut running = false;
        let mut state = HashMap::new();
        // Not while it starts: that may take a minute.
        if let Ok(mut up) = self.up.try_lock() {
            up.take_if(|u| u.process.as_mut().is_some_and(|p| p.ended().is_some()));
            if let Some(up) = up.as_ref() {
                running = true;
                state = self.state(up).await;
            }
        }
        let build = installed.as_ref().map_or(suits, |i| i.0.as_str()).to_string();
        let room = self.room(&settings, &machine, &build, &state);
        let folder = self.folder(&settings);
        let models = self.models.lock().unwrap().clone();
        let view = |m: &Model| {
            let need = self.need(&settings, m);
            let now = state.get(&m.id).cloned().unwrap_or_default();
            ModelView {
                size: m.size, services: m.services(), need, held: now.held, context: context_for(&settings, &m.id, m.header.context), context_most: m.header.context,
                fit: if now.state == "loaded" { Fit::Fits } else { room.fit(need) },
                state: if now.state.is_empty() { "unloaded".into() } else { now.state },
                ours: m.path.starts_with(&folder), id: m.id.clone(),
            }
        };
        let ready = |r: &Ready| {
            let need = careful(&settings, needs(r.files(), r.per_token, r.fixed, settings.context.min(r.context)));
            ReadyView { id: r.id, name: r.name, about: r.about, licence: r.licence, page: format!("https://huggingface.co/{}", r.repo), size: r.files(), need, fit: room.fit(need), sees: r.eyes.is_some() }
        };
        let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from).unwrap_or_default();
        let others = [("LM Studio", home.join(".lmstudio").join("models"))].into_iter()
            .filter(|(_, dir)| dir.is_dir() && !settings.folders.iter().any(|f| Path::new(f) == dir));
        View {
            builds: Build::here().map(|b| BuildView { id: b.id, size: b.size(), suits: b.id == suits }).collect(),
            old: installed.as_ref().is_some_and(|i| i.2),
            installed: installed.map(|i| i.0),
            running,
            room: (room.card_free + room.card_ours, room.ram_free + room.ram_ours),
            models: models.iter().map(view).collect(),
            ready: READY.iter().filter(|r| !models.iter().any(|m| m.id == r.id)).map(ready).collect(),
            jobs: self.jobs.lock().unwrap().iter().map(|(id, j)| JobView { id: id.clone(), done: j.done.load(Ordering::Relaxed), size: j.size, problem: j.problem.clone() }).collect(),
            disk_free: machine::free_space(&folder),
            folder: folder.display().to_string(),
            others: others.map(|(name, dir)| (name, dir.display().to_string())).collect(),
            machine,
            settings,
        }
    }

    /// For the menus of the abilities, also what is turned off.
    pub fn offers(&self) -> Vec<OfferedModel> {
        let models = self.models.lock().unwrap();
        let one = |m: &Model| OfferedModel { id: m.id.clone(), free: false, services: m.services(), price: None, recommended: true, released: String::new() };
        models.iter().map(one).collect()
    }

    pub fn open_folder(&self) -> Result<PathBuf, String> {
        let folder = self.folder(&self.settings());
        std::fs::create_dir_all(&folder).map_err(|e| format!("The folder could not be made: {e}"))?;
        Ok(folder)
    }

    /// The engine, started when it does not run.
    async fn ensure<'a>(&self, up: &'a mut Option<Up>, settings: &LocalSettings) -> Result<&'a Up, String> {
        up.take_if(|u| u.process.as_mut().is_some_and(|p| p.ended().is_some()));
        if up.is_none() {
            *up = Some(self.start(settings).await?);
        }
        Ok(up.as_ref().expect("it was just started"))
    }

    async fn start(&self, settings: &LocalSettings) -> Result<Up, String> {
        let (build, program, _) = self.installed(settings).ok_or("The engine for this computer is not downloaded yet. Open Omni AI Hub, Providers, This computer.")?;
        let failed = |e: std::io::Error| format!("The engine could not start: {e}");
        let list = self.dir.join("models.ini");
        std::fs::write(&list, presets(&self.models.lock().unwrap(), settings)).map_err(failed)?;
        let port = std::net::TcpListener::bind("127.0.0.1:0").and_then(|l| l.local_addr()).map_err(failed)?.port();
        // Nothing beside our own list: not what other programs downloaded.
        let empty = self.dir.join("empty");
        std::fs::create_dir_all(&empty).map_err(failed)?;
        let sleep = if settings.rest_minutes == 0 { -1 } else { (settings.rest_minutes * 60) as i64 };
        let mut args = vec!["--host".to_string(), "127.0.0.1".into(), "--port".into(), port.to_string(), "--models-preset".into(), list.display().to_string()];
        args.extend(["--models-max".into(), "4".into(), "--models-memory-margin".into(), settings.keep_card.max(1).to_string()]);
        args.extend(["--fit-target".into(), settings.keep_card.max(1).to_string(), "--sleep-idle-seconds".into(), sleep.to_string()]);
        args.extend(["--metrics", "--no-ui", "--offline"].map(String::from));
        let (key, empty) = (new_app_key(), empty.display().to_string());
        let mut process = Running::start(&program, &args, &[("LLAMA_API_KEY", &key), ("LLAMA_CACHE", &empty), ("HF_HUB_CACHE", &empty)], &self.log())?;
        let _ = std::fs::write(self.dir.join("engine.pid"), format!("{}\n{}", process.id(), program.display()));
        let up = Up { process: None, base: format!("http://127.0.0.1:{port}"), key, build };
        let began = Instant::now();
        loop {
            if let Some(code) = process.ended() {
                return Err(format!("The engine ended at once (code {code}). Its last words are under Logs; another version of it may work."));
            }
            let health = self.client.get(format!("{}/health", up.base)).timeout(Duration::from_secs(2)).send().await;
            if health.is_ok_and(|r| r.status() == 200) {
                break;
            }
            if began.elapsed() > START_TIME {
                return Err("The engine did not start in time.".into());
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        info!("llama.cpp runs on 127.0.0.1:{port}");
        Ok(Up { process: Some(process), ..up })
    }

    fn log(&self) -> PathBuf {
        self.dir.join("engine.log")
    }

    /// Does it answer somebody right now?
    async fn busy(&self, up: &Up) -> bool {
        for (id, _) in self.state(up).await.into_iter().filter(|(_, s)| s.state == "loaded") {
            let slots = self.ask(up, &format!("/slots?model={id}&autoload=false"), None).await.unwrap_or_default();
            if slots.as_array().is_some_and(|s| s.iter().any(|s| s["is_processing"] == true)) {
                return true;
            }
        }
        false
    }

    /// Ends the engine once the answers it is writing are done; after a minute also in the middle.
    pub async fn stop(&self) {
        let mut up = self.up.lock().await;
        if let Some(running) = up.as_ref() {
            let began = Instant::now();
            while began.elapsed() < Duration::from_secs(60) && self.busy(running).await {
                tokio::time::sleep(Duration::from_millis(300)).await;
            }
        }
        up.take();
        let _ = std::fs::remove_file(self.dir.join("engine.pid"));
    }

    /// The Hub is closing: at once.
    pub fn end(&self) {
        if let Ok(mut up) = self.up.try_lock() {
            up.take();
            let _ = std::fs::remove_file(self.dir.join("engine.pid"));
        }
    }

    /// An engine whose Hub was killed. On Windows none can be left (engine.rs, job).
    fn end_lost_one(&self) {
        let file = self.dir.join("engine.pid");
        let Ok(text) = std::fs::read_to_string(&file) else { return };
        let _ = std::fs::remove_file(file);
        if let (false, Some((pid, program))) = (cfg!(windows), text.split_once('\n')) {
            let command = std::process::Command::new("ps").args(["-p", pid, "-o", "command="]).output();
            // The number may belong to another program by now.
            if command.is_ok_and(|c| String::from_utf8_lossy(&c.stdout).starts_with(program)) {
                let _ = std::process::Command::new("kill").arg(pid).status();
            }
        }
    }

    pub async fn unload(&self, model: Option<&str>) -> Result<(), String> {
        let up = self.up.lock().await;
        let Some(up) = up.as_ref() else { return Ok(()) };
        for (id, _) in self.state(up).await.iter().filter(|(id, s)| s.state != "unloaded" && model.is_none_or(|m| m == *id)) {
            self.ask(up, "/models/unload?wait=1", Some(json!({"model": id}))).await.ok_or("It could not be unloaded")?;
        }
        Ok(())
    }

    pub async fn save(&self, mut settings: LocalSettings) -> Result<(), String> {
        let before = self.settings();
        settings.care = if ["careful", "off"].contains(&settings.care.as_str()) { settings.care } else { "usual".into() };
        settings.context = settings.context.clamp(1024, 1 << 20);
        settings.contexts.values_mut().for_each(|c| *c = (*c).clamp(1024, 1 << 20));
        settings.downloads = settings.downloads.trim().into();
        settings.folders = settings.folders.iter().map(|f| f.trim().to_string()).filter(|f| !f.is_empty()).collect();
        for folder in settings.folders.iter().chain([&settings.downloads]).filter(|f| !f.is_empty()) {
            if !Path::new(folder).is_absolute() || !Path::new(folder).is_dir() {
                return Err(format!("There is no folder {folder}. Write it in full, such as {}.", if cfg!(windows) { r"D:\Models" } else { "/home/me/models" }));
            }
        }
        // Not the page's to change.
        (settings.known, settings.build) = (before.known.clone(), before.build.clone());
        if settings == before {
            return Ok(());
        }
        // The engine reads its settings only when it starts.
        let same = LocalSettings { care: settings.care.clone(), ..before.clone() } == settings;
        if settings.context != before.context || settings.contexts != before.contexts {
            self.measured.lock().unwrap().clear();
        }
        self.store.update(|config| {
            config.local = LocalSettings { known: std::mem::take(&mut config.local.known), build: std::mem::take(&mut config.local.build), ..settings };
            Ok(())
        })?;
        self.refresh()?;
        if !same {
            self.stop().await;
        }
        Ok(())
    }

    fn begin(&self, id: &str, size: u64, into: &Path) -> Result<(Arc<AtomicU64>, Arc<AtomicBool>), String> {
        // Room for the files, and a little more for the system.
        if let Some(free) = machine::free_space(into).filter(|f| *f < size + 1024 * MB) {
            return Err(format!("It needs {} on the disk, and {} are free. Free some space, or choose another folder.", gb(size + 1024 * MB), gb(free)));
        }
        let mut jobs = self.jobs.lock().unwrap();
        if jobs.get(id).is_some_and(|j| j.problem.is_none()) {
            return Err("It is being downloaded already.".into());
        }
        let job = Job { done: Default::default(), size, cancel: Default::default(), problem: None };
        let shared = (job.done.clone(), job.cancel.clone());
        jobs.insert(id.into(), job);
        Ok(shared)
    }

    fn finish(&self, id: &str, result: Result<(), String>) {
        let mut jobs = self.jobs.lock().unwrap();
        match result {
            Err(problem) if problem != "Stopped." => {
                warn!("Download of {id} failed: {problem}");
                if let Some(job) = jobs.get_mut(id) {
                    job.problem = Some(problem);
                }
            }
            _ => drop(jobs.remove(id)),
        }
    }

    /// Stops a download, or forgets one that failed.
    pub fn cancel(&self, id: &str) {
        let mut jobs = self.jobs.lock().unwrap();
        if let Some(job) = jobs.get(id) {
            job.cancel.store(true, Ordering::Relaxed);
            if job.problem.is_some() {
                jobs.remove(id);
            }
        }
    }

    /// Begins to download the engine, and answers at once.
    pub fn install(self: &Arc<Self>, build: &str) -> Result<(), String> {
        let build = Build::here().find(|b| b.id == build).ok_or("There is no such version for this computer")?;
        let engines = self.dir.join("engines");
        // Packed and unpacked, for a moment both are there.
        let (done, cancel) = self.begin("engine", build.size(), &engines)?;
        let local = self.clone();
        tauri::async_runtime::spawn(async move {
            let dir = engines.join(format!("llama-{VERSION}-{}", build.id));
            let result = engine::install(&local.client, &build.packages(), &dir, PROGRAM, &cancel, |n| done.store(n, Ordering::Relaxed)).await;
            let result = match result {
                Ok(_) => local.use_build(build.id, &dir).await,
                Err(problem) => Err(problem),
            };
            local.finish("engine", result);
        });
        Ok(())
    }

    async fn use_build(&self, build: &str, dir: &Path) -> Result<(), String> {
        self.stop().await;
        self.store.update(|config| {
            config.local.build = build.into();
            Ok(())
        })?;
        self.measured.lock().unwrap().clear();
        // One is enough: they are big, and this one works or is chosen again.
        for old in std::fs::read_dir(self.dir.join("engines")).into_iter().flatten().flatten().map(|e| e.path()) {
            if old != dir && old.file_name().is_some_and(|n| n.to_string_lossy().starts_with("llama-b")) {
                let _ = std::fs::remove_dir_all(old);
            }
        }
        self.refresh()
    }

    /// Begins to download a model, and answers at once.
    pub fn get(self: &Arc<Self>, id: &str) -> Result<(), String> {
        let ready = READY.iter().find(|r| r.id == id).ok_or("Unknown model")?;
        let folder = self.folder(&self.settings()).join(ready.id);
        let (done, cancel) = self.begin(ready.id, ready.files(), &folder)?;
        let local = self.clone();
        tauri::async_runtime::spawn(async move {
            let result = fetch(&local.client, &ready.packages(), &folder, &cancel, |n| done.store(n, Ordering::Relaxed)).await;
            let result = match result {
                Ok(()) => local.changed().await,
                Err(problem) => Err(problem),
            };
            local.finish(ready.id, result);
        });
        Ok(())
    }

    /// The models are others now: a running engine hears it without ending.
    async fn changed(&self) -> Result<(), String> {
        self.refresh()?;
        if let Some(up) = self.up.lock().await.as_ref() {
            std::fs::write(self.dir.join("models.ini"), presets(&self.models.lock().unwrap(), &self.settings())).map_err(|e| e.to_string())?;
            self.ask(up, "/models?reload=1", None).await;
        }
        Ok(())
    }

    /// Deletes the files of a model, only from the Hub's own folder.
    pub async fn delete(&self, id: &str) -> Result<(), String> {
        let folder = self.folder(&self.settings());
        let model = self.models.lock().unwrap().iter().find(|m| m.id == id).cloned().ok_or("This model is not there any more")?;
        if !model.path.starts_with(&folder) {
            return Err("This model belongs to another program. Delete it there.".into());
        }
        self.unload(Some(id)).await?;
        let shared = self.models.lock().unwrap().iter().any(|m| m.id != id && m.eyes == model.eyes);
        for file in model.parts.iter().chain(model.eyes.iter().filter(|_| !shared)) {
            std::fs::remove_file(file).map_err(|e| format!("{} could not be deleted: {e}", file.display()))?;
        }
        // Only when nothing else is in it.
        if let Some(own) = model.path.parent().filter(|p| *p != folder) {
            let _ = std::fs::remove_dir(own);
        }
        self.changed().await
    }

    /// The engine's figures in the shape of Basalt's (live.rs), so one page shows both.
    pub async fn live(&self, after: Option<u64>) -> Result<Value, String> {
        let machine = tokio::task::spawn_blocking(machine::look).await.unwrap_or_default();
        let (mut slots, mut names, mut speed, mut running, mut waiting) = (Vec::new(), Vec::new(), 0.0, 0.0, 0.0);
        let mut on = false;
        if let Ok(up) = self.up.try_lock() {
            if let Some(up) = up.as_ref() {
                on = true;
                for (id, _) in self.state(up).await.into_iter().filter(|(_, s)| s.state == "loaded") {
                    let of = |what: &str| format!("/{what}?model={id}&autoload=false");
                    let (metrics, places) = (of("metrics"), of("slots"));
                    let (figures, list) = tokio::join!(self.ask(up, &metrics, None), self.ask(up, &places, None));
                    let figures = figures.unwrap_or_default();
                    let number = |name: &str| figures.as_str().and_then(|t| t.lines().find_map(|l| l.strip_prefix(name)?.trim().parse::<f64>().ok())).unwrap_or(0.0);
                    speed += number("llamacpp:predicted_tokens_seconds ");
                    running += number("llamacpp:requests_processing ");
                    waiting += number("llamacpp:requests_deferred ");
                    slots.extend(list.as_ref().and_then(Value::as_array).into_iter().flatten().map(|s| json!({
                        "id": format!("{} of {id}", s["id"]), "state": if s["is_processing"] == true { "answering" } else { "idle" },
                        "ctx_used": s["n_prompt_tokens"], "n_ctx": s["n_ctx"]})));
                    names.push(id);
                }
            }
        }
        let state = match (on, names.is_empty(), running > 0.0) {
            (false, ..) => "not started",
            (_, true, _) => "nothing loaded",
            (_, _, true) => "answering",
            _ => "ready",
        };
        let used = |total: u64, free: Option<u64>| free.map(|f| total.saturating_sub(f));
        let gpus: Vec<Value> = machine.cards.iter().enumerate().map(|(i, c)| json!({
            "index": i, "util": c.busy, "temp": c.heat, "power": c.power, "mem_total": c.total, "mem_used": used(c.total, c.free)})).collect();
        let static_gpus: Vec<Value> = machine.cards.iter().enumerate().map(|(i, c)| json!({"index": i, "name": c.name})).collect();
        Ok(json!({
            "metrics": {
                "engine": {"model": if names.is_empty() { "This computer".into() } else { names.join(", ") }},
                "live": {"state": state, "tok_s": speed, "slots": {"active": running, "queue_depth": waiting}},
                "hardware": {"gpus": gpus, "ram_total": machine.ram_total, "ram_used": used(machine.ram_total, Some(machine.ram_free))},
                "hardware_static": {"gpus": static_gpus},
            },
            "slots": slots,
            "logs": log_lines(&self.log(), after),
        }))
    }
}

fn careful(settings: &LocalSettings, need: u64) -> u64 {
    if settings.care == "careful" { need + need / 7 } else { need }
}

/// The files of a model, each under another name until it is whole.
async fn fetch(client: &reqwest::Client, files: &[(String, Package)], folder: &Path, cancel: &AtomicBool, seen: impl Fn(u64)) -> Result<(), String> {
    let disk = |e: std::io::Error| format!("The file could not be saved: {e}");
    std::fs::create_dir_all(folder).map_err(disk)?;
    let mut before = 0;
    for (name, package) in files {
        let (part, whole) = (folder.join(format!("{name}.part")), folder.join(name));
        if std::fs::metadata(&whole).map_or(0, |m| m.len()) != package.size {
            let result = engine::download(client, package, &part, cancel, |n| seen(before + n)).await;
            if result.is_err() {
                let _ = std::fs::remove_dir(folder);
            }
            result?;
            std::fs::rename(&part, &whole).map_err(disk)?;
        }
        before += package.size;
        seen(before);
    }
    Ok(())
}

/// The last lines of the engine's log, numbered as Basalt does it.
fn log_lines(path: &Path, after: Option<u64>) -> Value {
    let text = std::fs::read(path).map(|raw| String::from_utf8_lossy(&raw).into_owned()).unwrap_or_default();
    let began = std::fs::metadata(path).and_then(|m| m.created()).ok().and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok()).map_or(0.0, |d| d.as_secs_f64());
    let all: Vec<&str> = text.lines().collect();
    // A new start begins a new file.
    let from = after.filter(|a| *a <= all.len() as u64).map_or(all.len().saturating_sub(200), |a| a as usize);
    let line = |(i, text): (usize, &&str)| {
        // "0.02.663.744 I srv  load: …", behind "[port]" when one of its models says it
        let own = if text.starts_with('[') { text.split_once("] ").map_or(*text, |(_, t)| t) } else { text };
        let (time, rest) = own.split_once(' ').unwrap_or(("", own));
        let parts: Vec<f64> = time.split('.').filter_map(|p| p.parse().ok()).collect();
        let (seconds, rest) = if parts.len() == 4 { (parts[0] * 60.0 + parts[1] + parts[2] / 1000.0, rest) } else { (0.0, own) };
        let level = match rest.get(..2) {
            Some("W ") => "warn",
            Some("E ") => "err",
            _ => "info",
        };
        // Its models count their own time from their own start.
        let at = if text.starts_with('[') { Value::Null } else { json!(began + seconds) };
        json!({"id": i + 1, "t": at, "src": "llama.cpp", "lvl": level, "msg": rest.trim()})
    };
    json!({"lines": all.iter().enumerate().skip(from).take(500).map(line).collect::<Vec<_>>(), "last": all.len()})
}

/// Before a request to a model of ours: starts the engine, makes room, refuses what does not fit.
pub async fn prepare(state: &AppState, target: &mut Target) -> Result<(), UpstreamError> {
    let local = state.local.get().ok_or_else(|| no("The models on this computer answer only while Omni AI Hub is open.", "local_not_running"))?;
    let first = local.ready(target).await;
    // ComfyUI keeps its models on the card after a picture: it gives the room back, once.
    if let (Err(error), Some(comfy)) = (&first, state.comfy.get()) {
        let provider = state.store.config().providers.iter().find(|p| p.preset == crate::comfy::PRESET).cloned();
        if let (true, Some(provider)) = (error.code == "model_too_big" && !comfy.is_working(), provider) {
            comfy.free(&provider).await;
            tokio::time::sleep(std::time::Duration::from_millis(1500)).await;
            return local.ready(target).await;
        }
    }
    if let (Err(error), Some(paint)) = (&first, state.paint.get()) {
        if error.code == "model_too_big" && !paint.is_working() {
            paint.rest().await;
            return local.ready(target).await;
        }
    }
    first
}

impl Local {
    async fn ready(&self, target: &mut Target) -> Result<(), UpstreamError> {
        let settings = self.settings();
        if settings.paused {
            return Err(no("Gaming mode is on: no model runs on this computer. Turn it off in Omni AI Hub, Providers, This computer.", "local_paused"));
        }
        let model = self.models.lock().unwrap().iter().find(|m| m.id == target.model).cloned();
        let model = model.ok_or_else(|| no(format!("The file of \"{}\" is not on this computer any more.", target.model), "model_not_found"))?;
        let mut guard = self.up.lock().await;
        let up = self.ensure(&mut guard, &settings).await.map_err(|problem| no(problem, "local_not_running"))?;
        let now = self.state(up).await;
        if !now.get(&model.id).is_some_and(|s| s.state == "loaded") {
            let machine = tokio::task::spawn_blocking(machine::look).await.unwrap_or_default();
            let room = self.room(&settings, &machine, &up.build, &now);
            let need = self.need(&settings, &model);
            let fit = room.fit(need);
            if settings.care != "off" && matches!(fit, Fit::TooBig | Fit::Busy) {
                return Err(no(too_big(&model.id, need, &room, fit), "model_too_big"));
            }
            // On a graphics card the engine makes room itself, in the computer's memory it does not.
            if room.card_total == 0 && fit != Fit::Fits {
                self.make_room(up, &now, &room, need).await;
            }
        }
        self.asked.lock().unwrap().insert(model.id, Instant::now());
        (target.provider.base_url, target.key) = (format!("{}/v1", up.base), up.key.clone());
        Ok(())
    }

    /// Unloads the models that rested longest until this one fits.
    async fn make_room(&self, up: &Up, now: &HashMap<String, Seen>, room: &Room, need: u64) {
        let asked = self.asked.lock().unwrap().clone();
        let mut loaded: Vec<(&String, u64)> = now.iter().filter_map(|(id, s)| s.held.map(|h| (id, h.0 + h.1))).collect();
        loaded.sort_by_key(|(id, _)| asked.get(*id).copied());
        let mut free = room.ram_free;
        for (id, size) in loaded {
            if free >= need {
                break;
            }
            self.ask(up, "/models/unload?wait=1", Some(json!({"model": id}))).await;
            free += size;
        }
    }
}

fn too_big(id: &str, need: u64, room: &Room, fit: Fit) -> String {
    let free = if room.card_total > 0 {
        format!("{} on the graphics card and {} in the computer's memory", gb(room.card_free + room.card_ours), gb(room.ram_free + room.ram_ours))
    } else {
        format!("{} of memory", gb(room.ram_free + room.ram_ours))
    };
    let help = if fit == Fit::Busy { "Close other programs, or choose a smaller model or a shorter context." } else { "Choose a smaller model or a shorter context." };
    format!("\"{id}\" needs about {}, and it may use {free}. {help} How strict this is, is set in Omni AI Hub, Providers, This computer.", gb(need))
}

#[cfg(test)]
#[path = "local_tests.rs"]
mod tests;
