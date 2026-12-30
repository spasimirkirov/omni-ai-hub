//! The catalogue of workflows for ComfyUI: what its makers and others publish, read from where they publish it.
//! Only words and addresses of pictures come here; a model is never downloaded for the list.
//! github.com/Comfy-Org/workflow_templates (docs/SPEC.md), comfy.org/hub, and two makers of nodes on GitHub; Civitai.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::io::Read;
use std::path::Path;
use std::time::Duration;

use futures_util::StreamExt;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::comfy_flows::{self, nodes, on};
use crate::comfy_lora_shop::Site;
use crate::machine::Machine;

const OFFICIAL: &str = "https://raw.githubusercontent.com/Comfy-Org/workflow_templates/main/templates";
const HUB: &str = "https://cloud.comfy.org/api/hub/workflows";
const MB: usize = 1024 * 1024;
/// So many pages of the hub at most, a hundred on each.
const PAGES: usize = 40;

/// Repositories with workflows: the name to show, the repository, its branch, the folder, the licence.
const REPOS: &[(&str, &str, &str, &str, &str)] = &[
    ("Kijai, Wan Video", "kijai/ComfyUI-WanVideoWrapper", "main", "example_workflows/", "Apache-2.0"),
    ("Lightricks, LTX Video", "Lightricks/ComfyUI-LTXVideo", "master", "example_workflows/", "LTX-2 Community License"),
    ("Comfy-Org, workflows", "Comfy-Org/workflows", "main", "", "GPL-3.0"),
];

