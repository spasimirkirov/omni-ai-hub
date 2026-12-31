//! LoRAs: small files that teach a model a style, a character or a thing. Each belongs to one family of
//! models; which one is read from the beginning of the file, without loading it.

use std::collections::{BTreeMap, HashMap};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};

use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

use crate::comfy_recipes::id_of;

/// The families the Hub offers, and how people know them.
pub const BASES: [(&str, &str); 13] = [
    ("flux2-klein", "FLUX.2 Klein 4B"), ("flux2", "FLUX.2, the bigger ones"), ("flux3", "FLUX.3 Klein"), ("flux1", "FLUX.1"), ("z-image", "Z-Image"),
    ("qwen-image", "Qwen Image and Edit"), ("qwen-image-2.1", "Qwen Image 2.1"), ("anima", "Anima"),
    ("wan-14b", "Wan 14B from a picture (video)"), ("wan-14b-t2v", "Wan 14B from words (video)"), ("wan-5b", "Wan 5B (video)"), ("wan-1.3b", "Wan 1.3B (video)"), ("", "Not known"),
];

/// Not offered any more. A file for them that is here is still recognised, so that it can be deleted.
fn is_old(base: &str) -> bool {
    matches!(base, "sdxl" | "sd15")
}

/// How people know a family.
fn name_of(base: &str) -> &str {
    BASES.iter().find(|(id, _)| *id == base).map_or(if is_old(base) { "Stable Diffusion" } else { base }, |(_, name)| name)
}

/// What the user said about one of them.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Chosen {
    pub on: bool,
    /// In hundredths; 0 = not said, so 100.
    pub strength: i32,
    /// Words the LoRA listens to, put before the prompt.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub words: Option<String>,
    /// What it does, as its maker said where it was downloaded.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub about: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub base: Option<String>,
    /// See `Lora::new_only`. Written under its old name.
    #[serde(rename = "adult", skip_serializing_if = "Option::is_none")]
    pub new_only: Option<bool>,
}

/// What its file says.
#[derive(Debug, Clone, PartialEq, Default)]
struct Told {
    base: &'static str,
    words: String,
    about: String,
    new_only: bool,
    /// It has a small picture in it.
    pictured: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Lora {
    /// For programs: the file without its ending.
    pub id: String,
    #[serde(skip)]
    pub file: String,
    #[serde(skip)]
    pub path: Option<PathBuf>,
    /// In bytes; 0 = not known, it is on another computer.
    pub size: u64,
    #[serde(rename = "for")]
    pub base: String,
    pub on: bool,
    pub strength: f64,
    pub words: String,
    /// What it does, in a few words; "" = nobody says. By this a chat model chooses.
    pub about: String,
    /// The same words one by one, so that a program can use only some of them.
    pub triggers: Vec<String>,
    /// GET /v1/hub/loras/picture?id=… has one.
    pub picture: bool,
    /// Never put on a picture that is given: it may show a real person.
    pub new_only: bool,
    /// Only makes a model faster. The Hub uses these by itself.
    pub helper: bool,
}

/// One that goes in a workflow.
#[derive(Debug, Clone, PartialEq)]
pub struct Used {
    pub file: String,
    pub strength: f64,
    pub words: String,
}

/// Asked for by a program: the id, maybe how strong, and maybe only some of its words.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Asked {
    pub name: String,
    pub strength: Option<f64>,
    pub words: Option<Vec<String>>,
}

/// "ink style, black lines" are two.
fn each(words: &str) -> Vec<String> {
    let mut all: Vec<String> = Vec::new();
    for word in words.split([',', '\n']).map(str::trim).filter(|w| !w.is_empty()) {
        if !all.iter().any(|w| w.eq_ignore_ascii_case(word)) {
            all.push(word.into());
        }
    }
    all
}

fn plain(text: &str) -> String {
    text.to_lowercase().replace(['-', '.', ' ', '/', '\\'], "_")
}

/// The family a name speaks of.
fn by_name(text: &str) -> &'static str {
    let name = plain(text);
    let has = |words: &[&str]| words.iter().any(|w| name.contains(w));
    match () {
        _ if has(&["wan2_2_ti2v_5b", "wan22_5b", "wan_5b", "wan2_2_5b"]) => "wan-5b",
        _ if has(&["wan"]) && has(&["1_3b"]) => "wan-1.3b",
        _ if has(&["wan"]) && has(&["t2v"]) && !has(&["i2v"]) => "wan-14b-t2v",
        _ if has(&["wan2", "wan_2", "wan_14b", "wan22"]) => "wan-14b",
        _ if has(&["qwen_image_2_1", "qwen_image21", "qwen2_1", "qwen_2_1"]) => "qwen-image-2.1",
        _ if has(&["qwen_image", "qwen_edit", "qie_2", "qie2"]) => "qwen-image",
        _ if has(&["z_image", "zimage"]) => "z-image",
        _ if has(&["flux3", "flux_3"]) => "flux3",
        _ if has(&["klein_9b", "klein9b", "flux2_dev", "flux_2_dev"]) => "flux2",
        _ if has(&["klein", "flux2", "flux_2"]) => "flux2-klein",
        _ if has(&["flux"]) => "flux1",
        _ if has(&["sdxl", "xl_v1", "xl_base", "_xl", "pony", "illustrious", "noobai"]) => "sdxl",
        _ if has(&["sd_1_5", "sd15", "sd1_5", "sd_v1", "stable_diffusion_v1"]) || name.starts_with("v1_5") => "sd15",
        _ if name.starts_with("anima") && !name.starts_with("animat") && !name.starts_with("animag") => "anima",
        _ => "",
    }
}

