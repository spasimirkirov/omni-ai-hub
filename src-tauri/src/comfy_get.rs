//! Files for ComfyUI: ready sets (a model with its text encoder and VAE) the user can download,
//! on the page of ComfyUI or from the chat. Nothing that is there is overwritten.

use std::collections::BTreeMap;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex};

use serde::{Deserialize, Serialize};

use crate::comfy_recipes::{id_of, Files};
use crate::engine::{self, Package};
use crate::machine::{self, Machine};

const GB: u64 = 1 << 30;

#[derive(Debug, Clone, Deserialize)]
pub struct Pack {
    pub id: String,
    pub name: String,
    pub good_for: String,
    /// Changes pictures too.
    pub changes: bool,
    /// Makes videos, not pictures.
    #[serde(default)]
    pub video: bool,
    pub license: String,
    pub page: String,
    /// What stable-diffusion.cpp calls this kind (paint.rs); not for ComfyUI.
    #[serde(default)]
    pub recipe: String,
    pub files: Vec<File>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct File {
    pub folder: String,
    pub name: String,
    pub url: String,
    pub size: u64,
    pub sha256: String,
}

pub static PACKS: LazyLock<Vec<Pack>> = LazyLock::new(|| serde_json::from_str(include_str!("../comfy_models.json")).expect("comfy_models.json is valid"));

/// One set, as the page and the chat see it.
#[derive(Debug, Clone, Serialize)]
pub struct Offer {
    pub id: String,
    /// The name programs use once it is there.
    pub model: String,
    pub name: String,
    pub good_for: String,
    pub changes: bool,
    pub video: bool,
    pub license: String,
    pub page: String,
    pub size: u64,
    /// Bytes still to download; 0 = it is there.
    pub missing: u64,
    /// "fits", "slower" (part of it waits in the computer's memory) or "too_big".
    pub fit: &'static str,
}

/// ComfyUI loads the parts one after another, so the biggest one decides.
pub fn fit(pack: &Pack, machine: &Machine) -> &'static str {
    let biggest = pack.files.iter().map(|f| f.size).max().unwrap_or(0);
    let card = if machine.shared { machine.ram_total * 7 / 10 } else { machine.cards.iter().map(|c| c.total).max().unwrap_or(0) };
    let ram = if machine.shared { 0 } else { machine.ram_total * 7 / 10 };
    match biggest + GB * 3 / 2 {
        need if need <= card => "fits",
        need if card > 0 && need <= card + ram => "slower",
        _ => "too_big",
    }
}

fn is_there(file: &File, seen: Option<&Files>, models: Option<&Path>) -> bool {
    let list = seen.and_then(|s| match file.folder.as_str() {
        "checkpoints" => Some(&s.checkpoints),
        "diffusion_models" => Some(&s.diffusion),
        "text_encoders" => Some(&s.encoders),
        "vae" => Some(&s.vaes),
        "loras" => Some(&s.loras),
        _ => None,
    });
    let listed = list.is_some_and(|l| l.iter().any(|f| f.rsplit(['/', '\\']).next() == Some(&file.name)));
    listed || models.is_some_and(|m| m.join(&file.folder).join(&file.name).is_file())
}

pub fn offers(packs: &[Pack], seen: Option<&Files>, models: Option<&Path>, machine: &Machine) -> Vec<Offer> {
    packs.iter().map(|p| Offer {
        id: p.id.clone(), model: id_of(&p.files[0].name), name: p.name.clone(), good_for: p.good_for.clone(), changes: p.changes, video: p.video, license: p.license.clone(), page: p.page.clone(),
        size: p.files.iter().map(|f| f.size).sum(), missing: p.files.iter().filter(|f| !is_there(f, seen, models)).map(|f| f.size).sum(), fit: fit(p, machine),
    }).collect()
}

#[derive(Default)]
struct Job {
    done: Arc<AtomicU64>,
    size: u64,
    cancel: Arc<AtomicBool>,
    problem: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct JobView {
    pub id: String,
    pub done: u64,
    pub size: u64,
    pub problem: Option<String>,
}

#[derive(Default)]
pub struct Downloads(Mutex<BTreeMap<String, Job>>);

impl Downloads {
    pub fn view(&self) -> Vec<JobView> {
        self.0.lock().unwrap().iter().map(|(id, j)| JobView { id: id.clone(), done: j.done.load(Ordering::Relaxed), size: j.size, problem: j.problem.clone() }).collect()
    }