/// Where the files lie that such workflows name without an address. The first one that has a name wins.
const SHELVES: &[&str] = &[
    "Comfy-Org/Wan_2.2_ComfyUI_Repackaged", "Comfy-Org/Wan_2.1_ComfyUI_repackaged", "Comfy-Org/ltx-2", "Lightricks/LTX-2.3", "Lightricks/LTX-2",
    "Kijai/WanVideo_comfy_fp8_scaled", "Kijai/WanVideo_comfy", "Kijai/WanVideo_comfy_GGUF",
];

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Entry {
    /// "official/…", "hub/…", "github/…" or "civitai/…": enough to find it again.
    pub id: String,
    pub source: String,
    pub name: String,
    /// What the model of the Hub is called once it is set up.
    pub model: String,
    pub about: String,
    pub by: String,
    pub tags: Vec<String>,
    pub kinds: Vec<String>,
    pub forms: Vec<String>,
    pub picture: String,
    /// A video to show instead, when the pointer is on it.
    pub film: String,
    pub page: String,
    pub license: String,
    /// All its files together, when its makers say so.
    pub size: u64,
    /// Runs on somebody's servers for money. None: nobody says.
    pub paid: Option<bool>,
    /// The add-ons it needs.
    pub packs: Vec<String>,
    pub files: Vec<String>,
    /// The oldest ComfyUI it works with.
    pub version: String,
    pub used: u64,
    /// The state of the file it was read from: an unchanged one is not read again.
    pub sum: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Source {
    pub id: String,
    pub name: String,
    pub page: String,
    pub found: usize,
    /// The site has more than were read.
    pub more: bool,
    /// Why some are not in the list, and how many.
    pub left_out: BTreeMap<String, usize>,
    pub problem: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Market {
    /// Seconds since 1970; 0 = never read.
    pub at: u64,
    pub sources: Vec<Source>,
    pub entries: Vec<Entry>,
    /// File name -> its address on Hugging Face.
    pub files: BTreeMap<String, String>,
}

pub fn client() -> Client {
    Client::builder().connect_timeout(Duration::from_secs(15)).read_timeout(Duration::from_secs(40)).https_only(true).user_agent("OmniAiHub").build().expect("http client")
}

async fn raw(client: &Client, address: &str, most: usize) -> Result<Vec<u8>, String> {
    let host = url::Url::parse(address).ok().and_then(|u| u.host_str().map(String::from)).unwrap_or_default();
    let answer = client.get(address).send().await.map_err(|_| format!("{host} does not answer."))?;
    match answer.status().as_u16() {
        200 => {}
        403 | 429 => return Err(format!("{host} wants you to wait a little.")),
        404 => return Err("It is not there any more.".into()),
        code => return Err(format!("{host} answered with an error ({code}).")),
    }
    crate::upstream::read_limited(answer, most).await.map(|b| b.to_vec()).map_err(|_| format!("{host} stopped in the middle, or sent too much."))
}

async fn said(client: &Client, address: &str, most: usize) -> Result<Value, String> {
    serde_json::from_slice(&raw(client, address, most).await?).map_err(|_| "It is not what the Hub expected.".into())
}

fn text(v: &Value) -> String {
    v.as_str().unwrap_or_default().trim().to_string()
}

fn texts(v: &Value) -> Vec<String> {
    v.as_array().into_iter().flatten().filter_map(Value::as_str).map(String::from).collect()
}

fn short(words: &str) -> String {
    words.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(400).collect()
}

/// Small letters with single spaces, and one at both ends: whole words can be looked for.
fn flat(words: &str) -> String {
    let plain: String = words.to_lowercase().chars().map(|c| if c.is_alphanumeric() { c } else { ' ' }).collect();
    format!(" {} ", plain.split_whitespace().collect::<Vec<_>>().join(" "))
}

/// What it is for, by its name and tags. `makes`: what comes out, when that is known.
fn kinds_of(words: &str, makes: &str) -> Vec<String> {
    let t = flat(words);
    let has = |any: &[&str]| any.iter().any(|w| t.contains(w));
    let film = makes == "video" || has(&[" video", " v2v ", " i2v ", " t2v ", " ti2v ", " flf2v ", " lip sync", " lipsync"]);
    let up = has(&[" upscal", " seedvr", " flashvsr", " detailer ", " super resolution"]);
    let speaks = has(&[" lip sync", " lipsync", " talking", " infinitetalk ", " multitalk ", " dubit ", " fantasytalking ", " avatar "]);
    let mut kinds: Vec<&str> = Vec::new();
    let mut add = |yes: bool, kind: &'static str| if yes { kinds.push(kind) };
    add(has(&[" text to video", " t2v ", " ti2v "]), "text-to-video");
    add(has(&[" image to video", " i2v ", " ti2v ", " reference to video"]), "image-to-video");
    add(has(&[" flf2v ", " first last ", " first and last ", " first frame last ", " start end "]), "first-last-frame");
    add(has(&[" video edit", " video to video", " v2v ", " vace ", " video inpaint", " video outpaint"]) || film && has(&[" inpaint", " outpaint", " relight", " restyl"]), "video-edit");
    add(film && up, "video-upscale");
    add(has(&[" interpolat", " rife ", " gimm ", " vfi "]), "interpolation");
    add(has(&[" motion control", " motion transfer", " motion track", " wan animate", " wananimate", " scail ", " steadydancer", " dance ", " uni3c "]) || film && has(&[" animate ", " pose ", " ati "]), "motion-transfer");
    add(has(&[" character replace", " character swap", " replace character", " replacement "]), "character");
    add(speaks, "lip-sync");
    add(has(&[" video ext", " extend video", " long video", " svi ", " endless "]) || film && has(&[" extend ", " extension "]), "extension");
    add(speaks && film || has(&[" audio to video", " s2v ", " sound to video", " audio image to video", " humo "]), "audio-to-video");
    add(has(&[" text to image", " t2i "]), "text-to-image");
    add(!film && up, "upscale");
    add(has(&[" controlnet", " canny ", " depth map", " pose map"]), "controlnet");
    add(!film && has(&[" inpaint", " outpaint"]), "inpaint-outpaint");
    add(has(&[" image edit", " style transfer", " image to image", " i2i ", " remove background", " virtual try", " product photo"]) || !film && has(&[" relight"]), "image-edit");
    add(makes == "3d" || has(&[" 3d "]), "3d");
    add(makes == "audio" || !film && has(&[" audio", " music", " speech", " tts ", " voice", " song "]), "audio");
    if kinds.is_empty() {
        kinds.push(match () { _ if film => "video-other", _ if makes == "image" || has(&[" image "]) => "image-other", _ => "other" });
    }
    kinds.into_iter().map(String::from).collect()
}

/// Which smaller forms of a model it is made for.
fn forms_of(words: &str) -> Vec<String> {
    let t = flat(words);
    let has = |any: &[&str]| any.iter().any(|w| t.contains(w));
    [("gguf", has(&[" gguf"])), ("fp8", has(&[" fp8"])), ("int8", has(&[" int8"])),
        ("low-vram", has(&[" low vram", " lowvram", " low v ram", " 4gb ", " 6gb ", " 8gb ", " 4 gb ", " 6 gb ", " 8 gb ", " 1 3b ", " gguf"]))].into_iter().filter(|(_, yes)| *yes).map(|(form, _)| form.to_string()).collect()
}

/// Nodes that send the work to somebody's servers, by their names. ComfyUI itself says it for sure when one is opened.
fn is_paid(node: &str) -> bool {
    ["Gemini", "Kling", "Veo3", "VeoVideo", "OpenAI", "OpenAi", "Runway", "Luma", "Minimax", "Pika", "Recraft", "Ideogram", "ByteDance", "Moonvalley", "Vidu", "Tripo", "Rodin", "Meshy", "GrokImage", "GrokVideo"].iter().any(|p| node.starts_with(p)) || node.ends_with("ProUltraImageNode")
}

fn official(index: &Value) -> Vec<Entry> {
    index.as_array().into_iter().flatten().flat_map(|part| part["templates"].as_array().into_iter().flatten().map(move |t| (part, t))).filter_map(|(part, t)| {
        let id = t["name"].as_str().filter(|n| crate::comfy_ready::plain(n))?;
        let (name, tags) = (t["title"].as_str().unwrap_or(id).to_string(), texts(&t["tags"]));
        let paid = t["openSource"] == false || tags.iter().any(|t| t == "API");
        let models = texts(&t["models"]);
        let makes = t["io"]["outputs"][0]["mediaType"].as_str().or(part["type"].as_str()).unwrap_or_default();
        let words = format!("{name} {} {}", id.replace('_', " "), tags.join(" | "));
        let image = matches!(t["mediaSubtype"].as_str(), Some("webp" | "png" | "jpg" | "gif"));
        Some(Entry {
            id: format!("official/{id}"), source: "official".into(), kinds: kinds_of(&words, makes), forms: forms_of(&format!("{words} {}", models.join(" "))),
            about: short(&text(&t["description"])), by: text(&t["username"]), picture: if image { format!("{OFFICIAL}/{id}-1.{}", text(&t["mediaSubtype"])) } else { String::new() },
            page: format!("https://github.com/Comfy-Org/workflow_templates/blob/main/templates/{id}.json"), license: "MIT".into(), size: t["size"].as_u64().unwrap_or(0), paid: Some(paid),
            packs: texts(&t["requiresCustomNodes"]), version: text(&t["minComfyUIVersion"]), used: t["usage"].as_u64().unwrap_or(0), tags: tags.into_iter().chain(models).collect(), name, ..Default::default()
        })
    }).collect()
}

fn from_hub(one: &Value) -> Option<Entry> {
    let id = one["share_id"].as_str().filter(|i| !i.is_empty() && i.chars().all(|c| c.is_ascii_alphanumeric()))?;
    let shown = |key: &str| one[key].as_array().into_iter().flatten().filter_map(|t| t["display_name"].as_str().or(t["name"].as_str()).or(t.as_str())).map(String::from).collect::<Vec<_>>();
    let packs = one["custom_nodes"].as_array().into_iter().flatten().filter_map(|t| t["name"].as_str().or(t.as_str())).map(String::from).collect();
    let (name, tags, models) = (text(&one["name"]), shown("tags"), shown("models"));
    let paid = (!tags.is_empty()).then(|| one["tags"].as_array().into_iter().flatten().any(|t| t["name"] == "api"));
    let media = one["thumbnail_url"].as_str().filter(|u| u.starts_with("https://comfy-hub-assets.comfy.org/")).unwrap_or_default().to_string();
    let film = one["thumbnail_type"] == "video" || media.ends_with(".mp4");
    let words = format!("{name} {}", tags.join(" | "));
    Some(Entry {
        id: format!("hub/{id}"), source: "hub".into(), kinds: kinds_of(&words, ""), forms: forms_of(&format!("{words} {}", text(&one["description"]))), about: short(&text(&one["description"])),
        by: text(&one["profile"]["display_name"]), picture: if film { String::new() } else { media.clone() }, film: if film { media } else { String::new() },
        page: "https://comfy.org/hub/workflows/".into(), license: "Its maker does not say".into(), paid, packs, tags: tags.into_iter().chain(models).collect(), name, ..Default::default()
    })
}

/// The files a workflow names in its fields: (folder, name).
pub fn named_files(flow: &Value) -> BTreeSet<(String, String)> {
    let folder = |class: &str| {
        let t = class.to_lowercase();
        let is = |w: &str| t.contains(w);
        match () {
            _ if is("lora") => "loras",
            _ if is("controlnet") => "controlnet",
            _ if is("clipvision") => "clip_vision",
            _ if is("vae") || is("tcdecoder") => "vae",
            _ if is("textencode") || is("cliploader") || is("t5") => "text_encoders",
            _ if is("latentupscale") => "latent_upscale_models",
            _ if is("upscale") => "upscale_models",
            _ if is("checkpoint") => "checkpoints",
            _ => "diffusion_models",
        }
    };
    let mut found = BTreeSet::new();
    for node in nodes(flow).into_iter().filter(|n| on(n)) {
        let Some(class) = node["type"].as_str() else { continue };
        let values: Vec<&Value> = match &node["widgets_values"] { Value::Array(all) => all.iter().collect(), Value::Object(all) => all.values().collect(), _ => vec![] };
        for name in values.into_iter().filter_map(Value::as_str).filter(|v| v.len() < 260 && !v.contains('\n') && crate::comfy_disk::is_model(Path::new(v))) {
            found.insert((folder(class).to_string(), name.rsplit(['/', '\\']).next().unwrap_or(name).to_string()));
        }
    }
    found
}

/// The add-ons a workflow says its nodes come from.
fn packs_in(flow: &Value) -> Vec<String> {
    let all: BTreeSet<String> = nodes(flow).into_iter().filter(|n| on(n)).filter_map(|n| n["properties"]["cnr_id"].as_str().or(n["properties"]["aux_id"].as_str())).filter(|p| *p != "comfy-core").map(|p| p.rsplit('/').next().unwrap_or(p).to_string()).collect();
    all.into_iter().collect()
}

fn from_file(repo: usize, path: &str, sum: &str, flow: &Value) -> Entry {
    let (_, at, branch, _, license) = REPOS[repo];
    let stem = path.rsplit('/').next().unwrap_or(path).trim_end_matches(".json");
    let files: Vec<String> = named_files(flow).into_iter().map(|(_, name)| name).collect();
    let words = format!("{} {}", path.replace(['_', '-'], " "), files.join(" "));
    let paid = nodes(flow).into_iter().any(|n| on(n) && n["type"].as_str().is_some_and(is_paid));
    let mut page = url::Url::parse("https://github.com").expect("a good address");
    if let Ok(mut parts) = page.path_segments_mut() {
        parts.extend(at.split('/')).push("blob").push(branch).extend(path.split('/'));
    }
    Entry {
        id: format!("github/{repo}/{path}"), source: format!("github/{repo}"), name: stem.replace('_', " ").replace(" example", ""), by: at.split('/').next().unwrap_or_default().into(),
        kinds: kinds_of(&stem.replace(['_', '-'], " "), comfy_flows::kind(flow)), forms: forms_of(&words), page: page.into(), license: license.into(), paid: Some(paid), packs: packs_in(flow), files, sum: sum.into(), ..Default::default()
    }
}

/// One of Civitai, or why it is left out. Only those for everyone are in: they would work on a picture that is given.
fn from_civitai(model: &Value) -> Result<Entry, &'static str> {
    let tags = texts(&model["tags"]);
    let name = text(&model["name"]);
    let about = crate::comfy_lora_shop::plain(model["description"].as_str().unwrap_or_default(), &name);
    let any = |is: fn(&str) -> bool| is(&name) || is(&about) || tags.iter().any(|t| is(t));
    if model["poi"] == true || model["minor"] == true || any(crate::comfy_lora_shop::is_refused) {
        return Err("Never shown: about real people, minors or undressing");
    }
    if model["nsfw"] == true || crate::comfy_loras::is_adult(&name) || tags.iter().any(|t| crate::comfy_loras::is_adult(t)) {
        return Err("Marked in Civitai as not for everyone");
    }
    let version = &model["modelVersions"][0];
    let file = workflow_file(version).ok_or("No file with a workflow in it")?;
    let media = |kind: &str| version["images"].as_array().into_iter().flatten().find(|i| i["type"] == kind && i["nsfwLevel"] == 1 && i["minor"] != true && i["poi"] != true)
        .and_then(|i| i["url"].as_str()).filter(|u| u.starts_with("https://image.civitai.com/")).and_then(|u| u.split('/').nth(4).map(|id| (u.split('/').nth(3).unwrap_or_default().to_string(), id.to_string())));
    let film = media("video").map(|(a, b)| format!("https://image.civitai.com/{a}/{b}/transcode=true,width=450/x.mp4")).unwrap_or_default();
    let picture = media("image").map(|(a, b)| format!("https://image.civitai.com/{a}/{b}/width=450/x.jpeg")).unwrap_or_default();
    let base = text(&version["baseModel"]);
    let words = format!("{name} {} {base}", tags.join(" | "));
    let trade = &model["allowCommercialUse"];
    let sells = ["Image", "Sell"].iter().any(|w| trade.as_str().is_some_and(|t| t.contains(w)) || trade.as_array().is_some_and(|l| l.iter().any(|t| t == w)));
    Ok(Entry {
        id: format!("civitai/{}", model["id"].as_u64().ok_or("No file with a workflow in it")?), source: "civitai".into(), kinds: kinds_of(&words, if base.contains("Video") { "video" } else { "" }),
        forms: forms_of(&format!("{words} {about}")), about: short(&about), by: text(&model["creator"]["username"]), page: format!("https://civitai.com/models/{}", model["id"]), sum: file["id"].to_string(),
        license: if sells { "What it makes may be sold" } else { "What it makes may not be sold" }.into(), used: model["stats"]["downloadCount"].as_u64().unwrap_or(0), tags: tags.into_iter().take(12).chain([base]).filter(|t| !t.is_empty()).collect(),
        picture, film, name, ..Default::default()
    })
}

fn workflow_file(version: &Value) -> Option<&Value> {
    version["files"].as_array()?.iter().find(|f| f["name"].as_str().is_some_and(|n| [".zip", ".json"].iter().any(|e| n.to_lowercase().ends_with(e))) && f["sizeKB"].as_f64().is_some_and(|kb| kb < BIGGEST as f64 / 1024.0)
        && !matches!(f["virusScanResult"].as_str(), Some("Danger" | "Error")))
}

/// Civitai gives a hundred at a time; the most used ones are read, the rest are found by words.
pub async fn at_civitai(client: &Client, address: &str, words: &str, pages: usize) -> Result<(Vec<Entry>, Source), String> {
    let mut source = Source { id: "civitai".into(), name: "Civitai".into(), page: "https://civitai.com/models?types=Workflows".into(), ..Default::default() };
    let mut entries = Vec::new();
    let mut cursor = String::new();
    for _ in 0..pages {
        let mut at = url::Url::parse(&format!("{address}/models")).map_err(|e| e.to_string())?;
        {
            let mut query = at.query_pairs_mut();
            query.append_pair("types", "Workflows").append_pair("limit", "100").append_pair("nsfw", "false").append_pair("sort", "Most Downloaded");
            if !words.is_empty() { query.append_pair("query", words); }
            if !cursor.is_empty() { query.append_pair("cursor", &cursor); }
        }
        let page = said(client, at.as_str(), 32 * MB).await?;
        for model in page["items"].as_array().into_iter().flatten() {
            source.found += 1;
            match from_civitai(model) {
                Ok(entry) => entries.push(entry),
                Err(why) => *source.left_out.entry(why.into()).or_default() += 1,
            }
        }
        cursor = match &page["metadata"]["nextCursor"] { Value::String(c) => c.clone(), Value::Number(n) => n.to_string(), _ => String::new() };
        source.more = !cursor.is_empty();
        if cursor.is_empty() { break }
    }
    Ok((entries, source))
}

async fn at_hub(client: &Client) -> Result<Vec<Entry>, String> {
    let (mut all, mut cursor) = (Vec::new(), String::new());
    for _ in 0..PAGES {
        let mut at = url::Url::parse(HUB).expect("a good address");
        at.query_pairs_mut().append_pair("limit", "100");
        if !cursor.is_empty() { at.query_pairs_mut().append_pair("cursor", &cursor); }
        let page = said(client, at.as_str(), 16 * MB).await?;
        all.extend(page["workflows"].as_array().into_iter().flatten().filter_map(from_hub));
        cursor = text(&page["next_cursor"]);
        if cursor.is_empty() { break }
    }
    Ok(all)
}

fn file_address(repo: usize, path: &str) -> Option<String> {
    let (_, at, branch, ..) = REPOS.get(repo)?;
    let mut url = url::Url::parse("https://raw.githubusercontent.com").ok()?;
    url.path_segments_mut().ok()?.extend(at.split('/')).push(branch).extend(path.split('/'));
    Some(url.into())
}

async fn at_github(client: &Client, repo: usize, old: &Market) -> Result<(Vec<Entry>, Source), String> {
    let (name, at, branch, folder, _) = REPOS[repo];
    let list = said(client, &format!("https://api.github.com/repos/{at}/git/trees/{branch}?recursive=1"), 16 * MB).await?;
    let mut source = Source { id: format!("github/{repo}"), name: name.into(), page: format!("https://github.com/{at}"), more: list["truncated"] == true, ..Default::default() };
    let there: Vec<(String, String)> = list["tree"].as_array().into_iter().flatten().filter(|f| f["type"] == "blob" && f["size"].as_u64().is_some_and(|s| s < 8 * MB as u64))
        .filter_map(|f| Some((f["path"].as_str().filter(|p| p.starts_with(folder) && p.ends_with(".json") && !p.contains(".."))?.to_string(), text(&f["sha"])))).take(400).collect();
    source.found = there.len();
    let read: Vec<Option<Entry>> = futures_util::stream::iter(there).map(|(path, sum)| async move {
        let id = format!("github/{repo}/{path}");
        if let Some(same) = old.entries.iter().find(|e| e.id == id && e.sum == sum) {
            return Some(same.clone());
        }
        let flow = said(client, &file_address(repo, &path)?, 8 * MB).await.ok()?;
        comfy_flows::is_from_the_window(&flow).then(|| from_file(repo, &path, &sum, &flow))
    }).buffer_unordered(6).collect().await;
    let bad = read.iter().filter(|r| r.is_none()).count();
    if bad > 0 {
        source.left_out.insert("Not a workflow of its window, or it could not be read".into(), bad);
    }
    let mut entries: Vec<Entry> = read.into_iter().flatten().collect();
    entries.sort_by(|a, b| a.name.cmp(&b.name));
    Ok((entries, source))
}

async fn shelves(client: &Client) -> BTreeMap<String, String> {
    let mut files = BTreeMap::new();
    let lists = futures_util::future::join_all(SHELVES.iter().map(|repo| async move { (repo, said(client, &format!("https://huggingface.co/api/models/{repo}"), 8 * MB).await.unwrap_or_default()) })).await;
    for (repo, list) in lists {
        for path in list["siblings"].as_array().into_iter().flatten().filter_map(|f| f["rfilename"].as_str()) {
            let address = format!("https://huggingface.co/{repo}/resolve/main/{path}");
            if crate::address::is_file(&address) {
                files.entry(path.rsplit('/').next().unwrap_or(path).to_string()).or_insert(address);
            }
        }
    }
    files
}

/// Reads every source again. One that does not answer keeps what was known of it.
pub async fn look(old: &Market, civitai: &str) -> Market {
    let client = &client();
    let index = format!("{OFFICIAL}/index.json");
    let (first, hub, repos, shop, files) = futures_util::join!(
        said(client, &index, 16 * MB), at_hub(client),
        futures_util::future::join_all((0..REPOS.len()).map(|n| at_github(client, n, old))), at_civitai(client, civitai, "", 2), shelves(client));
    let plain = |id: &str, name: &str, page: &str, all: Result<Vec<Entry>, String>| {
        let source = Source { id: id.into(), name: name.into(), page: page.into(), ..Default::default() };
        (source.clone(), all.map(|all| (all.clone(), Source { found: all.len(), ..source })))
    };
    let mut read = vec![
        plain("official", "ComfyUI’s own", "https://github.com/Comfy-Org/workflow_templates", first.map(|i| official(&i)).and_then(|all| if all.is_empty() { Err("It is not what the Hub expected.".into()) } else { Ok(all) })),
        plain("hub", "ComfyUI Hub", "https://comfy.org/hub/", hub),
    ];
    for (n, one) in repos.into_iter().enumerate() {
        read.push((Source { id: format!("github/{n}"), name: REPOS[n].0.into(), page: format!("https://github.com/{}", REPOS[n].1), ..Default::default() }, one));
    }
    read.push((Source { id: "civitai".into(), name: "Civitai".into(), page: "https://civitai.com/models?types=Workflows".into(), ..Default::default() }, shop));
    let mut market = Market { files: if files.is_empty() { old.files.clone() } else { files }, ..Default::default() };
    let mut good = false;
    for (empty, one) in read {
        match one {
            Ok((entries, source)) => {
                good = true;
                market.entries.extend(entries);
                market.sources.push(source);
            }
            Err(problem) => {
                market.entries.extend(old.entries.iter().filter(|e| e.source == empty.id).cloned());
                let known = old.sources.iter().find(|s| s.id == empty.id).cloned().unwrap_or(empty);
                market.sources.push(Source { problem, ..known });
            }
        }
    }
    market.at = if good { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs()) } else { old.at };
    settle(&mut market);
    market
}

