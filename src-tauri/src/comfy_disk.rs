//! The model files of a copy of ComfyUI, read from the disk: it does not have to run for this.
//! It keeps models in its own folder and in those its settings name (extra_model_paths.yaml).

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use crate::comfy_recipes::Files;

/// The files ComfyUI lists, https://github.com/comfyanonymous/ComfyUI/blob/master/folder_paths.py
const ENDINGS: [&str; 9] = ["safetensors", "sft", "ckpt", "pt", "pt2", "pth", "bin", "pkl", "gguf"];
/// Deeper than people sort their models, and an end for folders that lead to themselves.
const DEEPEST: usize = 6;

/// The old names of two folders.
fn today(folder: &str) -> &str {
    match folder {
        "unet" => "diffusion_models",
        "clip" => "text_encoders",
        same => same,
    }
}

/// Which folder of models lies where, by one settings file. Only what such a file holds is understood, not all of YAML.
fn places(text: &str, beside: &Path) -> Vec<(String, PathBuf)> {
    let bare = |s: &str| s.trim().trim_matches(['\'', '"']).to_string();
    let mut found = Vec::new();
    let mut section: Vec<(String, String)> = Vec::new();
    let mut close = |section: &mut Vec<(String, String)>| {
        let base = section.iter().find(|(k, _)| k == "base_path").map(|(_, v)| match v.strip_prefix('~') {
            Some(rest) => std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from).unwrap_or_default().join(rest.trim_start_matches(['/', '\\'])),
            None => beside.join(v),
        });
        for (key, value) in section.drain(..).filter(|(k, v)| k != "base_path" && k != "is_default" && !v.is_empty()) {
            found.push((today(&key).to_string(), base.as_deref().unwrap_or(beside).join(value)));
        }
    };
    // A key with "|" is followed by one folder a line, further in than the key.
    let mut many: Option<(String, usize)> = None;
    for line in text.lines() {
        let inside = line.trim();
        if inside.is_empty() || inside.starts_with('#') {
            continue;
        }
        let depth = line.len() - line.trim_start().len();
        if let Some((key, _)) = many.as_ref().filter(|(_, of)| depth > *of) {
            section.push((key.clone(), bare(inside)));
            continue;
        }
        many = None;
        if depth == 0 {
            close(&mut section);
            continue;
        }
        let Some((key, value)) = inside.split_once(": ").or_else(|| inside.strip_suffix(':').map(|k| (k, ""))) else { continue };
        let value = value.split(" #").next().unwrap_or_default();
        if value.trim().starts_with(['|', '>']) {
            many = Some((bare(key), depth));
        } else {
            section.push((bare(key), bare(value)));
        }
    }
    close(&mut section);
    found
}

pub fn is_model(path: &Path) -> bool {
    path.extension().is_some_and(|e| ENDINGS.iter().any(|known| e.eq_ignore_ascii_case(known)))
}

fn walk(root: &Path, dir: &Path, deep: usize, found: &mut BTreeSet<String>) {
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            if deep < DEEPEST {
                walk(root, &path, deep + 1, found);
            }
        } else if is_model(&path) {
            found.extend(path.strip_prefix(root).ok().map(|p| p.to_string_lossy().into_owned()));
        }
    }
}

fn named(settings: &[PathBuf]) -> Vec<(String, PathBuf)> {
    settings.iter().filter_map(|file| Some(places(&std::fs::read_to_string(file).ok()?, file.parent()?))).flatten().collect()
}

/// The names of all model files, whatever folder they are in.
pub fn names(models: &[PathBuf], settings: &[PathBuf]) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    for dir in models.iter().cloned().chain(named(settings).into_iter().map(|(_, dir)| dir)) {
        walk(&dir, &dir, 0, &mut found);
    }
    found.into_iter().map(|f| f.rsplit(['/', '\\']).next().unwrap_or_default().to_string()).collect()
}

/// The LoRAs, with where each lies.
pub fn loras(models: &[PathBuf], settings: &[PathBuf]) -> Vec<(String, Option<PathBuf>)> {
    let mut all = std::collections::BTreeMap::new();
    for dir in models.iter().map(|m| m.join("loras")).chain(named(settings).into_iter().filter(|(name, _)| name == "loras").map(|(_, dir)| dir)) {
        let mut found = BTreeSet::new();
        walk(&dir, &dir, 0, &mut found);
        for name in found {
            let path = dir.join(&name);
            all.entry(name).or_insert(Some(path));
        }
    }
    all.into_iter().collect()
}

fn dirs_of(folder: &str, models: &[PathBuf], more: &[(String, PathBuf)]) -> Vec<PathBuf> {
    let own = models.iter().flat_map(|m| [folder, "unet", "clip"].into_iter().filter(|f| today(f) == folder).map(|f| m.join(f)));
    own.chain(more.iter().filter(|(name, _)| name == folder).map(|(_, dir)| dir.clone())).collect()
}

