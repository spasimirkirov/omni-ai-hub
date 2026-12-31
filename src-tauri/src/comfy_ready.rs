//! Workflows that are set up with one press: what one needs, from where, and what is here already.
//! ComfyUI brings its own (github.com/Comfy-Org/workflow_templates, MIT), and each of them says in its
//! nodes where its files are; a workflow of the user often says it too.
//! https://docs.comfy.org/specs/workflow_json

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::comfy_flows::{self, nodes, on};
use crate::comfy_get::{fit_size, File, Pack};
use crate::machine::Machine;

/// A file a workflow names, with the address it gives for it.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Need {
    pub folder: String,
    pub name: String,
    pub url: String,
}

pub fn plain(part: &str) -> bool {
    !part.is_empty() && !part.starts_with('.') && part.chars().all(|c| c.is_ascii_alphanumeric() || "-_.()+".contains(c))
}

/// Only what cannot hold a program, and only into a folder of models.
fn is_safe(need: &Need) -> bool {
    need.folder.split('/').all(plain) && plain(&need.name) && [".safetensors", ".gguf"].iter().any(|e| need.name.ends_with(e)) && crate::address::is_file(&need.url)
}

/// What the nodes that are on ask for. An address that is not taken is left out: the file then counts as not found.
pub fn needs(flow: &Value) -> Vec<Need> {
    let text = |v: &Value| v.as_str().unwrap_or_default().to_string();
    let all: BTreeSet<Need> = nodes(flow).into_iter().filter(|n| on(n)).flat_map(|n| n["properties"]["models"].as_array()).chain(flow["models"].as_array()).flatten()
        .map(|m| Need { folder: text(&m["directory"]), name: text(&m["name"]), url: text(&m["url"]) }).filter(is_safe).collect();
    let mut seen = BTreeSet::new();
    all.into_iter().filter(|n| seen.insert((n.folder.clone(), n.name.clone()))).collect()
}

/// Also those it only names, when it is known where they are. The rest: (folder, name), and only the user can get them.
pub fn all_needs(flow: &Value, known: &BTreeMap<String, String>) -> (Vec<Need>, Vec<(String, String)>) {
    let mut told = needs(flow);
    let mut unknown = Vec::new();
    for (folder, name) in crate::comfy_market::named_files(flow) {
        if told.iter().any(|n| n.name == name) {
            continue;
        }
        match known.get(&name).map(|url| Need { folder: folder.clone(), name: name.clone(), url: url.clone() }).filter(is_safe) {
            Some(need) => told.push(need),
            None => unknown.push((folder, name)),
        }
    }
    (told, unknown)
}

/// Kinds of nodes that ComfyUI does not have here.
fn strange(flow: &Value, info: &Value) -> BTreeSet<String> {
    let inner: BTreeSet<&str> = flow["definitions"]["subgraphs"].as_array().into_iter().flatten().filter_map(|s| s["id"].as_str()).collect();
    nodes(flow).into_iter().filter(|n| on(n)).filter_map(|n| n["type"].as_str())
        .filter(|t| !comfy_flows::is_only_drawn(t) && !inner.contains(t) && info.get(*t).is_none()).map(String::from).collect()
}

/// Something the Hub cannot give a workflow: only words and pictures go in.
fn asks_for_more(flow: &Value) -> bool {
    // The second output of LoadImage is what was painted over by hand.
    let painted = |n: &Value| n["type"] == "LoadImage" && n["outputs"][1]["links"].as_array().is_some_and(|l| !l.is_empty());
    nodes(flow).into_iter().filter(|n| on(n)).any(|n| painted(n) || matches!(n["type"].as_str(), Some("LoadVideo" | "LoadAudio" | "LoadImageMask" | "Load3D" | "VHS_LoadVideo" | "VHS_LoadVideoPath" | "VHS_LoadAudio" | "VHS_LoadAudioUpload" | "VHS_LoadImages")))
}

pub fn pictures(flow: &Value) -> usize {
    nodes(flow).into_iter().filter(|n| on(n) && n["type"] == "LoadImage").count()
}

/// Stands in a saved workflow where a picture must be given.
pub const PICTURE: &str = "%picture%";

/// The choices of a field, whichever way ComfyUI writes them.
fn choices(about: &Value) -> Option<&Vec<Value>> {
    about[0].as_array().or_else(|| about[1]["options"].as_array())
}