/// The same one is shown once, and each has a name of its own.
fn settle(market: &mut Market) {
    const SAME: &str = "The same as one of ComfyUI’s own";
    let key = |e: &Entry| flat(&e.name);
    let own: HashSet<String> = market.entries.iter().filter(|e| e.source == "official").map(key).collect();
    let films: HashMap<String, String> = market.entries.iter().filter(|e| e.source == "hub" && !e.film.is_empty()).map(|e| (key(e), e.film.clone())).collect();
    let before = market.entries.len();
    market.entries.retain(|e| e.source != "hub" || !own.contains(&key(e)));
    let same = before - market.entries.len();
    if let Some(hub) = market.sources.iter_mut().find(|s| s.id == "hub") {
        // From an old list they are gone already.
        if same > 0 { hub.left_out.insert(SAME.into(), same); }
    }
    let mut names = HashSet::new();
    for entry in &mut market.entries {
        if let Some(film) = films.get(&flat(&entry.name)).filter(|_| entry.source == "official") {
            entry.film = film.clone();
        }
        name_it(entry, &mut names);
    }
}

fn name_it(entry: &mut Entry, names: &mut HashSet<String>) {
    let name = crate::comfy_ready::name_of(&entry.name);
    let name = if name.is_empty() { "Workflow".to_string() } else { name };
    entry.model = if names.contains(&name.to_lowercase()) {
        let mark = entry.id.bytes().fold(5381u32, |sum, b| sum.wrapping_mul(33) ^ u32::from(b)) & 0xffff;
        format!("{} {mark:04x}", name.chars().take(54).collect::<String>().trim_end())
    } else {
        name
    };
    names.insert(entry.model.to_lowercase());
}

