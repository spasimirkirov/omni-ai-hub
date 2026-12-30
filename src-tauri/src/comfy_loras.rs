//! LoRAs: small files that teach a model a style, a character or a thing. Each belongs to one family of
//! models; which one is read from the beginning of the file, without loading it.

use std::collections::{BTreeMap, HashMap};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};

use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

use crate::comfy_recipes::id_of;

/// The families, and how people know them.
pub const BASES: [(&str, &str); 13] = [
    ("flux2-klein", "FLUX.2 Klein 4B"), ("flux2", "FLUX.2, the bigger ones"), ("flux3", "FLUX.3 Klein"), ("flux1", "FLUX.1"), ("z-image", "Z-Image"),
    ("qwen-image", "Qwen Image and Edit"), ("qwen-image-2.1", "Qwen Image 2.1"), ("sdxl", "Stable Diffusion XL"), ("sd15", "Stable Diffusion 1.5"), ("anima", "Anima"),
    ("wan-14b", "Wan 14B (video)"), ("wan-5b", "Wan 5B (video)"), ("", "Not known"),
];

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
    #[serde(skip_serializing_if = "Option::is_none")]
    pub base: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub adult: Option<bool>,
}

/// What its file says.
#[derive(Debug, Clone, PartialEq, Default)]
struct Told {
    base: &'static str,
    words: String,
    adult: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Lora {
    /// For programs: the file without its ending.
    pub id: String,
    #[serde(skip)]
    pub file: String,
    #[serde(rename = "for")]
    pub base: String,
    pub on: bool,
    pub strength: f64,
    pub words: String,
    pub adult: bool,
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

/// Asked for by a program: the id and maybe how strong.
pub type Asked = (String, Option<f64>);

fn plain(text: &str) -> String {
    text.to_lowercase().replace(['-', '.', ' ', '/', '\\'], "_")
}

/// The family a name speaks of.
fn by_name(text: &str) -> &'static str {
    let name = plain(text);
    let has = |words: &[&str]| words.iter().any(|w| name.contains(w));
    match () {
        _ if has(&["wan2_2_ti2v_5b", "wan22_5b", "wan_5b", "wan2_2_5b"]) => "wan-5b",
        _ if has(&["wan2", "wan_2", "wan_14b", "wan22"]) => "wan-14b",
        _ if has(&["qwen_image_2_1", "qwen_image21"]) => "qwen-image-2.1",
        _ if has(&["qwen_image", "qwen_edit", "qie_2", "qie2"]) => "qwen-image",
        _ if has(&["z_image", "zimage"]) => "z-image",
        _ if has(&["flux3", "flux_3"]) => "flux3",
        _ if has(&["klein_9b", "klein9b", "flux2_dev", "flux_2_dev"]) => "flux2",
        _ if has(&["klein", "flux2", "flux_2"]) => "flux2-klein",
        _ if has(&["flux"]) => "flux1",
        _ if has(&["sdxl", "xl_v1", "xl_base", "_xl", "pony", "illustrious", "noobai"]) => "sdxl",
        _ if has(&["sd_1_5", "sd15", "sd1_5", "sd_v1", "stable_diffusion_v1", "v1_5"]) => "sd15",
        _ if name.starts_with("anima") && !name.starts_with("animat") && !name.starts_with("animag") => "anima",
        _ => "",
    }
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

pub fn is_adult(text: &str) -> bool {
    let name = plain(text);
    name.split('_').any(|w| ["nsfw", "r18", "xxx", "porn", "hentai", "nude", "nudity", "explicit", "sex", "adult", "18+", "naked"].contains(&w))
        || ["nsfw", "hentai", "undress", "nudify", "porn", "uncensored", "sexy", "lewd", "erotic", "boob", "breast"].iter().any(|w| name.contains(w))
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

fn told(file: &str, header: Option<Map<String, Value>>) -> Told {
    let mut parts = header.unwrap_or_default();
    let notes = parts.remove("__metadata__").unwrap_or_default();
    let note = |name: &str| notes[name].as_str().unwrap_or_default();
    let found = [by_name(note("modelspec.architecture")), by_name(note("ss_base_model_version")), by_parts(&parts), by_name(file)];
    // Trainers write only "flux2": the parts say which one.
    let base = match (found.iter().find(|b| !b.is_empty()).copied().unwrap_or_default(), by_parts(&parts)) {
        ("flux2-klein", "flux2") => "flux2",
        (base, _) => base,
    };
    let words = note("modelspec.trigger_phrase").trim();
    let tags = ["ss_tag_frequency", "modelspec.tags", "modelspec.title", "modelspec.description"].iter().any(|n| is_adult(&note(n).replace(['"', ',', ':', '{', '}', '(', ')'], " ")));
    Told { base, words: words.chars().take(300).collect(), adult: is_adult(file) || tags }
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

/// All of them, with what the user has said. `files`: the name for ComfyUI, and where it lies when that is known.
pub fn all(files: &[(String, Option<PathBuf>)], chosen: &BTreeMap<String, Chosen>) -> Vec<Lora> {
    files.iter().map(|(file, path)| {
        let (id, told) = (id_of(file), told_by(file, path.as_deref()));
        let said = chosen.get(&id).cloned().unwrap_or_default();
        let helper = is_helper(file);
        Lora {
            base: said.base.unwrap_or_else(|| told.base.into()), on: said.on && !helper, strength: if said.strength == 0 { 1.0 } else { f64::from(said.strength) / 100.0 },
            words: said.words.unwrap_or(told.words), adult: said.adult.unwrap_or(told.adult), helper, id, file: file.clone(),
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

/// Which go with this picture: those the program names, else those that are on.
/// `adults`: the user has said they are 18 and want them. `of_somebody`: a picture was given, it may show a real person.
pub fn for_picture(model: &str, all: &[Lora], asked: Option<&[Asked]>, adults: bool, of_somebody: bool) -> Result<Vec<Used>, String> {
    let base = base_of(model);
    let used = |l: &Lora, strength: Option<f64>| Used { file: l.file.clone(), strength: strength.unwrap_or(l.strength), words: l.words.clone() };
    let Some(asked) = asked else {
        return Ok(all.iter().filter(|l| l.on && !l.helper && l.base == base && (!l.adult || adults && !of_somebody)).map(|l| used(l, None)).collect());
    };
    asked.iter().map(|(name, strength)| {
        let lora = all.iter().find(|l| l.id.eq_ignore_ascii_case(&id_of(name))).filter(|l| !l.adult || adults).ok_or_else(|| format!("There is no LoRA \"{name}\". GET /v1/hub/loras lists them."))?;
        if !lora.base.is_empty() && lora.base != base {
            let of = BASES.iter().find(|(id, _)| *id == lora.base).map_or(lora.base.as_str(), |(_, name)| name);
            return Err(format!("The LoRA \"{}\" is for {of}, not for \"{model}\".", lora.id));
        }
        if lora.adult && of_somebody {
            return Err(format!("The LoRA \"{}\" is for adults: it is used for new pictures only, not for changing one.", lora.id));
        }
        Ok(used(lora, *strength))
    }).collect()
}

/// The words the LoRAs listen to, before the prompt; those that are in it already are not said twice.
pub fn with_words(prompt: &str, loras: &[Used]) -> String {
    let lower = prompt.to_lowercase();
    let mut said: Vec<&str> = loras.iter().map(|l| l.words.trim()).filter(|w| !w.is_empty() && !lower.contains(&w.to_lowercase())).collect();
    said.push(prompt);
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

/// "loras": ["name", {"id": "name", "strength": 0.8}]
pub fn asked(body: &Map<String, Value>) -> Option<Vec<Asked>> {
    let list = body.get("loras")?.as_array()?;
    Some(list.iter().filter_map(|l| {
        let name = l.as_str().or_else(|| l["id"].as_str()).or_else(|| l["name"].as_str())?;
        Some((name.to_string(), l["strength"].as_f64().map(|s| s.clamp(-4.0, 4.0))))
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
        let mut noted = parts(&[("x", 1)]).unwrap();
        noted.insert("__metadata__".into(), json!({"ss_base_model_version": "sdxl_base_v1-0", "modelspec.trigger_phrase": "in the fox style"}));
        let told = told("a", Some(noted));
        assert_eq!((told.base, told.words.as_str(), told.adult), ("sdxl", "in the fox style", false));
        assert!(is_adult("Some-NSFW_v2.safetensors") && !is_adult("sussex-landscape") && is_helper("Qwen-Image-Lightning-4steps.safetensors"));
        assert_eq!([base_of("z_image_turbo_bf16"), base_of("animagine-xl-4.0"), base_of("anima-preview3-base"), base_of("flux-2-klein-4b-fp8"), base_of("wan2.2_i2v_high_noise_14B_fp8_scaled"), base_of("qwen_image_2.1_turbo")],
            ["z-image", "sdxl", "anima", "flux2-klein", "wan-14b", "qwen-image-2.1"]);
    }

    fn lora(id: &str, base: &str, on: bool, adult: bool) -> Lora {
        Lora { id: id.into(), file: format!("{id}.safetensors"), base: base.into(), on, strength: 0.8, words: String::new(), adult, helper: false }
    }

    #[test]
    fn those_that_are_on_go_only_with_their_own_model_and_a_program_may_name_others() {
        let all = [lora("fox", "z-image", true, false), lora("oil", "z-image", false, false), lora("ink", "sdxl", true, false), lora("late", "z-image", true, true)];
        let names = |asked: Option<&[Asked]>, adults, given| for_picture("z_image_turbo", &all, asked, adults, given).map(|l| l.into_iter().map(|u| u.file.replace(".safetensors", "")).collect::<Vec<_>>());
        assert_eq!(names(None, false, false).unwrap(), ["fox"]);
        assert_eq!(names(None, true, false).unwrap(), ["fox", "late"]);
        assert_eq!(names(None, true, true).unwrap(), ["fox"], "never on a picture somebody gave");
        assert!(names(Some(&[]), true, false).unwrap().is_empty());
        assert_eq!(names(Some(&[("OIL".into(), Some(0.5))]), false, false).unwrap(), ["oil"]);
        assert!(names(Some(&[("ink".into(), None)]), false, false).unwrap_err().contains("Stable Diffusion XL"));
        assert!(names(Some(&[("late".into(), None)]), false, false).unwrap_err().contains("no LoRA"));
        assert!(names(Some(&[("late".into(), None)]), true, true).unwrap_err().contains("new pictures only"));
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
}