    /// Stops a download, or forgets one that failed.
    pub fn cancel(&self, id: &str) {
        let mut jobs = self.0.lock().unwrap();
        let Some(job) = jobs.get(id) else { return };
        job.cancel.store(true, Ordering::Relaxed);
        if job.problem.is_some() {
            jobs.remove(id);
        }
    }

    /// Downloads what is missing of a set into the models folder, and ends when it is there.
    pub async fn get(&self, pack: &Pack, seen: Option<&Files>, models: &Path) -> Result<(), String> {
        let files: Vec<&File> = pack.files.iter().filter(|f| !is_there(f, seen, Some(models))).collect();
        // Never over another file of the user.
        if let Some(other) = files.iter().find(|f| models.join(&f.folder).join(&f.name).exists()) {
            return Err(format!("Another file named {} is in the folder {} already.", other.name, other.folder));
        }
        let size = files.iter().map(|f| f.size).sum();
        // What an earlier try left does not need room again.
        let begun: u64 = files.iter().filter_map(|f| std::fs::metadata(part_of(models, f)).ok()).map(|m| m.len()).sum();
        let room = size - begun.min(size);
        self.run_with(&pack.id, size, room, models, |cancel, done| async move { fetch(&files, models, &cancel, &done).await }).await
    }

    /// A download by another name, such as an engine: seen, stopped and remembered like the sets.
    pub async fn run<F: Future<Output = Result<(), String>>>(&self, id: &str, size: u64, into: &Path, job: impl FnOnce(Arc<AtomicBool>, Arc<AtomicU64>) -> F) -> Result<(), String> {
        self.run_with(id, size, size, into, job).await
    }