/// The family of a model, only when its name says it. For what cannot be taken back a guess is not enough.
pub fn surely(model: &str) -> Option<&'static str> {
    Some(by_name(model)).filter(|b| !b.is_empty())
}

/// The family by the parts it changes and how wide they are. Those of comfy/lora.py and comfy/supported_models.py.
fn by_parts(parts: &Map<String, Value>) -> &'static str {
    let has = |word: &str| parts.keys().any(|k| k.contains(word));
    // The width of what goes in to a part.
    let wide = |words: &[&str]| parts.iter().filter(|(k, _)| words.iter().any(|w| k.contains(w)) && (k.contains("lora_A") || k.contains("lora_down")))
        .filter_map(|(_, v)| v["shape"].get(1)?.as_u64()).max().unwrap_or(0);
    let highest = |word: &str| parts.keys().filter_map(|k| {
        let rest = &k[k.find(word)? + word.len()..];
        rest.trim_start_matches(['.', '_']).split(|c: char| !c.is_ascii_digit()).next()?.parse::<u32>().ok()
    }).max();
    if has("single_transformer_blocks") || has("double_blocks") || has("single_blocks") {
        let single = highest("single_transformer_blocks").or_else(|| highest("single_blocks"));
        let double = parts.keys().any(|k| k.contains("double_blocks")).then(|| highest("double_blocks")).flatten()
            .or_else(|| parts.keys().filter(|k| !k.contains("single_transformer_blocks")).filter_map(|k| k.split("transformer_blocks").nth(1)?.trim_start_matches(['.', '_']).split(|c: char| !c.is_ascii_digit()).next()?.parse().ok()).max());
        return match wide(&["img_attn", "txt_attn", "linear1", "to_q", "to_qkv", "attn"]) {
            4096 | 6144 => "flux2",
            // Klein has 5 and 20 of them, FLUX.1 has 19 and 38.
            3072 if single.is_some_and(|n| n > 19) || double.is_some_and(|n| n > 4) => "flux1",
            3072 if single == Some(19) || double == Some(4) => "flux2-klein",
            _ => "",
        };
    }
    match () {
        _ if has("transformer_blocks") && has("add_k_proj") => "qwen-image",
        _ if wide(&["attention"]) == 3840 => "z-image",
        _ if has("cross_attn_q_proj") || has("cross_attn.q_proj") => "anima",
        _ if has("blocks") && (has("self_attn") || has("cross_attn")) => match wide(&["self_attn", "cross_attn"]) {
            5120 => "wan-14b",
            3072 => "wan-5b",
            1536 => "wan-1.3b",
            _ => "",
        },
        _ if has("lora_te2_") => "sdxl",
        _ => match wide(&["attn2_to_k", "attn2.to_k"]) {
            2048 => "sdxl",
            768 => "sd15",
            _ => "",
        },
    }
}

/// Such a LoRA is like any other, but it is for new pictures only.
pub fn is_adult(text: &str) -> bool {
    let name = plain(text);
    name.split('_').any(|w| ["nsfw", "r18", "xxx", "porn", "hentai", "nude", "nudity", "explicit", "sex", "adult", "18+", "naked"].contains(&w))
        || ["nsfw", "hentai", "undress", "nudify", "porn", "uncensored", "sexy", "lewd", "erotic", "boob", "breast", "blowjob", "handjob", "deepthroat", "orgasm", "fuck", "futanari", "bondage", "bdsm", "petplay", "fetish", "cumshot", "creampie", "pussy", "penis", "vagina", "topless", "seductive", "masturbat"].iter().any(|w| name.contains(w))
}

/// Whether a file can be a LoRA: a safetensors file with parts of one in it. A whole model is not.
pub fn is_lora(path: &Path) -> bool {
    header(path).is_some_and(|parts| parts.keys().any(|k| { let k = k.to_lowercase(); ["lora", "lokr", "loha", "hada", "oft", "diff_b", "dora"].iter().any(|w| k.contains(w)) }))
}