/// Those found by words on Civitai, beside the ones that are known.
pub async fn find(known: &Market, civitai: &str, words: &str) -> Result<Vec<Entry>, String> {
    let (found, _) = at_civitai(&client(), civitai, words, 1).await?;
    let mut names: HashSet<String> = known.entries.iter().map(|e| e.model.to_lowercase()).collect();
    Ok(found.into_iter().filter(|f| !known.entries.iter().any(|e| e.id == f.id)).map(|mut e| { name_it(&mut e, &mut names); e }).collect())
}

/// An entry beside what is on this computer.
#[derive(Debug, Clone, Serialize)]
pub struct Shown {
    #[serde(flatten)]
    pub entry: Entry,
    /// "native", "offload", "unknown", "incompatible" or "cloud".
    pub runs: &'static str,
    pub why: String,
    /// Add-ons that are not here.
    pub lacks: Vec<String>,
    /// About how much of it is still to download. None: known when it is opened.
    pub missing: Option<u64>,
    /// It is a model of the Hub already.
    pub have: bool,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct View {
    pub at: u64,
    pub sources: Vec<Source>,
    pub entries: Vec<Shown>,
}

/// What there is on this computer.
pub struct Here<'a> {
    pub version: String,
    /// The folders of the add-ons.
    pub packs: Vec<String>,
    pub files: &'a BTreeSet<String>,
    pub flows: &'a [String],
    /// Those that came with ComfyUI, whose files are known.
    pub ready: HashMap<String, crate::comfy_ready::Ready>,
    pub machine: &'a Machine,
}