/// Fits a workflow for programs to this ComfyUI: a file in a folder of its own has a longer name here, and
/// a picture of an example is not here. Gives the files that are still missing.
pub fn settle(graph: &mut Value, info: &Value) -> Vec<String> {
    let last = |v: &str| v.rsplit(['/', '\\']).next().unwrap_or_default().to_string();
    let mut missing = Vec::new();
    for node in graph.as_object_mut().into_iter().flat_map(|g| g.values_mut()) {
        let class = node["class_type"].as_str().unwrap_or_default().to_string();
        let Some(inputs) = node["inputs"].as_object_mut() else { continue };
        for (name, value) in inputs.iter_mut() {
            let Some(text) = value.as_str() else { continue };
            let Some(there) = ["required", "optional"].iter().find_map(|part| choices(&info[&class]["input"][*part][name])) else { continue };
            if there.iter().any(|c| c == text) {
                continue;
            }
            if class == "LoadImage" {
                *value = json!(PICTURE);
            } else if crate::comfy_disk::is_model(Path::new(text)) {
                match there.iter().filter_map(Value::as_str).find(|c| last(c) == last(text)) {
                    Some(same) => *value = json!(same),
                    None => missing.push(last(text)),
                }
            }
        }
    }
    missing
}

/// Turns on what makes it several times quicker: the workflow brings the file for it, but mostly leaves it off.
pub fn hurry(graph: &mut Value) {
    let quick = |title: &str| {
        let title = title.to_lowercase();
        title.contains("lora") && ["4step", "4 step", "8step", "8 step", "lightning", "turbo", "distil", "distll", "lightx2v"].iter().any(|w| title.contains(w))
    };
    for node in graph.as_object_mut().into_iter().flat_map(|g| g.values_mut()) {
        if node["class_type"] == "PrimitiveBoolean" && node["_meta"]["title"].as_str().is_some_and(quick) {
            node["inputs"]["value"] = json!(true);
        }
    }
}

/// One that comes with ComfyUI.
#[derive(Debug, Clone, Default, Serialize)]
pub struct Ready {
    pub id: String,
    pub name: String,
    pub about: String,
    pub video: bool,
    /// "text-to-image", "image-to-video"…
    pub task: &'static str,
    pub tags: Vec<String>,
    /// How many pictures it needs.
    pub pictures: usize,
    /// All its files together, as its makers say.
    pub size: u64,
    /// About how much of it is not here.
    pub missing: u64,
    pub fit: &'static str,
    /// It is a model of the Hub already.
    pub have: bool,
    #[serde(skip)]
    pub needs: Vec<Need>,
}

/// "Krea-2: Text to Image" becomes the name of a file and of a model.
pub fn name_of(title: &str) -> String {
    let kept: String = title.replace(": ", " ").chars().map(|c| if c.is_alphanumeric() || "-_. ".contains(c) { c } else { '-' }).take(60).collect();
    kept.trim_matches([' ', '.']).into()
}

/// What it does, one word for a list to choose by.
fn task_of(video: bool, pictures: usize, tags: &[String]) -> &'static str {
    let is = |any: &[&str]| tags.iter().any(|t| any.contains(&t.as_str()));
    match (video, pictures) {
        (true, 0) => "text-to-video",
        (true, _) if is(&["FLF2V"]) => "first-last-frame",
        (true, _) => "image-to-video",
        (false, 0) => "text-to-image",
        _ if is(&["Image Upscale"]) => "upscale",
        _ if is(&["Inpainting", "Outpainting"]) => "inpaint-outpaint",
        _ if is(&["Image Edit"]) => "image-edit",
        _ if is(&["ControlNet", "Depth", "Pose Map"]) => "controlnet",
        _ => "image-edit",
    }
}

/// Where the Python of a ComfyUI keeps its packages.
pub fn packages(python: &Path) -> Vec<PathBuf> {
    let near = python.parent().into_iter().chain(python.parent().and_then(Path::parent));
    near.flat_map(|p| std::iter::once(p.join("Lib/site-packages")).chain(std::fs::read_dir(p.join("lib")).into_iter().flatten().flatten().map(|e| e.path().join("site-packages")))).filter(|p| p.is_dir()).collect()
}

fn folder(packages: &[PathBuf]) -> Option<PathBuf> {
    packages.iter().map(|p| p.join("comfyui_workflow_templates_json/templates")).find(|p| p.join("index.json").is_file())
}

pub fn open(packages: &[PathBuf], id: &str) -> Option<Value> {
    let known = list(packages).iter().any(|r| r.id == id);
    serde_json::from_slice(&std::fs::read(folder(packages)?.join(format!("{id}.json"))).ok().filter(|_| known)?).ok()
}