/// Copies them one after another; the first that cannot be taken ends it.
pub fn copy_in(files: &[PathBuf], folder: &Path) -> Result<Vec<String>, String> {
    let of = |p: &Path| p.file_name().unwrap_or_default().to_string_lossy().into_owned();
    if let Some(wrong) = files.iter().find(|f| !is_lora(f)) {
        return Err(format!("{} is not a LoRA. It has to be a .safetensors file with a LoRA in it.", of(wrong)));
    }
    std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    let mut ids = vec![];
    for file in files {
        let name = crate::comfy_lora_shop::safe_name(&of(file));
        let to = folder.join(&name);
        let size = file.metadata().map_err(|e| e.to_string())?.len();
        if to.exists() {
            if to.metadata().map_or(0, |m| m.len()) != size {
                return Err(format!("Another file named {name} is in the folder already. Give yours another name first."));
            }
        } else {
            if crate::machine::free_space(folder).is_some_and(|free| free < size) {
                return Err(format!("There is no room on the disk for {name}."));
            }
            // Under another name until all of it is there, so that nobody reads half a file.
            let part = folder.join(format!("{name}.part"));
            if let Err(problem) = std::fs::copy(file, &part).and_then(|_| std::fs::rename(&part, &to)) {
                let _ = std::fs::remove_file(&part);
                return Err(format!("{name} could not be copied: {problem}"));
            }
        }
        ids.push(id_of(&name));
    }
    Ok(ids)
}

fn is_helper(file: &str) -> bool {
    let name = plain(file);
    ["lightning", "lightx2v", "4step", "8step", "hyper_sd", "hyper_flux", "lcm_lora"].iter().any(|w| name.contains(w))
}

/// The first part of a safetensors file: names and sizes, no weights.
fn header(path: &Path) -> Option<Map<String, Value>> {
    let mut file = std::fs::File::open(path).ok()?;
    let mut length = [0; 8];
    file.read_exact(&mut length).ok()?;
    let length = u64::from_le_bytes(length);
    if length > 30_000_000 {
        return None;
    }
    let mut text = vec![0; length as usize];
    file.read_exact(&mut text).ok()?;
    serde_json::from_slice(&text).ok()
}

/// What most of the pictures it was taught with were called: {"folder": {"red cloak": 20}}.
fn most_said(counted: &str) -> String {
    let all: Value = serde_json::from_str(counted).unwrap_or_default();
    let mut tags: Vec<(u64, &str)> = all.as_object().into_iter().flat_map(Map::values).filter_map(Value::as_object).flatten().filter_map(|(tag, n)| Some((n.as_u64()?, tag.trim()))).filter(|(_, tag)| !tag.is_empty() && tag.len() <= 60).collect();
    tags.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(b.1)));
    tags.into_iter().take(8).map(|(_, tag)| tag).collect::<Vec<_>>().join(", ")
}

/// One line of a text, not too long.
pub fn in_short(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(240).collect()
}

fn told(file: &str, header: Option<Map<String, Value>>) -> Told {
    let mut parts = header.unwrap_or_default();
    let notes = parts.remove("__metadata__").unwrap_or_default();
    let note = |name: &str| notes[name].as_str().unwrap_or_default();
    let found = [by_name(note("modelspec.architecture")), by_name(note("ss_base_model_version")), by_parts(&parts), by_name(file)];
    // Trainers write only "flux2": the parts say which one.
    let base = match (found.iter().find(|b| !b.is_empty()).copied().unwrap_or_default(), by_parts(&parts)) {
        ("flux2-klein", "flux2") => "flux2",
        // Some trainers write Stable Diffusion in all they make.
        (base, parts) if is_old(base) && !parts.is_empty() => parts,
        (base, _) => base,
    };
    let words = note("modelspec.trigger_phrase").trim();
    let tags = ["ss_tag_frequency", "modelspec.tags", "modelspec.title", "modelspec.description"].iter().any(|n| is_adult(&note(n).replace(['"', ',', ':', '{', '}', '(', ')'], " ")));
    let about = [note("modelspec.description").to_string(), note("modelspec.tags").to_string(), most_said(note("ss_tag_frequency"))].iter().map(|t| in_short(t)).find(|t| !t.is_empty()).unwrap_or_default();
    Told { base, about, words: words.chars().take(300).collect(), new_only: is_adult(file) || tags, pictured: note("modelspec.thumbnail").starts_with("data:image/") }
}

/// Read once for each file.
fn told_by(file: &str, path: Option<&Path>) -> Told {
    static READ: LazyLock<Mutex<HashMap<(PathBuf, u64), Told>>> = LazyLock::new(Default::default);
    let Some(path) = path else { return told(file, None) };
    let key = (path.to_path_buf(), path.metadata().map_or(0, |m| m.len()));
    if let Some(known) = READ.lock().unwrap().get(&key) {
        return known.clone();
    }
    let found = told(file, header(path));
    READ.lock().unwrap().insert(key, found.clone());
    found
}