fn numbers(version: &str) -> Vec<u32> {
    version.split('.').map(|n| n.chars().take_while(char::is_ascii_digit).collect::<String>().parse().unwrap_or(0)).collect()
}

/// "ComfyUI-KJNodes" and "comfyui_kjnodes" are the same.
fn pack_key(name: &str) -> String {
    name.to_lowercase().chars().filter(char::is_ascii_alphanumeric).collect::<String>().replace("comfyui", "")
}

pub fn shown(entries: Vec<Entry>, here: &Here) -> Vec<Shown> {
    let packs: HashSet<String> = here.packs.iter().map(|p| pack_key(p)).collect();
    entries.into_iter().map(|entry| {
        let ready = entry.id.strip_prefix("official/").and_then(|id| here.ready.get(id));
        let all_here = !entry.files.is_empty() && entry.files.iter().all(|f| here.files.contains(f));
        let missing = ready.map(|r| r.missing).or(all_here.then_some(0));
        let fit = match (ready, entry.size) {
            (Some(ready), _) => Some(ready.fit),
            (None, 0) => None,
            // One part is loaded at a time, and the biggest is seldom more than half of all.
            (None, size) => Some(crate::comfy_get::fit_size(size / 2, here.machine)),
        };
        let old = !entry.version.is_empty() && !here.version.is_empty() && numbers(&entry.version) > numbers(&here.version);
        let (runs, why) = match fit {
            _ if entry.paid == Some(true) => ("cloud", "It runs on somebody’s servers, and they want money for it.".to_string()),
            _ if old => ("incompatible", format!("It needs ComfyUI {} or newer. Yours is {}.", entry.version, here.version)),
            Some("too_big") => ("incompatible", "Its model is bigger than your graphics card and the memory of the computer together.".into()),
            Some("fits") => ("native", "Its biggest part goes whole on your graphics card.".into()),
            Some(_) => ("offload", "A part of it waits in the memory of the computer, so it is slower.".into()),
            None => ("unknown", "Its makers do not say how big it is. Open it, and the Hub asks for the size of every file.".into()),
        };
        let lacks = entry.packs.iter().filter(|p| !packs.contains(&pack_key(p))).cloned().collect();
        Shown { runs, why, lacks, missing, have: here.flows.contains(&entry.model), entry }
    }).collect()
}