fn in_folder(folder: &str, models: &[PathBuf], more: &[(String, PathBuf)]) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    for dir in dirs_of(folder, models, more) {
        walk(&dir, &dir, 0, &mut found);
    }
    found
}

/// The whole models, each with where it lies. One that is there twice comes twice.
pub fn models_at(models: &[PathBuf], settings: &[PathBuf]) -> Vec<(String, PathBuf)> {
    let more = named(settings);
    let mut all = std::collections::BTreeMap::new();
    for dir in ["checkpoints", "diffusion_models"].iter().flat_map(|f| dirs_of(f, models, &more)) {
        let mut found = BTreeSet::new();
        walk(&dir, &dir, 0, &mut found);
        all.extend(found.into_iter().map(|name| (dir.join(&name), name)));
    }
    all.into_iter().map(|(path, name)| (name, path)).collect()
}

/// Text encoders and VAEs, each with where it lies: what it is, its name, its place.
pub fn parts_at(models: &[PathBuf], settings: &[PathBuf]) -> Vec<(&'static str, String, PathBuf)> {
    let more = named(settings);
    let mut all = std::collections::BTreeMap::new();
    for (folder, kind) in [("text_encoders", "text encoder"), ("vae", "VAE")] {
        for dir in dirs_of(folder, models, &more) {
            let mut found = BTreeSet::new();
            walk(&dir, &dir, 0, &mut found);
            all.extend(found.into_iter().map(|name| (dir.join(&name), (kind, name))));
        }
    }
    all.into_iter().map(|(path, (kind, name))| (kind, name, path)).collect()
}

/// All workflows in this folder, as text.
pub fn texts(folder: &Path, deep: usize) -> String {
    std::fs::read_dir(folder).into_iter().flatten().flatten().map(|e| e.path()).map(|path| match path.is_dir() {
        true if deep < 4 => texts(&path, deep + 1),
        false if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("json")) => std::fs::read_to_string(path).unwrap_or_default(),
        _ => String::new(),
    }).collect()
}

/// What lies in each of these folders, without the folders inside them.
pub fn by_folder(folders: &BTreeSet<String>, models: &[PathBuf], settings: &[PathBuf]) -> std::collections::BTreeMap<String, BTreeSet<String>> {
    let more = named(settings);
    folders.iter().map(|f| (f.clone(), in_folder(f, models, &more).into_iter().map(|n| n.rsplit(['/', '\\']).next().unwrap_or_default().to_string()).collect())).collect()
}

/// `models`: its own folders of models; `settings`: the files that name more of them.
pub fn files(models: &[PathBuf], settings: &[PathBuf]) -> Files {
    let more = named(settings);
    let of = |folder: &str| in_folder(folder, models, &more).into_iter().collect::<Vec<_>>();
    Files { checkpoints: of("checkpoints"), diffusion: of("diffusion_models"), encoders: of("text_encoders"), vaes: of("vae"), loras: of("loras") }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn models_are_found_in_its_own_folder_and_in_those_its_settings_name() {
        let dir = std::env::temp_dir().join(format!("hub-disk-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for file in ["own/diffusion_models/a.safetensors", "own/unet/old.gguf", "own/vae/put_vae_here", "shared/diffusion_models/flux/klein.safetensors",
            "shared/clip/words.safetensors", "shared/loras/one.safetensors", "shared/more loras/two.safetensors", "beside/checkpoints/c.ckpt"] {
            let path = dir.join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, "x").unwrap();
        }
        // The two ways Comfy Desktop writes it, and one by hand.
        let settings = format!("# made by a program\nfirst.one:\n  base_path: '{}'\n  is_default: true\n  'diffusion_models': 'diffusion_models/'\n  'loras': |-\n    loras/\n    more loras/\n  clip: clip\n\nby_hand:\n    checkpoints: beside/checkpoints # here\n",
            dir.join("shared").display());
        std::fs::write(dir.join("extra.yaml"), settings).unwrap();
        let found = files(&[dir.join("own")], &[dir.join("extra.yaml"), dir.join("not there.yaml")]);
        std::fs::remove_dir_all(&dir).unwrap();
        let inner = Path::new("flux").join("klein.safetensors").to_string_lossy().into_owned();
        assert_eq!(found.diffusion, ["a.safetensors".to_string(), inner, "old.gguf".into()]);
        assert_eq!(found.encoders, ["words.safetensors"]);
        assert_eq!(found.loras, ["one.safetensors", "two.safetensors"]);
        assert_eq!(found.checkpoints, ["c.ckpt"]);
        assert!(found.vaes.is_empty(), "a note that says what to put there is no model");
    }
}