/// A small picture, by its first bytes: nothing else is ever shown.
pub fn is_picture(raw: &[u8]) -> bool {
    raw.starts_with(b"\x89PNG") || raw.starts_with(b"\xff\xd8\xff") || raw.starts_with(b"RIFF") && raw.get(8..12) == Some(b"WEBP")
}

const BIGGEST_PICTURE: u64 = 6 * 1024 * 1024;

/// The one the Hub keeps for it. The id may hold anything, so it is not the name of the file.
pub fn own_picture(kept: &Path, id: &str) -> PathBuf {
    use sha2::Digest;
    kept.join(sha2::Sha256::digest(id.as_bytes()).iter().take(16).map(|b| format!("{b:02x}")).collect::<String>())
}

/// The Hub's own, else one beside the file, as other programs put it there: "ink.preview.png" or "ink.png".
fn picture_file(kept: &Path, id: &str, path: Option<&Path>) -> Option<PathBuf> {
    let beside = path.into_iter().flat_map(|p| ["preview.png", "preview.jpg", "preview.jpeg", "preview.webp", "png", "jpg", "jpeg", "webp"].map(|e| p.with_extension(e)));
    std::iter::once(own_picture(kept, id)).chain(beside).find(|p| p.metadata().is_ok_and(|m| m.is_file() && m.len() <= BIGGEST_PICTURE))
}

pub fn picture(kept: &Path, lora: &Lora) -> Option<Vec<u8>> {
    use base64::Engine;
    let from_file = || std::fs::read(picture_file(kept, &lora.id, lora.path.as_deref())?).ok();
    let inside = || {
        let notes = header(lora.path.as_deref()?)?.remove("__metadata__")?;
        base64::engine::general_purpose::STANDARD.decode(notes["modelspec.thumbnail"].as_str()?.split_once(";base64,")?.1).ok()
    };
    from_file().filter(|raw| is_picture(raw)).or_else(inside).filter(|raw| is_picture(raw))
}

/// All of them, with what the user has said. `files`: the name for ComfyUI, and where it lies when that is known. `kept`: the Hub's own pictures of them.
pub fn all(files: &[(String, Option<PathBuf>)], chosen: &BTreeMap<String, Chosen>, kept: &Path) -> Vec<Lora> {
    files.iter().map(|(file, path)| {
        let (id, told) = (id_of(file), told_by(file, path.as_deref()));
        let said = chosen.get(&id).cloned().unwrap_or_default();
        let helper = is_helper(file);
        let words = said.words.unwrap_or(told.words);
        Lora {
            picture: told.pictured || picture_file(kept, &id, path.as_deref()).is_some(), triggers: each(&words), size: path.as_ref().and_then(|p| p.metadata().ok()).map_or(0, |m| m.len()), path: path.clone(),
            // An older Hub kept its own wrong guess as if the user had said it.
            base: said.base.filter(|b| !is_old(b) || told.base.is_empty()).unwrap_or_else(|| told.base.into()), on: said.on && !helper, strength: if said.strength == 0 { 1.0 } else { f64::from(said.strength) / 100.0 },
            about: said.about.unwrap_or(told.about), words, new_only: said.new_only.unwrap_or(told.new_only), helper, id, file: file.clone(),
        }
    }).collect()
}

/// The family of a model, by its name for programs.
pub fn base_of(model: &str) -> &'static str {
    let name = model.rsplit('/').next().unwrap_or(model);
    match by_name(name) {
        // What is left are checkpoints, mostly Stable Diffusion XL.
        "" => "sdxl",
        base => base,
    }
}

/// What a model of ComfyUI is good for, for a chat model that has to choose; "" = not known.
pub fn good_for(model: &str) -> &'static str {
    let name = plain(model.rsplit('/').next().unwrap_or(model));
    match by_name(&name) {
        "qwen-image" if name.contains("edit") => "changes a given picture as told and keeps the faces, or joins several pictures into one",
        "qwen-image" | "qwen-image-2.1" => "new pictures with many things in them, and with readable writing",
        "flux2-klein" | "flux3" => "quick: photos and art, new pictures and changes to one",
        "flux2" => "photos and art, new pictures and changes to one",
        "flux1" => "photos and art, new pictures",
        "z-image" => "quick: lifelike photos, new pictures",
        "sdxl" | "sd15" => "art and drawings, new pictures",
        "anima" => "anime and drawings, new pictures",
        "wan-1.3b" => "small and simple videos, from words only",
        "wan-14b-t2v" => "the best videos, from words only",
        "wan-14b" => "the best videos, starting from a picture",
        "wan-5b" => "larger videos, less exact movement",
        _ => "",
    }
}