/// A workflow as it was opened from its source.
#[derive(Debug, Clone)]
pub struct Opened {
    pub name: String,
    pub flow: Value,
    pub page: String,
    pub license: String,
    /// The others in the same archive.
    pub choices: Vec<String>,
    pub inside: String,
    pub official: bool,
}

const BIGGEST: usize = 80 * MB;
pub const NEEDS_YOU: &str = "Civitai gives the files of workflows only with a Civitai key or a sign-in.";

/// Every workflow in an archive. Nothing is unpacked to the disk.
fn in_archive(raw: &[u8]) -> Vec<(String, Value)> {
    let Ok(mut zip) = zip::ZipArchive::new(std::io::Cursor::new(raw)) else { return vec![] };
    let mut found = Vec::new();
    for n in 0..zip.len().min(500) {
        let Ok(file) = zip.by_index(n) else { continue };
        let Some(name) = file.name().ok().map(|n| n.rsplit(['/', '\\']).next().unwrap_or_default().to_string()) else { continue };
        if !name.to_lowercase().ends_with(".json") || name.starts_with('.') || found.len() >= 40 {
            continue;
        }
        let mut text = Vec::new();
        if file.take(8 * MB as u64).read_to_end(&mut text).is_err() {
            continue;
        }
        if let Some(flow) = serde_json::from_slice::<Value>(&text).ok().filter(comfy_flows::is_from_the_window) {
            found.push((name[..name.len() - 5].to_string(), flow));
        }
    }
    found
}