/// The small picture of one.
pub fn picture(packages: &[PathBuf], id: &str) -> Option<Vec<u8>> {
    list(packages).iter().find(|r| r.id == id)?;
    packages.iter().flat_map(|p| std::fs::read_dir(p).into_iter().flatten().flatten())
        .filter(|e| e.file_name().to_string_lossy().starts_with("comfyui_workflow_templates_media")).map(|e| e.path().join(format!("templates/{id}-1.webp"))).find_map(|p| std::fs::read(p).ok()).filter(|raw| raw.len() < 8 * 1024 * 1024)
}

type Read = Option<(PathBuf, Arc<Vec<Ready>>)>;
/// Several hundred files: read once.
static READ: Mutex<Read> = Mutex::new(None);

/// The free ones that make pictures or videos from what the Hub can give, the most used first.
pub fn list(packages: &[PathBuf]) -> Arc<Vec<Ready>> {
    let Some(folder) = folder(packages) else { return Default::default() };
    let mut read = READ.lock().unwrap();
    if let Some((_, all)) = read.as_ref().filter(|(of, _)| *of == folder) {
        return all.clone();
    }
    let index: Value = std::fs::read(folder.join("index.json")).ok().and_then(|raw| serde_json::from_slice(&raw).ok()).unwrap_or_default();
    let mut names = BTreeSet::new();
    let mut all: Vec<(u64, Ready)> = index.as_array().into_iter().flatten().flat_map(|part| part["templates"].as_array()).flatten().filter_map(|t| {
        let id = t["name"].as_str().filter(|n| plain(n))?;
        // The others run on somebody's servers for money.
        if t["openSource"] == false || !matches!(t["mediaType"].as_str(), Some("image" | "video")) || t["requiresCustomNodes"].as_array().is_some_and(|c| !c.is_empty()) {
            return None;
        }
        let flow: Value = serde_json::from_slice(&std::fs::read(folder.join(format!("{id}.json"))).ok()?).ok()?;
        let kind = comfy_flows::kind(&flow);
        let needs = needs(&flow);
        if asks_for_more(&flow) || !matches!(kind, "image" | "video") || needs.is_empty() || !comfy_flows::takes_words(&flow) || !nodes(&flow).iter().any(|n| n["type"].as_str().is_some_and(|t| t.contains("Sampler"))) {
            return None;
        }
        let title = t["title"].as_str().unwrap_or(id);
        let mut name = name_of(title);
        if !names.insert(name.clone()) {
            name = name_of(id);
            names.insert(name.clone());
        }
        let tags: Vec<String> = t["tags"].as_array().into_iter().flatten().chain(t["models"].as_array().into_iter().flatten()).filter_map(|t| Some(t.as_str()?.to_string())).collect();
        Some((t["usage"].as_u64().unwrap_or(0), Ready {
            id: id.into(), name, about: t["description"].as_str().unwrap_or_default().chars().take(400).collect(), video: kind == "video", pictures: pictures(&flow), size: t["size"].as_u64().unwrap_or(0), needs,
            task: task_of(kind == "video", pictures(&flow), &tags), tags, ..Default::default()
        }))
    }).collect();
    all.sort_by_key(|(used, _)| std::cmp::Reverse(*used));
    let all: Arc<Vec<Ready>> = Arc::new(all.into_iter().map(|(_, r)| r).collect());
    *read = Some((folder, all.clone()));
    all
}

/// How big a file is beside the others of its workflow, about: the makers tell only the size of all.
fn share(need: &Need) -> u64 {
    match need.folder.split('/').next() {
        Some("diffusion_models" | "checkpoints" | "unet") => 12,
        Some("text_encoders" | "clip") => 6,
        _ => 1,
    }
}

/// With what is on this computer. `there`: the names of the model files; `have`: the workflows of the Hub.
pub fn offers(packages: &[PathBuf], there: &BTreeSet<String>, have: &[String], machine: &Machine) -> Vec<Ready> {
    list(packages).iter().map(|r| {
        let lacking: u64 = r.needs.iter().filter(|n| !there.contains(&n.name)).map(share).sum();
        // The parts are loaded one after another, also when there are two big ones.
        let one = r.size / r.needs.iter().map(share).sum::<u64>().max(1);
        Ready { missing: one * lacking, fit: fit_size(one * r.needs.iter().map(share).max().unwrap_or(0), machine), have: have.contains(&r.name), ..r.clone() }
    }).collect()
}