/// How a prompt for it has to be written, as its makers advise.
pub fn written_for(model: &str) -> &'static str {
    let name = plain(model.rsplit('/').next().unwrap_or(model));
    match by_name(&name) {
        "qwen-image" if name.contains("edit") => "This model follows instructions: begin with a verb such as Replace, Add, Remove or Change, and name exactly what.",
        "flux1" | "flux2" | "flux2-klein" | "flux3" => "This model wants flowing prose, as a novelist would describe the scene, with the light in it; never a list of keywords.",
        "qwen-image" | "qwen-image-2.1" | "z-image" => "This model wants whole plain sentences that say what is where; writing that must be readable goes in quotation marks.",
        "sdxl" | "sd15" | "anima" => "This model wants short phrases with commas between them, the most important first, at most 50 words; no whole sentences.",
        "wan-14b" | "wan-14b-t2v" | "wan-5b" | "wan-1.3b" => "This model wants the movement of the subject first, then one movement of the camera, then how fast.",
        _ => "",
    }
}

/// Those a chat model may choose by itself. The ones for new pictures only are turned on by the user.
pub fn to_choose<'a>(model: &str, all: &'a [Lora]) -> Vec<&'a Lora> {
    let base = base_of(model);
    all.iter().filter(|l| !l.helper && !l.new_only && l.base == base).take(30).collect()
}

/// The list as a chat model reads it.
pub fn as_list(loras: &[&Lora]) -> String {
    loras.iter().map(|l| {
        let words: Vec<String> = l.triggers.iter().take(8).map(|w| w.chars().take(80).collect()).collect();
        format!("- {}{}{}", l.id, if l.about.is_empty() { String::new() } else { format!(": {}", l.about) }, if words.is_empty() { String::new() } else { format!(" [trigger words: {}]", words.join(", ")) })
    }).collect::<Vec<_>>().join("\n")
}

/// "loras": "auto", or "auto" among others: the chat model adds what fits. True when it was asked for; it is taken out.
pub fn take_auto(body: &mut Map<String, Value>) -> bool {
    match body.get_mut("loras") {
        Some(Value::String(one)) if one == "auto" => {
            body.remove("loras");
            true
        }
        Some(Value::Array(list)) => {
            let before = list.len();
            list.retain(|l| l != "auto");
            before != list.len()
        }
        _ => false,
    }
}

/// Those that were chosen, for a request. The words that stand in the prompt already are enough; without any of them all are said.
pub fn picked(chosen: &[&Lora], prompt: &str) -> Vec<Value> {
    let prompt = prompt.to_lowercase();
    chosen.iter().map(|l| {
        let there: Vec<&String> = l.triggers.iter().filter(|w| prompt.contains(&w.to_lowercase())).collect();
        json!({"id": l.id, "strength": l.strength, "words": if there.is_empty() { l.triggers.iter().collect() } else { there }})
    }).collect()
}

/// Which go with this picture: those the program names, else those that are on.
/// `given`: a picture was given, it may show a real person.
pub fn for_picture(model: &str, all: &[Lora], asked: Option<&[Asked]>, given: bool) -> Result<Vec<Used>, String> {
    let base = base_of(model);
    let used = |l: &Lora, strength: Option<f64>, words: Option<&Vec<String>>| Used { file: l.file.clone(), strength: strength.unwrap_or(l.strength), words: words.map_or_else(|| l.words.clone(), |w| w.join(", ")) };
    let Some(asked) = asked else {
        return Ok(all.iter().filter(|l| l.on && !l.helper && l.base == base && !(l.new_only && given)).map(|l| used(l, None, None)).collect());
    };
    asked.iter().map(|Asked { name, strength, words }| {
        let lora = all.iter().find(|l| l.id.eq_ignore_ascii_case(&id_of(name))).ok_or_else(|| format!("There is no LoRA \"{name}\". GET /v1/hub/loras lists them."))?;
        if !lora.base.is_empty() && lora.base != base {
            return Err(format!("The LoRA \"{}\" is for {}, not for \"{model}\".", lora.id, name_of(&lora.base)));
        }
        if lora.new_only && given {
            return Err(format!("The LoRA \"{}\" is used for new pictures only, not for changing one.", lora.id));
        }
        Ok(used(lora, *strength, words.as_ref()))
    }).collect()
}

/// The words the LoRAs listen to, before the prompt; those that are in it already are not said twice.
pub fn with_words(prompt: &str, loras: &[Used]) -> String {
    let lower = prompt.to_lowercase();
    let mut said: Vec<String> = each(&loras.iter().map(|l| l.words.as_str()).collect::<Vec<_>>().join(", ")).into_iter().filter(|w| !lower.contains(&w.to_lowercase())).collect();
    said.push(prompt.into());
    said.join(", ")
}