async fn from_the_shop(id: &str, inside: &str, site: &Site) -> Result<Opened, String> {
    let client = client();
    let model = said(&client, &format!("{}/models/{id}", site.address), 16 * MB).await?;
    let entry = from_civitai(&model)?;
    let version = &model["modelVersions"][0];
    let file = workflow_file(version).ok_or("There is no workflow in it")?;
    let address = text(&file["downloadUrl"]);
    let mut request = client.get(&address);
    if let Some(key) = site.key.as_ref().filter(|_| site.takes_key(&address)) {
        request = request.bearer_auth(key);
    }
    let answer = request.send().await.map_err(|_| "Civitai does not answer.")?;
    match answer.status().as_u16() {
        200 => {}
        401 if site.key.is_some() => return Err(crate::comfy_lora_shop::NOT_ACCEPTED.into()),
        401 => return Err(NEEDS_YOU.into()),
        403 => return Err("Its maker does not give it to everybody yet. Look at its page on Civitai.".into()),
        code => return Err(format!("Civitai answered with an error ({code}).")),
    }
    let raw = crate::upstream::read_limited(answer, BIGGEST).await.map_err(|_| "The download stopped, or it is too big for a workflow.")?;
    if file["hashes"]["SHA256"].as_str().is_some_and(|sum| !sum.eq_ignore_ascii_case(&crate::engine::sha256(&raw))) {
        return Err("The file is not the one Civitai tells about, so it is not used.".into());
    }
    let mut all = match serde_json::from_slice::<Value>(&raw) {
        Ok(flow) if comfy_flows::is_from_the_window(&flow) => vec![(entry.name.clone(), flow)],
        _ => in_archive(&raw),
    };
    if all.is_empty() {
        return Err("There is no workflow in it that the Hub can read. Look at its page on Civitai.".into());
    }
    let choices: Vec<String> = all.iter().map(|(name, _)| name.clone()).collect();
    let (name, flow) = all.swap_remove(choices.iter().position(|c| c == inside).unwrap_or(0));
    let many = choices.len() > 1;
    Ok(Opened { inside: name.clone(), name: if many { name } else { entry.name }, flow, page: entry.page, license: entry.license, choices: if many { choices } else { vec![] }, official: false })
}