/// Where a workflow comes from.
#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "from", rename_all = "lowercase")]
pub enum Source {
    /// One of ComfyUI's own.
    Ready { id: String },
    /// One saved in the window of ComfyUI.
    Saved { name: String },
    File { name: String, text: String },
    /// One of the catalogue; `inside`: which one, when there are more in its archive.
    Market { id: String, #[serde(default)] inside: String },
    /// The same, read already. Only the Hub makes it.
    #[serde(skip)]
    Opened(Box<crate::comfy_market::Opened>),
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Part {
    pub folder: String,
    pub name: String,
    pub size: u64,
    pub here: bool,
    pub page: String,
}

/// Nodes ComfyUI does not have: programs of other people, so the user gets them there.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Lacking {
    pub node: String,
    pub pack: String,
    pub page: String,
    /// Where its program is, and under which licence.
    pub repo: String,
    pub license: String,
    /// What the registry has against it.
    pub warning: String,
}

/// All that will happen, before anything does.
#[derive(Debug, Clone, Default, Serialize)]
pub struct Plan {
    pub name: String,
    pub video: bool,
    pub pictures: usize,
    pub files: Vec<Part>,
    /// Still to download.
    pub missing: u64,
    pub fit: &'static str,
    /// Files it names without a good address.
    pub unknown: Vec<String>,
    pub nodes: Vec<Lacking>,
    /// Why it cannot be a model of the Hub. It is then put in the window of ComfyUI, with its files.
    pub in_comfy: String,
    /// It runs on somebody's servers for money.
    pub paid: bool,
    /// The others in the same archive, and which one this is.
    pub choices: Vec<String>,
    pub inside: String,
    pub page: String,
    pub license: String,
    /// Why nothing can be done, when nothing can.
    pub problem: String,
    #[serde(skip)]
    pub pack: Option<Pack>,
}

/// What the Comfy Registry knows of the pack with this node. Only the names of the node and its pack are sent.
/// `told`: the pack as the workflow itself names it.
async fn pack_of(client: &reqwest::Client, node: String, told: String) -> Lacking {
    let ask = async |parts: &[&str]| {
        let mut address = url::Url::parse("https://api.comfy.org").ok()?;
        address.path_segments_mut().ok()?.extend(parts);
        let answer = client.get(address).timeout(std::time::Duration::from_secs(8)).send().await.ok()?.error_for_status().ok()?;
        let said: Value = serde_json::from_slice(&crate::upstream::read_limited(answer, 1024 * 1024).await.ok()?).ok()?;
        said["id"].as_str().is_some_and(plain).then_some(said)
    };
    let mut found = ask(&["comfy-nodes", &node, "node"]).await;
    if found.is_none() && plain(&told) {
        found = ask(&["nodes", &told]).await;
    }
    let Some(said) = found else {
        // "owner/name" on GitHub is all that is known of one outside of the registry.
        let repo = told.split_once('/').filter(|(a, b)| plain(a) && plain(b)).map(|_| format!("https://github.com/{told}")).unwrap_or_default();
        return Lacking { node, pack: told, page: repo.clone(), warning: if repo.is_empty() { String::new() } else { "It is not in the registry of ComfyUI, so nobody has checked it.".into() }, repo, license: String::new() };
    };
    let id = said["id"].as_str().unwrap_or_default();
    let states = format!("{} {}", said["status"].as_str().unwrap_or_default(), said["latest_version"]["status"].as_str().unwrap_or_default());
    let warning = match () {
        _ if states.contains("Banned") => "The registry of ComfyUI has banned it. Do not install it.",
        _ if states.contains("Flagged") => "The registry of ComfyUI has marked its newest version for a check. Look at its page first.",
        _ if said["latest_version"]["deprecated"] == true => "Its maker does not keep it up any more.",
        _ => "",
    };
    Lacking {
        node, pack: said["name"].as_str().unwrap_or(id).chars().take(80).collect(), page: format!("https://registry.comfy.org/nodes/{id}"), warning: warning.into(),
        repo: said["repository"].as_str().filter(|r| r.starts_with("https://github.com/")).unwrap_or_default().trim_end_matches('/').trim_end_matches(".git").into(), license: String::new(),
    }
}

/// The packs that are missing, each with its licence.
async fn packs_of(client: &reqwest::Client, flow: &Value, strange: BTreeSet<String>) -> Vec<Lacking> {
    let told = |class: &str| nodes(flow).into_iter().find(|n| n["type"] == class).and_then(|n| n["properties"]["aux_id"].as_str().or(n["properties"]["cnr_id"].as_str())).unwrap_or_default().to_string();
    let asked: Vec<(String, String)> = strange.into_iter().take(40).map(|n| { let pack = told(&n); (n, pack) }).collect();
    let mut found = futures_util::future::join_all(asked.into_iter().map(|(node, pack)| pack_of(client, node, pack))).await;
    let repos: BTreeSet<String> = found.iter().map(|l| l.repo.clone()).filter(|r| !r.is_empty()).collect();
    let licenses: BTreeMap<String, String> = futures_util::future::join_all(repos.into_iter().take(12).map(|repo| async move {
        let address = repo.replacen("https://github.com/", "https://api.github.com/repos/", 1);
        let about = async {
            let answer = client.get(address).timeout(std::time::Duration::from_secs(8)).send().await.ok()?.error_for_status().ok()?;
            serde_json::from_slice::<Value>(&crate::upstream::read_limited(answer, 1024 * 1024).await.ok()?).ok()
        };
        let license = match about.await {
            None => "Look at its page",
            Some(about) => return (repo, match about["license"]["spdx_id"].as_str() { None => "No licence given".to_string(), Some("NOASSERTION") => "A licence of its own".into(), Some(known) => known.into() }),
        };
        (repo, license.to_string())
    })).await.into_iter().collect();
    for one in &mut found {
        one.license = licenses.get(&one.repo).cloned().unwrap_or_default();
    }
    found
}

/// The workflow as a model of the Hub, and the files it lacks; or why it cannot be one.
fn as_model(flow: &Value, info: &Value) -> Result<Vec<String>, String> {
    if asks_for_more(flow) {
        return Err("It works on a video, a sound or a mask. The Hub gives a model only words and pictures, so you give it those in the window of ComfyUI.".into());
    }
    if !matches!(comfy_flows::kind(flow), "image" | "video") {
        return Err("It does not make a picture or a video, so it cannot be a model of the Hub.".into());
    }
    let mut graph = comfy_flows::for_programs(flow, info)?;
    let lacks = settle(&mut graph, info);
    crate::comfy_recipes::fill_in(&graph, &wish_for(pictures(flow)))?;
    Ok(lacks)
}

/// `there`: the files that are here, by folder. `known`: where files are that it only names.
#[allow(clippy::too_many_arguments)]
pub async fn plan(client: &reqwest::Client, name: &str, flow: &Value, info: &Value, there: &BTreeMap<String, BTreeSet<String>>, machine: &Machine, key: Option<&str>, known: &BTreeMap<String, String>) -> Plan {
    let mut plan = Plan { name: name_of(name), video: comfy_flows::kind(flow) == "video", pictures: pictures(flow), ..Default::default() };
    plan.nodes = packs_of(client, flow, strange(flow, info)).await;
    plan.paid = nodes(flow).into_iter().any(|n| on(n) && n["type"].as_str().is_some_and(|t| info[t]["api_node"] == true));
    let lacks = match () {
        _ if !plan.nodes.is_empty() => Err("It needs add-ons your ComfyUI does not have. They are programs made by others, so the Hub does not install them: look at each below. When the workflow is open in ComfyUI, its Manager can install them.".to_string()),
        _ if plan.paid => Err("It sends the work to somebody’s servers for money. That goes through your account in the window of ComfyUI.".to_string()),
        _ => as_model(flow, info),
    };
    let is_here = |folder: &str, name: &str| there.get(folder).is_some_and(|all| all.contains(name));
    let (needs, mut unknown) = all_needs(flow, known);
    let sizes = futures_util::future::join_all(needs.iter().map(|n| async move { if there.get(&n.folder).is_some_and(|all| all.contains(&n.name)) { Ok(None) } else { crate::address::file(client, &n.url, key).await.map(Some) } })).await;
    let mut files = Vec::new();
    for (need, size) in needs.iter().zip(sizes) {
        let page = need.url.split("/resolve/").next().unwrap_or_default().split("/blob/").next().unwrap_or_default().to_string();
        let part = |size, here| Part { folder: need.folder.clone(), name: need.name.clone(), size, here, page: page.clone() };
        match size {
            Ok(None) => plan.files.push(part(0, true)),
            Ok(Some((url, size, sha256))) => {
                plan.files.push(part(size, false));
                files.push(File { folder: need.folder.clone(), name: need.name.clone(), url, size, sha256 });
            }
            Err(why) => {
                plan.files.push(part(0, false));
                if plan.problem.is_empty() {
                    plan.problem = why;
                }
            }
        }
    }
    let named: BTreeSet<&str> = needs.iter().map(|n| n.name.as_str()).collect();
    // ComfyUI knows best what it sees; without its word the disk is asked.
    unknown.retain(|(folder, name)| match &lacks { Ok(lacks) => lacks.contains(name), Err(_) => !is_here(folder, name) });
    let more = lacks.iter().flatten().filter(|l| !named.contains(l.as_str())).cloned();
    plan.unknown = unknown.into_iter().map(|(_, name)| name).chain(more).collect::<BTreeSet<_>>().into_iter().collect();
    plan.in_comfy = match lacks {
        Err(why) => why,
        Ok(_) if !plan.unknown.is_empty() => "It does not say where to get some of its files. The Hub gets the others; put these in the folders of ComfyUI yourself, and set it up again from Workflows of ComfyUI.".into(),
        Ok(_) => String::new(),
    };
    plan.missing = files.iter().map(|f| f.size).sum();
    plan.fit = fit_size(files.iter().map(|f| f.size).max().unwrap_or(0), machine);
    plan.pack = Some(Pack { id: key_of(&plan.name), name: plan.name.clone(), good_for: String::new(), changes: false, video: plan.video, license: String::new(), page: String::new(), files });
    plan
}

/// The name of the download.
pub fn key_of(name: &str) -> String {
    format!("workflow-{name}")
}

fn wish_for(pictures: usize) -> crate::comfy_recipes::Wish {
    crate::comfy_recipes::Wish { prompt: "test".into(), width: 1024, height: 1024, pictures: (0..pictures).map(|n| format!("{n}.png")).collect(), ..Default::default() }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flow() -> Value {
        let model = |name: &str, folder: &str, url: &str| json!({"name": name, "directory": folder, "url": url});
        json!({"nodes": [
            {"id": 1, "type": "inner", "inputs": [], "properties": {}},
            {"id": 2, "type": "LoadImage", "inputs": [{"name": "image", "type": "COMBO", "widget": {"name": "image"}}], "widgets_values": ["example.png"]},
            {"id": 3, "type": "SaveImage", "inputs": []},
            {"id": 4, "type": "VAELoader", "mode": 4, "properties": {"models": [model("off.safetensors", "vae", "https://huggingface.co/a/b/resolve/main/off.safetensors")]}}],
          "links": [], "definitions": {"subgraphs": [{"id": "inner", "links": [], "nodes": [{"id": 1, "type": "UNETLoader", "inputs": [], "properties": {"models": [
            model("fox.safetensors", "diffusion_models", "https://huggingface.co/a/b/resolve/main/x/fox.safetensors"), model("fox.safetensors", "diffusion_models", "https://huggingface.co/a/c/resolve/main/fox.safetensors"),
            model("up.safetensors", "../../start", "https://huggingface.co/a/b/resolve/main/up.safetensors"), model("..\\up.safetensors", "vae", "https://huggingface.co/a/b/resolve/main/up.safetensors"),
            model("bad.ckpt", "checkpoints", "https://huggingface.co/a/b/resolve/main/bad.ckpt"), model("far.safetensors", "vae", "https://example.com/a/b/resolve/main/far.safetensors")]}}]}]}})
    }

    #[test]
    fn only_safe_files_from_hugging_face_are_wanted_and_each_once() {
        let found = needs(&flow());
        assert_eq!(found.iter().map(|n| (n.folder.as_str(), n.name.as_str())).collect::<Vec<_>>(), [("diffusion_models", "fox.safetensors")]);
        assert_eq!(pictures(&flow()), 1);
        assert_eq!(strange(&flow(), &json!({"UNETLoader": {}, "LoadImage": {}})).into_iter().collect::<Vec<_>>(), ["SaveImage"]);
        assert_eq!((name_of("Krea-2: Text to Image"), name_of("a/..\\b")), ("Krea-2 Text to Image".into(), "a-..-b".into()));
    }

    #[test]
    fn a_file_that_is_only_named_is_found_when_its_place_is_known() {
        let flow = json!({"nodes": [{"type": "WanVideoModelLoader", "widgets_values": ["Wan\\fox_fp8.safetensors", "bf16"]}, {"type": "UnetLoaderGGUF", "widgets_values": ["fox_Q4.gguf"]}, {"type": "LoraLoader", "widgets_values": {"lora": "mine.safetensors"}},
            {"type": "VAELoader", "mode": 4, "widgets_values": ["off.safetensors"]}], "links": []});
        let known = ["fox_fp8.safetensors", "fox_Q4.gguf"].map(|n| (n.to_string(), format!("https://huggingface.co/a/b/resolve/main/x/{n}"))).into();
        let (needs, unknown) = all_needs(&flow, &known);
        assert_eq!(needs.iter().map(|n| (n.folder.as_str(), n.name.as_str())).collect::<Vec<_>>(), [("diffusion_models", "fox_Q4.gguf"), ("diffusion_models", "fox_fp8.safetensors")]);
        assert_eq!(unknown, [("loras".to_string(), "mine.safetensors".to_string())]);
    }

    #[test]
    fn a_workflow_is_fitted_to_the_files_of_this_comfyui() {
        let info = json!({"UNETLoader": {"input": {"required": {"unet_name": [["mine\\fox.safetensors"], {}]}}}, "VAELoader": {"input": {"required": {"vae_name": ["COMBO", {"options": ["ae.safetensors"]}]}}},
            "LoadImage": {"input": {"required": {"image": [["own.png"], {}]}}}});
        let mut graph = json!({"1": {"class_type": "UNETLoader", "inputs": {"unet_name": "fox.safetensors"}}, "2": {"class_type": "VAELoader", "inputs": {"vae_name": "gone.safetensors"}},
            "3": {"class_type": "LoadImage", "inputs": {"image": "example.png"}}, "4": {"class_type": "LoadImage", "inputs": {"image": "own.png"}}});
        assert_eq!(settle(&mut graph, &info), ["gone.safetensors"]);
        assert_eq!((&graph["1"]["inputs"]["unet_name"], &graph["3"]["inputs"]["image"], &graph["4"]["inputs"]["image"]), (&json!("mine\\fox.safetensors"), &json!(PICTURE), &json!("own.png")));
    }

    #[test]
    fn each_says_what_it_does_and_none_asks_for_a_painted_mask() {
        let tags = |t: &[&str]| t.iter().map(|t| t.to_string()).collect::<Vec<_>>();
        assert_eq!([task_of(false, 0, &tags(&["ControlNet"])), task_of(false, 1, &tags(&["Image Upscale"])), task_of(false, 2, &[]), task_of(true, 0, &[]), task_of(true, 1, &tags(&["Video"])), task_of(true, 2, &tags(&["FLF2V"]))],
            ["text-to-image", "upscale", "image-edit", "text-to-video", "image-to-video", "first-last-frame"]);
        let load = |mask: Value| json!({"nodes": [{"type": "LoadImage", "outputs": [{"links": [1]}, {"links": mask}]}]});
        assert!(asks_for_more(&load(json!([2]))) && !asks_for_more(&load(json!(null))) && !asks_for_more(&load(json!([]))));
    }

    #[test]
    fn the_quick_way_is_turned_on_and_nothing_else() {
        let mut graph = json!({"1": {"class_type": "PrimitiveBoolean", "inputs": {"value": false}, "_meta": {"title": "Enable 4steps LoRA?"}}, "2": {"class_type": "PrimitiveBoolean", "inputs": {"value": false}, "_meta": {"title": "Boolean (Enable LoRA?)"}}});
        hurry(&mut graph);
        assert_eq!((&graph["1"]["inputs"]["value"], &graph["2"]["inputs"]["value"]), (&json!(true), &json!(false)));
    }

    #[test]
    fn a_first_picture_goes_before_a_last_one_and_none_is_forgotten() {
        let flow = json!({"100": {"class_type": "LoadImage", "inputs": {"image": PICTURE}}, "31": {"class_type": "LoadImage", "inputs": {"image": PICTURE}},
            "2": {"class_type": "CLIPTextEncode", "inputs": {"text": "x"}}, "3": {"class_type": "KSampler", "inputs": {"positive": ["2", 0], "seed": 1}}});
        let made = crate::comfy_recipes::fill_in(&flow, &wish_for(2)).unwrap();
        assert_eq!((&made["31"]["inputs"]["image"], &made["100"]["inputs"]["image"]), (&json!("0.png"), &json!("1.png")));
        assert!(crate::comfy_recipes::fill_in(&flow, &wish_for(1)).unwrap_err().contains("needs 2 pictures"));
    }

    #[test]
    fn the_length_of_a_video_is_set_where_it_is_worked_out() {
        let flow = |fps: f64, sum: Value| json!({"1": {"class_type": "CLIPTextEncode", "inputs": {"text": "x"}}, "2": {"class_type": "KSampler", "inputs": {"positive": ["1", 0], "seed": 1}},
            "3": {"class_type": "WanImageToVideo", "inputs": {"width": 640, "height": 640, "length": sum}}, "4": {"class_type": "ComfyMathExpression", "inputs": {"expression": "a * b + 1", "values.a": ["5", 0], "values.b": ["6", 0]}},
            "5": {"class_type": "PrimitiveInt", "inputs": {"value": 5}}, "6": {"class_type": "PrimitiveFloat", "inputs": {"value": fps}}, "7": {"class_type": "CreateVideo", "inputs": {"fps": ["6", 0]}}});
        let wish = crate::comfy_recipes::Wish { prompt: "a".into(), width: 832, height: 480, frames: 49, ..Default::default() };
        let sum = crate::comfy_recipes::fill_in(&flow(16.0, json!(["4", 1])), &wish).unwrap();
        assert_eq!((&sum["5"]["inputs"]["value"], &sum["6"]["inputs"]["value"], &sum["3"]["inputs"]["width"], &sum["3"]["inputs"]["length"]), (&json!(2), &json!(16.0), &json!(832), &json!(["4", 1])));
        let plain = crate::comfy_recipes::fill_in(&flow(16.0, json!(81)), &wish).unwrap();
        assert_eq!(plain["3"]["inputs"]["length"], 33, "two seconds at 16 pictures a second");
    }

    /// By hand: COMFY_PACKAGES=...site-packages COMFY_INFO=object_info.json cargo test the_real_ones -- --ignored --nocapture
    #[test]
    #[ignore]
    fn the_real_ones_can_be_filled_in() {
        let info: Value = serde_json::from_slice(&std::fs::read(std::env::var("COMFY_INFO").unwrap()).unwrap()).unwrap();
        let packages = [PathBuf::from(std::env::var("COMFY_PACKAGES").unwrap())];
        let start = std::time::Instant::now();
        let all = list(&packages);
        println!("{} in {:?}, {} videos, {} with pictures", all.len(), start.elapsed(), all.iter().filter(|r| r.video).count(), all.iter().filter(|r| r.pictures > 0).count());
        let mut tasks = BTreeMap::<&str, Vec<&str>>::new();
        for r in all.iter() { tasks.entry(r.task).or_default().push(&r.id) }
        for (t, ids) in &tasks { println!("{t}: {} {:?}", ids.len(), &ids[..ids.len().min(7)]) }
        let mut bad = BTreeMap::<String, Vec<&str>>::new();
        let mut sized = 0;
        for r in all.iter() {
            let flow = open(&packages, &r.id).unwrap();
            let tried = comfy_flows::for_programs(&flow, &info).and_then(|mut g| {
                let lacks = settle(&mut g, &info);
                let unknown: Vec<_> = lacks.iter().filter(|l| !r.needs.iter().any(|n| n.name == **l)).cloned().collect();
                if !unknown.is_empty() { println!("{}: not told where {unknown:?}", r.id) }
                let takes = crate::takes::of_workflow("workflow/x", r.video, |w| crate::comfy_recipes::fill_in(&g, w)).ok_or_else(|| { let classes: Vec<_> = g.as_object().unwrap().values().filter(|n| n["inputs"].as_object().unwrap().iter().any(|(k, v)| ["positive", "conditioning", "text", "prompt", "value"].contains(&k.as_str()) && (v.is_array() || v.is_string()))).map(|n| format!("{}{}", n["class_type"].as_str().unwrap(), n["inputs"].as_object().unwrap().iter().filter(|(k, _)| ["positive", "conditioning", "text", "prompt", "value"].contains(&k.as_str())).map(|(k, v)| format!(" {k}={}", if v.is_array() { g[v[0].as_str().unwrap_or("")]["class_type"].as_str().unwrap_or("?").to_string() } else { "\"\"".into() })).collect::<String>())).collect(); format!("{} | {}", crate::comfy_recipes::fill_in(&g, &wish_for(r.pictures)).unwrap_err().chars().take(40).collect::<String>(), classes.join("; ")) })?;
                sized += usize::from(!takes.sizes.is_empty()); if takes.sizes.is_empty() && r.pictures == 0 { println!("no size: {} {}", r.id, r.video) }
                if r.video && takes.seconds.is_none() { println!("no length: {}", r.id) }
                if takes.pictures != r.pictures as u32 { return Err(format!("pictures {} and {}", takes.pictures, r.pictures)) }
                crate::comfy_recipes::fill_in(&g, &wish_for(r.pictures))
            });
            if let Err(why) = tried { bad.entry(why).or_default().push(&r.id) }
        }
        for id in std::env::var("SHOW").unwrap_or_default().split(',').filter(|s| !s.is_empty()) {
            let g = comfy_flows::for_programs(&open(&packages, id).unwrap(), &info).unwrap();
            println!("== {id}");
            for (n, node) in g.as_object().unwrap() { if node.to_string().contains("width") || ["ComfyMath", "Primitive", "CreateVideo", "Resolution", "GetImageSize", "Switch"].iter().any(|c| node["class_type"].as_str().unwrap().contains(c)) { println!("{n} {}", node.to_string().chars().take(330).collect::<String>()) } }
        }
        println!("{sized} take a size");
        for (why, names) in &bad { println!("{} {why} {:?}", names.len(), &names[..names.len().min(6)]) }
        for r in all.iter().take(12) { println!("{} | {} | {:.1} GB", r.id, r.name, r.size as f64 / 1e9) }
    }
}