/// Puts them in a workflow, right after each model is loaded.
pub fn put_in(graph: Value, loras: &[Used]) -> Value {
    let Value::Object(mut nodes) = graph else { return graph };
    let loaders: Vec<(String, bool, String)> = nodes.iter().filter_map(|(id, node)| {
        let class = node["class_type"].as_str()?;
        let name = node["inputs"]["unet_name"].as_str().unwrap_or_default().to_lowercase();
        ["UNETLoader", "UnetLoaderGGUF", "CheckpointLoaderSimple"].contains(&class).then(|| (id.clone(), class == "CheckpointLoaderSimple", name))
    }).collect();
    for (loader, whole, name) in loaders {
        // Wan 14B is two models, and most LoRAs for it are two files.
        let other_half = |file: &str| {
            let file = file.to_lowercase();
            name.contains("high_noise") && file.contains("low") && !file.contains("high") || name.contains("low_noise") && file.contains("high") && !file.contains("low")
        };
        let mut last = loader.clone();
        let mut new = Vec::new();
        for (n, lora) in loras.iter().enumerate().filter(|(_, l)| !other_half(&l.file)) {
            let mut inputs = json!({"model": [last, 0], "lora_name": lora.file, "strength_model": lora.strength});
            if whole {
                inputs["clip"] = json!([last, 1]);
                inputs["strength_clip"] = json!(lora.strength);
            }
            last = format!("{loader}_lora{n}");
            new.push((last.clone(), json!({"class_type": if whole { "LoraLoader" } else { "LoraLoaderModelOnly" }, "inputs": inputs})));
        }
        for input in nodes.values_mut().filter_map(|n| n["inputs"].as_object_mut()).flat_map(|i| i.values_mut()) {
            if input[0] == loader.as_str() && (input[1] == 0 || whole && input[1] == 1) {
                input[0] = last.clone().into();
            }
        }
        nodes.extend(new);
    }
    Value::Object(nodes)
}