    async fn run_with<F: Future<Output = Result<(), String>>>(&self, id: &str, size: u64, room: u64, into: &Path, job: impl FnOnce(Arc<AtomicBool>, Arc<AtomicU64>) -> F) -> Result<(), String> {
        let need = room + 2 * GB;
        if let Some(free) = machine::free_space(into).filter(|f| *f < need && size > 0) {
            return Err(format!("It needs {:.1} GB on the disk, and {:.1} GB are free.", need as f64 / GB as f64, free as f64 / GB as f64));
        }
        let (done, cancel) = {
            let mut jobs = self.0.lock().unwrap();
            if jobs.get(id).is_some_and(|j| j.problem.is_none()) {
                return Err("It is being downloaded already.".into());
            }
            let new = Job { size, ..Default::default() };
            let shared = (new.done.clone(), new.cancel.clone());
            jobs.insert(id.into(), new);
            shared
        };
        let result = job(cancel, done).await;
        let mut jobs = self.0.lock().unwrap();
        match &result {
            Err(problem) if problem != "Stopped." => {
                if let Some(job) = jobs.get_mut(id) {
                    job.problem = Some(problem.clone());
                }
            }
            _ => drop(jobs.remove(id)),
        }
        result
    }
}

/// ComfyUI does not show files with this ending.
fn part_of(models: &Path, file: &File) -> PathBuf {
    models.join(&file.folder).join(format!("{}.part", file.name))
}

async fn fetch(files: &[&File], models: &Path, cancel: &AtomicBool, done: &AtomicU64) -> Result<(), String> {
    let client = engine::client();
    let mut before = 0;
    for file in files {
        let (part, whole) = (part_of(models, file), models.join(&file.folder).join(&file.name));
        let disk = |e: std::io::Error| format!("{} could not be saved: {e}", file.name);
        std::fs::create_dir_all(models.join(&file.folder)).map_err(disk)?;
        let package = Package { url: file.url.clone(), size: file.size, sha256: file.sha256.clone() };
        engine::download(&client, &package, &part, cancel, |n| done.store(before + n, Ordering::Relaxed)).await?;
        if whole.exists() {
            let _ = std::fs::remove_file(&part);
        } else {
            std::fs::rename(&part, &whole).map_err(disk)?;
        }
        before += file.size;
        done.store(before, Ordering::Relaxed);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::comfy_recipes::{offered, workflow, Wish};
    use crate::machine::Card;

    #[test]
    fn every_set_is_whole_and_can_make_pictures() {
        for pack in PACKS.iter() {
            let names = |folder: &str| pack.files.iter().filter(|f| f.folder == folder).map(|f| f.name.clone()).collect::<Vec<_>>();
            let files = Files { checkpoints: names("checkpoints"), diffusion: names("diffusion_models"), encoders: names("text_encoders"), vaes: names("vae"), loras: names("loras") };
            let id = id_of(&pack.files[0].name);
            assert_eq!(offered(&files), (if pack.video { vec![] } else { vec![id.clone()] }, vec![]), "{}", pack.id);
            assert_eq!(crate::comfy_recipes::films(&files), if pack.video { vec![id.clone()] } else { vec![] });
            let wish = Wish { prompt: "x".into(), width: 1024, height: 1024, pictures: vec!["a.png".into()], ..Default::default() };
            assert_eq!(workflow(&id, &files, &wish).is_ok(), pack.changes, "{}", pack.id);
            for file in &pack.files {
                assert!(file.url.starts_with("https://huggingface.co/") && file.url.ends_with(&file.name) && !file.url.contains("/main/"), "{}", file.name);
                assert!(file.sha256.len() == 64 && file.size > 100_000_000 && file.name.ends_with(".safetensors"));
            }
        }
    }

    #[test]
    fn it_says_what_fits_and_what_is_still_missing() {
        let machine = |card: u64, ram: u64| Machine { ram_total: ram * GB, cards: if card > 0 { vec![Card { total: card * GB, ..Default::default() }] } else { vec![] }, ..Default::default() };
        let fits = |m: &Machine| offers(&PACKS, None, None, m).into_iter().map(|o| (o.id, o.fit)).collect::<BTreeMap<_, _>>();
        let big = fits(&machine(16, 64));
        assert_eq!((big["z-image-turbo"], big["qwen-image-edit-2511"]), ("fits", "slower"));
        assert_eq!(fits(&machine(4, 8))["qwen-image-edit-2511"], "too_big");
        assert_eq!(fits(&machine(0, 64))["sdxl"], "too_big");
        // The text encoder of one set serves the other.
        let seen = Files { encoders: vec!["sub\\qwen_3_4b.safetensors".into()], ..Default::default() };
        let klein = offers(&PACKS, Some(&seen), None, &machine(16, 64)).into_iter().find(|o| o.id == "flux2-klein-4b").unwrap();
        assert_eq!(klein.size - klein.missing, 8044982048);
    }

    #[tokio::test]
    async fn only_what_is_missing_is_downloaded_and_checked() {
        let app = axum::Router::new().route("/{name}", axum::routing::get(|| async { "weights" }));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, app).await });
        let models = std::env::temp_dir().join(format!("omni-get-{}", rand::random::<u64>()));
        std::fs::create_dir_all(models.join("vae")).unwrap();
        std::fs::write(models.join("vae/v.safetensors"), "mine").unwrap();
        let file = |folder: &str, name: &str, content: &str| File { folder: folder.into(), name: name.into(), url: format!("{base}/{name}"), size: 7, sha256: engine::sha256(content.as_bytes()) };
        let mut pack = Pack { files: vec![file("loras", "a.safetensors", "weights"), file("vae", "v.safetensors", "weights")], ..PACKS[0].clone() };
        let downloads = Downloads::default();
        downloads.get(&pack, None, &models).await.unwrap();
        assert_eq!(std::fs::read(models.join("loras/a.safetensors")).unwrap(), b"weights");
        assert_eq!(std::fs::read(models.join("vae/v.safetensors")).unwrap(), b"mine", "a file of the user stays");
        pack.files = vec![file("loras", "b.safetensors", "other")];
        assert!(downloads.get(&pack, None, &models).await.is_err());
        assert!(!models.join("loras/b.safetensors").exists() && !models.join("loras/b.safetensors.part").exists());
        assert!(downloads.view()[0].problem.is_some());
        downloads.cancel(&pack.id);
        assert!(downloads.view().is_empty());
        std::fs::remove_dir_all(models).unwrap();
    }
}