/// Reads the workflow itself. `id` is looked up in the list or at its source, never used as an address.
pub async fn open(known: &Market, id: &str, inside: &str, site: &Site) -> Result<Opened, String> {
    let gone = "This workflow is not in the list any more. Refresh it.";
    if let Some(number) = id.strip_prefix("civitai/").filter(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())) {
        let mut opened = from_the_shop(number, inside, site).await?;
        if let Some(entry) = known.entries.iter().find(|e| e.id == id).filter(|_| opened.choices.is_empty()) {
            opened.name = entry.model.clone();
        }
        return Ok(opened);
    }
    let entry = known.entries.iter().find(|e| e.id == id).ok_or(gone)?;
    let (source, rest) = id.split_once('/').ok_or(gone)?;
    let client = client();
    let flow = match source {
        "official" => said(&client, &format!("{OFFICIAL}/{rest}.json"), 16 * MB).await?,
        "hub" => match said(&client, &format!("{HUB}/{rest}"), 16 * MB).await?["workflow_json"].take() {
            Value::String(text) => serde_json::from_str(&text).map_err(|_| "It is not what the Hub expected.")?,
            flow => flow,
        },
        "github" => {
            let (repo, path) = rest.split_once('/').and_then(|(n, path)| Some((n.parse().ok()?, path))).ok_or(gone)?;
            said(&client, &file_address(repo, path).ok_or(gone)?, 8 * MB).await?
        }
        _ => return Err(gone.into()),
    };
    if !comfy_flows::is_from_the_window(&flow) {
        return Err("The Hub cannot read this workflow. Look at its page.".into());
    }
    Ok(Opened { name: entry.model.clone(), flow, page: entry.page.clone(), license: entry.license.clone(), choices: vec![], inside: String::new(), official: source == "official" })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn entry(id: &str, name: &str) -> Entry {
        Entry { id: id.into(), source: id.split('/').next().unwrap().into(), name: name.into(), ..Default::default() }
    }

    #[test]
    fn each_kind_of_work_on_videos_has_its_place() {
        let has = |words: &str, makes: &str, kind: &str| assert!(kinds_of(words, makes).iter().any(|k| k == kind), "{words}: {:?}", kinds_of(words, makes));
        for (words, makes, kind) in [("LTX 2.3 | Video Edit", "video", "video-edit"), ("wanvideo 1 3B FlashVSR upscale", "video", "video-upscale"), ("Frame Interpolation | Video", "video", "interpolation"), ("Motion Control", "video", "motion-transfer"),
            ("wan22 animate auto character replace", "video", "character"), ("Lip Sync | Video", "", "lip-sync"), ("Video Extend", "video", "extension"), ("Audio to Video", "video", "audio-to-video"), ("Image Upscale", "image", "upscale"), ("Text to Image | Image", "image", "text-to-image"), ("Text to 3D", "3d", "3d")] {
            has(words, makes, kind);
        }
        assert_eq!(forms_of("Wan2.1(GGUF) only 4GB-VRAM fp8"), ["gguf", "fp8", "low-vram"]);
    }

    #[test]
    fn paid_and_local_ones_are_told_apart_and_nothing_is_left_out() {
        let index = json!([{"type": "video", "templates": [{"name": "a", "title": "A", "mediaSubtype": "webp", "openSource": false, "tags": ["Video", "API"]}, {"name": "b", "title": "B", "mediaSubtype": "webp", "size": 10, "tags": ["Video Edit"]}, {"name": "../c"}]}]);
        let all = official(&index);
        assert_eq!(all.iter().map(|e| (e.id.as_str(), e.paid)).collect::<Vec<_>>(), [("official/a", Some(true)), ("official/b", Some(false))]);
        assert!(all[0].picture.ends_with("/a-1.webp"));
        let hub = from_hub(&json!({"share_id": "ab12", "name": "C", "thumbnail_type": "video", "thumbnail_url": "https://comfy-hub-assets.comfy.org/x.mp4", "tags": [{"name": "api", "display_name": "API"}], "custom_nodes": [{"name": "comfyui-kjnodes"}]})).unwrap();
        assert_eq!((hub.paid, hub.film.is_empty(), hub.packs), (Some(true), false, vec!["comfyui-kjnodes".to_string()]));
        assert!(from_hub(&json!({"share_id": "../x"})).is_none());
    }

    #[test]
    fn one_that_two_sources_have_is_shown_once_and_names_do_not_repeat() {
        let mut twice = entry("hub/1", "wan: i2v");
        twice.film = "https://f".into();
        let mut market = Market { entries: vec![entry("official/a", "Wan I2V"), twice, entry("hub/2", "Other"), entry("civitai/3", "other")], sources: vec![Source { id: "hub".into(), ..Default::default() }], ..Default::default() };
        settle(&mut market);
        assert_eq!(market.entries.iter().map(|e| e.id.as_str()).collect::<Vec<_>>(), ["official/a", "hub/2", "civitai/3"]);
        assert_eq!((market.entries[0].film.as_str(), market.sources[0].left_out.values().sum::<usize>()), ("https://f", 1));
        assert!(market.entries[2].model.starts_with("other ") && market.entries[2].model.len() == 10);
    }

    #[test]
    fn an_unknown_size_is_said_and_never_hidden() {
        let machine = Machine { ram_total: 32 << 30, cards: vec![crate::machine::Card { total: 16 << 30, ..Default::default() }], ..Default::default() };
        let files = BTreeSet::from(["here.gguf".to_string()]);
        let here = Here { version: "0.43.0".into(), packs: vec!["ComfyUI-KJNodes".into()], files: &files, flows: &["Mine".into()], ready: HashMap::new(), machine: &machine };
        let mut all = ["a", "b", "c", "d", "e"].map(|n| entry(n, n));
        all[0].size = 10 << 30;
        all[1].size = 50 << 30;
        all[2].version = "0.44".into();
        all[3].paid = Some(true);
        (all[4].files, all[4].packs, all[4].model) = (vec!["here.gguf".into()], vec!["comfyui_kjnodes".into(), "other".into()], "Mine".into());
        let shown = shown(all.to_vec(), &here);
        assert_eq!(shown.iter().map(|s| s.runs).collect::<Vec<_>>(), ["native", "offload", "incompatible", "cloud", "unknown"]);
        assert_eq!((shown[4].missing, shown[4].have, shown[4].lacks.clone()), (Some(0), true, vec!["other".to_string()]));
    }

    #[test]
    fn workflows_come_out_of_an_archive() {
        let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        for (name, text) in [("in/Fox.json", r#"{"nodes": [], "links": []}"#), ("read me.txt", "x"), ("bad.json", "{")] {
            zip.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
            std::io::Write::write_all(&mut zip, text.as_bytes()).unwrap();
        }
        let raw = zip.finish().unwrap().into_inner();
        assert_eq!(in_archive(&raw).iter().map(|(n, _)| n.as_str()).collect::<Vec<_>>(), ["Fox"]);
    }

    #[test]
    fn those_not_for_everyone_and_refused_ones_of_civitai_stay_out() {
        let model = |name: &str, nsfw: bool| json!({"id": 5, "name": name, "nsfw": nsfw, "tags": ["video"], "modelVersions": [{"baseModel": "Wan Video", "files": [{"id": 1, "name": "x.zip", "sizeKB": 9.0}], "images": [{"type": "video", "nsfwLevel": 1, "url": "https://image.civitai.com/a/b/orig"}]}]});
        assert_eq!(from_civitai(&model("Wan GGUF", false)).unwrap().film, "https://image.civitai.com/a/b/transcode=true,width=450/x.mp4");
        assert_eq!(from_civitai(&model("Wan", true)).unwrap_err(), "Marked in Civitai as not for everyone");
        assert!(from_civitai(&model("Undress anyone", false)).is_err());
    }
}