/// "loras": ["name", {"id": "name", "strength": 0.8, "words": ["ink style"]}]
pub fn asked(body: &Map<String, Value>) -> Option<Vec<Asked>> {
    let list = body.get("loras")?.as_array()?;
    Some(list.iter().filter_map(|l| {
        let name = l.as_str().or_else(|| l["id"].as_str()).or_else(|| l["name"].as_str())?;
        let words = l["words"].as_array().map(|all| all.iter().filter_map(Value::as_str).map(|w| w.trim().chars().take(300).collect::<String>()).filter(|w| !w.is_empty()).take(40).collect());
        Some(Asked { name: name.to_string(), strength: l["strength"].as_f64().map(|s| s.clamp(-4.0, 4.0)), words })
    }).take(10).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parts(list: &[(&str, u64)]) -> Option<Map<String, Value>> {
        Some(list.iter().map(|(name, wide)| (name.to_string(), json!({"shape": [16, wide]}))).collect())
    }

    #[test]
    fn a_file_says_which_model_it_is_for() {
        let of = |file: &str, list: &[(&str, u64)]| told(file, parts(list)).base;
        assert_eq!(of("a", &[("transformer.transformer_blocks.0.attn.add_k_proj.lora_A.weight", 3072)]), "qwen-image");
        assert_eq!(of("a", &[("diffusion_model.blocks.0.self_attn.q.lora_A.weight", 5120)]), "wan-14b");
        assert_eq!(of("a", &[("diffusion_model.layers.0.attention.to_q.lora_A.weight", 3840)]), "z-image");
        assert_eq!(of("a", &[("lora_unet_input_blocks_4_1_transformer_blocks_0_attn2_to_k.lora_down.weight", 2048)]), "sdxl");
        assert_eq!(of("a", &[("diffusion_model.double_blocks.4.img_attn.qkv.lora_A.weight", 3072), ("diffusion_model.single_blocks.19.linear1.lora_A.weight", 3072)]), "flux2-klein");
        assert_eq!(of("a", &[("lora_unet_double_blocks_18_img_attn_qkv.lora_down.weight", 3072)]), "flux1");
        assert_eq!(of("a", &[("transformer.single_transformer_blocks.37.attn.to_q.lora_A.weight", 3072)]), "flux1");
        assert_eq!(of("a", &[("something.lora_A.weight", 7)]), "");
        // What the file is made of counts more than "Stable Diffusion" in its notes, or 1.5 in its name.
        let wrongly = |list: &[(&str, u64)], note: &str| {
            let mut all = parts(list).unwrap();
            all.insert("__metadata__".into(), json!({ "ss_base_model_version": note }));
            super::told("a", Some(all)).base
        };
        assert_eq!(wrongly(&[("diffusion_model.transformer_blocks.0.attn.add_k_proj.lora_A.weight", 3072)], "sd_1.5"), "qwen-image");
        assert_eq!(of("Some_enhancer_Qwen2.1V1.5.safetensors", &[("diffusion_model.transformer_blocks.0.attn.to_k.lora_A.weight", 4096)]), "qwen-image-2.1");
        let mut noted = parts(&[("x", 1)]).unwrap();
        noted.insert("__metadata__".into(), json!({"ss_base_model_version": "sdxl_base_v1-0", "modelspec.trigger_phrase": "in the fox style"}));
        let told = told("a", Some(noted));
        assert_eq!((told.base, told.words.as_str(), told.new_only), ("sdxl", "in the fox style", false));
        assert!(is_adult("Some-NSFW_v2.safetensors") && !is_adult("sussex-landscape") && is_helper("Qwen-Image-Lightning-4steps.safetensors"));
        assert_eq!([base_of("z_image_turbo_bf16"), base_of("animagine-xl-4.0"), base_of("anima-preview3-base"), base_of("flux-2-klein-4b-fp8"), base_of("wan2.2_i2v_high_noise_14B_fp8_scaled"), base_of("qwen_image_2.1_turbo")],
            ["z-image", "sdxl", "anima", "flux2-klein", "wan-14b", "qwen-image-2.1"]);
    }

    fn lora(id: &str, base: &str, on: bool, new_only: bool) -> Lora {
        Lora { id: id.into(), file: format!("{id}.safetensors"), base: base.into(), on, strength: 0.8, words: String::new(), about: String::new(), triggers: vec![], picture: false, path: None, size: 0, new_only, helper: false }
    }

    #[test]
    fn those_that_are_on_go_only_with_their_own_model_and_a_program_may_name_others() {
        let all = [lora("fox", "z-image", true, false), lora("oil", "z-image", false, false), lora("ink", "sdxl", true, false), lora("late", "z-image", true, true)];
        let names = |asked: Option<&[Asked]>, given| for_picture("z_image_turbo", &all, asked, given).map(|l| l.into_iter().map(|u| u.file.replace(".safetensors", "")).collect::<Vec<_>>());
        let ask = |name: &str| Asked { name: name.into(), ..Default::default() };
        assert_eq!(names(None, false).unwrap(), ["fox", "late"]);
        assert_eq!(names(None, true).unwrap(), ["fox"], "never on a picture somebody gave");
        assert!(names(Some(&[]), false).unwrap().is_empty());
        assert_eq!(names(Some(&[Asked { name: "OIL".into(), strength: Some(0.5), words: None }]), false).unwrap(), ["oil"]);
        assert!(names(Some(&[ask("ink")]), false).unwrap_err().contains("Stable Diffusion"));
        assert_eq!(names(Some(&[ask("late")]), false).unwrap(), ["late"]);
        assert!(names(Some(&[ask("late")]), true).unwrap_err().contains("new pictures only"));
    }

    #[test]
    fn a_whole_model_is_no_lora() {
        let dir = std::env::temp_dir().join(format!("omni-is-lora-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let write = |name: &str, part: &str| {
            let head = json!({part: {"dtype": "F16", "shape": [1], "data_offsets": [0, 2]}}).to_string();
            std::fs::write(dir.join(name), [&(head.len() as u64).to_le_bytes()[..], head.as_bytes(), &[0, 0]].concat()).unwrap();
            is_lora(&dir.join(name))
        };
        assert!(write("a.safetensors", "blocks.0.attn.lora_A.weight"));
        assert!(!write("b.safetensors", "model.diffusion_model.input_blocks.0.weight"));
        std::fs::write(dir.join("c.safetensors"), "text").unwrap();
        assert!(!is_lora(&dir.join("c.safetensors")));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn they_stand_between_the_model_and_all_that_uses_it() {
        let used = |file: &str| Used { file: file.into(), strength: 0.7, words: "fox style".into() };
        let graph = json!({"1": {"class_type": "CheckpointLoaderSimple", "inputs": {"ckpt_name": "a"}}, "2": {"class_type": "CLIPTextEncode", "inputs": {"clip": ["1", 1], "text": "x"}},
            "3": {"class_type": "KSampler", "inputs": {"model": ["1", 0], "seed": 1}}, "4": {"class_type": "VAEDecode", "inputs": {"vae": ["1", 2]}}});
        let made = put_in(graph, &[used("a"), used("b")]);
        assert_eq!((&made["2"]["inputs"]["clip"], &made["3"]["inputs"]["model"], &made["4"]["inputs"]["vae"]), (&json!(["1_lora1", 1]), &json!(["1_lora1", 0]), &json!(["1", 2])));
        assert_eq!((&made["1_lora0"]["inputs"]["model"], &made["1_lora1"]["inputs"]["clip"]), (&json!(["1", 0]), &json!(["1_lora0", 1])));
        let two = json!({"1": {"class_type": "UNETLoader", "inputs": {"unet_name": "wan_high_noise"}}, "2": {"class_type": "UNETLoader", "inputs": {"unet_name": "wan_low_noise"}},
            "3": {"class_type": "S", "inputs": {"model": ["1", 0]}}, "4": {"class_type": "S", "inputs": {"model": ["2", 0]}}});
        let made = put_in(two, &[used("fox_high"), used("fox_low")]);
        assert_eq!((made.as_object().unwrap().len(), &made["1_lora0"]["inputs"]["lora_name"], &made["2_lora1"]["inputs"]["lora_name"]), (6, &json!("fox_high"), &json!("fox_low")));
        assert_eq!(with_words("a cat", &[used("a")]), "fox style, a cat");
        assert_eq!(with_words("a cat, Fox Style", &[used("a")]), "a cat, Fox Style");
    }

    #[test]
    fn a_program_may_take_only_some_of_the_words() {
        let ink = Lora { words: "ink style, black lines, paper".into(), ..lora("ink", "z-image", true, false) };
        let prompt = |loras: Value| {
            let body = json!({ "loras": loras });
            let asked = asked(body.as_object().unwrap());
            with_words("a cat on Paper", &for_picture("z_image", std::slice::from_ref(&ink), asked.as_deref(), false).unwrap())
        };
        assert_eq!(prompt(json!(null)), "ink style, black lines, a cat on Paper", "what is said already is not said twice");
        assert_eq!(prompt(json!([{"id": "ink"}])), "ink style, black lines, a cat on Paper");
        assert_eq!(prompt(json!([{"id": "ink", "words": ["black lines"]}])), "black lines, a cat on Paper");
        assert_eq!(prompt(json!([{"id": "ink", "words": []}])), "a cat on Paper");
    }

    #[test]
    fn a_chat_model_chooses_from_those_that_fit() {
        let ink = Lora { about: "Ink drawings".into(), triggers: vec!["ink style".into(), "red ink".into()], ..lora("ink", "z-image", false, false) };
        let all = [ink, lora("late", "z-image", true, true), lora("oil", "sdxl", false, false)];
        let fit = to_choose("z_image_turbo", &all);
        assert_eq!(as_list(&fit), "- ink: Ink drawings [trigger words: ink style, red ink]");
        assert_eq!(picked(&fit, "A fox, Ink Style")[0]["words"], json!(["ink style"]));
        assert_eq!(picked(&fit, "A fox")[0]["words"], json!(["ink style", "red ink"]));
        let auto = |loras: Value| { let mut body = json!({ "loras": loras }).as_object().unwrap().clone(); (take_auto(&mut body), body.get("loras").cloned()) };
        assert_eq!(auto(json!("auto")), (true, None));
        assert_eq!(auto(json!(["auto", "oil"])), (true, Some(json!(["oil"]))));
        assert_eq!(auto(json!(["oil"])), (false, Some(json!(["oil"]))));
        assert_eq!(most_said(r#"{"a": {"fox": 3, "ink": 9}}"#), "ink, fox");
        assert_eq!((base_of("wan2.1_t2v_1.3B_fp16"), base_of("wan2.2_i2v_high_noise_14B")), ("wan-1.3b", "wan-14b"));
        assert_eq!(base_of("wan2.2_t2v_high_noise_14B"), "wan-14b-t2v");
        assert!(good_for("qwen_image_edit_2511").contains("given picture") && good_for("something").is_empty());
    }

    #[test]
    fn its_picture_is_the_hubs_own_or_beside_the_file_or_in_it() {
        let dir = std::env::temp_dir().join(format!("omni-lora-pictures-{}", std::process::id()));
        let (kept, loras) = (dir.join("kept"), dir.join("loras"));
        std::fs::create_dir_all(&kept).unwrap();
        std::fs::create_dir_all(&loras).unwrap();
        let png = b"\x89PNG small".to_vec();
        let write = |name: &str, thumbnail: &str| {
            let head = json!({"__metadata__": {"modelspec.thumbnail": thumbnail}}).to_string();
            let path = loras.join(name);
            std::fs::write(&path, [&(head.len() as u64).to_le_bytes()[..], head.as_bytes()].concat()).unwrap();
            (name.to_string(), Some(path))
        };
        let files = [write("inside.safetensors", "data:image/png;base64,iVBORyBpbg=="), write("beside.safetensors", ""), write("none.safetensors", ""), write("trick.safetensors", "data:image/svg+xml;base64,PHN2Zz4=")];
        std::fs::write(loras.join("beside.preview.png"), &png).unwrap();
        let of = |n: usize| { let all = all(&files, &BTreeMap::new(), &kept); (all[n].picture, picture(&kept, &all[n])) };
        assert_eq!(of(0), (true, Some(b"\x89PNG in".to_vec())));
        assert_eq!(of(1), (true, Some(png.clone())));
        assert_eq!(of(2), (false, None));
        assert_eq!(of(3).1, None, "only real pictures");
        std::fs::write(own_picture(&kept, "none"), &png).unwrap();
        assert_eq!(of(2), (true, Some(png)));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
