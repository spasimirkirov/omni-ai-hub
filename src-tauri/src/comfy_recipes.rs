//! The workflows ComfyUI is given, one for each family of models. Names of nodes, inputs and the
//! usual settings are those of ComfyUI's own templates (0.43). A model is offered only when its text
//! encoder and VAE are there too.

use serde_json::{json, Map, Value};

/// The names of the files ComfyUI sees, by folder.
#[derive(Debug, Clone, Default)]
pub struct Files {
    pub checkpoints: Vec<String>,
    pub diffusion: Vec<String>,
    pub encoders: Vec<String>,
    pub vaes: Vec<String>,
    pub loras: Vec<String>,
}

#[derive(Debug, Clone, Default)]
pub struct Wish {
    pub prompt: String,
    pub negative: Option<String>,
    pub width: u32,
    pub height: u32,
    pub seed: u64,
    pub steps: Option<u64>,
    pub cfg: Option<f64>,
    /// Pictures to change, as ComfyUI named them after the upload.
    pub pictures: Vec<String>,
    /// A video of so many pictures; 0 = one picture.
    pub frames: u32,
    /// Pictures a second of a video; None = as the model was taught.
    pub fps: Option<u32>,
    /// Nobody asked for this size: it may be made smaller for a small model.
    pub loose: bool,
    /// LoRAs a program named; None = those the user has turned on.
    pub loras: Option<Vec<crate::comfy_loras::Asked>>,
}

/// Pictures a second, as Wan 2.2 5B was taught.
pub const FPS: u32 = 24;
/// And as the big one was taught.
const BIG_FPS: u32 = 16;
/// The most pictures Wan 2.1 and the big 2.2 make at once: five seconds. Longer ones turn back to the beginning.
pub const MOST: u32 = 81;

/// What a video model does best, from the cards of the models. More is possible, takes much longer and often looks worse.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MadeFor {
    /// Its best size, lying.
    pub size: (u32, u32),
    pub seconds: f64,
    pub fps: u32,
    /// The usual size is 832x480.
    pub small: bool,
    /// It cannot make more pictures than this.
    pub most: Option<u32>,
}

/// `inside`: the workflow, for one of the user. None: a model the Hub does not know.
pub fn made_for(id: &str, inside: &str) -> Option<MadeFor> {
    let name = format!("{id} {inside}").to_lowercase().replace(['-', '.', ' ', '\\', '/'], "_");
    let wan = |size, small| Some(MadeFor { size, seconds: 5.0, fps: BIG_FPS, small, most: Some(MOST) });
    match () {
        _ if name.contains("wan2_2_ti2v_5b") => Some(MadeFor { size: (1280, 704), seconds: 5.0, fps: FPS, small: false, most: None }),
        _ if name.contains("wan2_2_") && name.contains("14b") => wan((1280, 720), true),
        _ if name.contains("wan2_1_") && (name.contains("1_3b") || name.contains("480p")) => wan((832, 480), true),
        _ if name.contains("wan2_1_") && name.contains("14b") => wan((1280, 720), true),
        _ => None,
    }
}

/// A size with the shape of this one and about so many points, in steps of 32.
pub fn like_size((width, height): (u32, u32), points: u32) -> (u32, u32) {
    let ratio = (f64::from(width) / f64::from(height)).clamp(0.4, 2.5);
    let side = |n: f64| ((n / 32.0).round() as u32 * 32).clamp(256, 1280);
    (side((f64::from(points) * ratio).sqrt()), side((f64::from(points) / ratio).sqrt()))
}

/// As many as `seconds` need at this speed: always 4n + 1.
fn frames_at(wish: &Wish, fps: u32) -> u32 {
    (f64::from(wish.frames.max(1) - 1) / f64::from(FPS) * f64::from(fps) / 4.0).round().max(1.0) as u32 * 4 + 1
}
/// What a video should not look like, when nothing is said.
pub const NOT_IN_FILMS: &str = "blurry, low quality, still picture, distorted, deformed, extra limbs, watermark, subtitles, jpeg artifacts";

#[derive(Debug, Clone, Copy, PartialEq)]
enum Family {
    Flux3Klein,
    Flux2Klein,
    ZImage,
    Qwen21,
    QwenEdit,
    QwenImage,
    Anima,
    Flux1,
    Checkpoint,
}

struct Parts {
    encoders: Vec<String>,
    vae: String,
    /// Makes it answer in a few steps.
    quick: Option<String>,
}

fn bare(file: &str) -> String {
    file.rsplit(['/', '\\']).next().unwrap_or(file).to_lowercase().replace(['-', '.', ' '], "_")
}

fn family(folder: &str, file: &str) -> Option<Family> {
    let name = bare(file);
    let has = |words: &[&str]| words.iter().any(|w| name.contains(w));
    // Video, sound, 3D and helpers are not made with these workflows.
    if has(&["video", "wan2", "wan_", "ltx", "hunyuan", "svd", "ace_step", "audio", "trellis", "pixal3d", "anisora", "inpaint", "fill", "canny", "depth", "controlnet", "refiner", "upscale", "mochi", "cosmos", "layered"]) {
        return None;
    }
    if folder == "checkpoints" {
        return (!has(&["flux", "qwen", "z_image", "sd3", "aura", "lumina", "chroma"])).then_some(Family::Checkpoint);
    }
    Some(match () {
        _ if has(&["flux3_image_klein", "flux_3_image_klein"]) => Family::Flux3Klein,
        _ if has(&["flux_2_klein_4b", "flux2_klein_4b", "flux_2_klein_base_4b", "flux2_klein_base_4b"]) => Family::Flux2Klein,
        _ if has(&["z_image"]) => Family::ZImage,
        _ if has(&["qwen_image_2_1"]) => Family::Qwen21,
        _ if has(&["qwen_image_edit"]) => Family::QwenEdit,
        _ if has(&["qwen_image"]) => Family::QwenImage,
        _ if has(&["anima_"]) || name.starts_with("anima") && !has(&["animagine", "animate"]) => Family::Anima,
        _ if has(&["flux1", "flux_1", "flux_dev", "flux_schnell"]) && !has(&["kontext", "redux"]) => Family::Flux1,
        _ => return None,
    })
}

fn parts(family: Family, file: &str, files: &Files) -> Result<Parts, &'static str> {
    let find = |list: &[String], words: &[&str], not: &[&str]| {
        list.iter().find(|f| words.iter().all(|w| bare(f).contains(w)) && !not.iter().any(|w| bare(f).contains(w))).cloned()
    };
    let encoder = |words: &[&str], not: &[&str], name| find(&files.encoders, words, not).ok_or(name);
    let vae = |words: &[&str], not: &[&str], name| find(&files.vaes, words, not).ok_or(name);
    let one = |encoder: String, vae: String| Parts { encoders: vec![encoder], vae, quick: None };
    Ok(match family {
        Family::Checkpoint => Parts { encoders: vec![], vae: String::new(), quick: None },
        Family::Flux3Klein => one(encoder(&["qwen3vl_4b"], &[], "qwen3vl_4b")?, vae(&["flux2"], &[], "flux2-vae")?),
        Family::Flux2Klein => one(encoder(&["qwen_3_4b"], &[], "qwen_3_4b")?, vae(&["flux2"], &[], "flux2-vae")?),
        Family::ZImage => one(encoder(&["qwen_3_4b"], &["flux2"], "qwen_3_4b")?, files.vaes.iter().find(|f| bare(f).starts_with("ae_")).cloned().ok_or("ae")?),
        Family::Qwen21 => one(encoder(&["qwen3vl_8b"], &[], "qwen3vl_8b")?, vae(&["qwen_image_2_1"], &[], "qwen_image_2.1_vae")?),
        Family::QwenEdit | Family::QwenImage => {
            let mark = ["2512", "2511", "2509"].into_iter().find(|m| file.contains(m)).unwrap_or("");
            let quick = find(&files.loras, &["qwen_image", "lightning", "4step", mark], &[]).filter(|f| bare(f).contains("edit") == (family == Family::QwenEdit));
            Parts { quick, ..one(encoder(&["qwen_2_5_vl_7b"], &[], "qwen_2.5_vl_7b")?, vae(&["qwen_image_vae"], &["2_1"], "qwen_image_vae")?) }
        }
        Family::Anima => one(encoder(&["qwen_3_06b"], &[], "qwen_3_06b_base")?, vae(&["qwen_image_vae"], &["2_1"], "qwen_image_vae")?),
        Family::Flux1 => Parts {
            encoders: vec![encoder(&["clip_l"], &[], "clip_l")?, encoder(&["t5xxl"], &["umt5"], "t5xxl")?],
            vae: files.vaes.iter().find(|f| bare(f).starts_with("ae_")).cloned().ok_or("ae")?, quick: None,
        },
    })
}

/// Would a checkpoint with this name be offered for pictures?
pub fn makes_pictures(checkpoint: &str) -> bool {
    family("checkpoints", checkpoint).is_some()
}

/// "folder/file" of everything that can make pictures here, and what is missing for the rest.
pub fn offered(files: &Files) -> (Vec<String>, Vec<(String, &'static str)>) {
    let (mut ready, mut missing) = (Vec::new(), Vec::new());
    for (folder, list) in [("checkpoints", &files.checkpoints), ("diffusion_models", &files.diffusion)] {
        for file in list {
            let Some(family) = family(folder, file) else { continue };
            match parts(family, file, files) {
                Ok(_) => ready.push(id_of(file)),
                Err(name) => missing.push((id_of(file), name)),
            }
        }
    }
    (ready, missing)
}

struct FilmParts {
    encoder: String,
    vae: String,
    /// The second model of the big Wan 2.2: the first one makes the movement, this one the details.
    details: Option<String>,
    /// What makes both of them answer in four steps.
    quick: Option<(String, String)>,
}

/// The big Wan 2.2: only from a first picture, and in a smaller size.
pub fn starts_from_a_picture(id: &str) -> bool {
    bare(id).contains("wan2_2_i2v_high_noise_14b")
}

/// Its sister, which knows only words. Both are two models that work one after the other.
fn is_big_from_words(id: &str) -> bool {
    bare(id).contains("wan2_2_t2v_high_noise_14b")
}

/// The smallest Wan, also only from words.
fn is_small_from_words(id: &str) -> bool {
    bare(id).contains("wan2_1_t2v_1_3b")
}

/// What a video model needs, when it is one the Hub knows and all of it is there.
fn film_parts(file: &str, files: &Files) -> Option<FilmParts> {
    let find = |list: &[String], word: &str| list.iter().find(|f| bare(f).contains(word)).cloned();
    let low = |list: &[String], high: &str| list.iter().find(|f| bare(f) == bare(high).replace("high_noise", "low_noise")).cloned();
    let encoder = find(&files.encoders, "umt5")?;
    if starts_from_a_picture(file) || is_big_from_words(file) {
        let kind = if starts_from_a_picture(file) { "wan2_2_i2v" } else { "wan2_2_t2v" };
        let quick = files.loras.iter().filter(|l| [kind, "lightx2v", "4step", "high_noise"].iter().all(|w| bare(l).contains(w)));
        let quick = quick.filter_map(|high| Some((high.clone(), low(&files.loras, high)?))).next();
        return Some(FilmParts { encoder, vae: find(&files.vaes, "wan_2_1_vae")?, details: Some(low(&files.diffusion, file)?), quick });
    }
    if is_small_from_words(file) {
        return Some(FilmParts { encoder, vae: find(&files.vaes, "wan_2_1_vae")?, details: None, quick: None });
    }
    bare(file).contains("wan2_2_ti2v_5b").then(|| Some(FilmParts { encoder, vae: find(&files.vaes, "wan2_2_vae")?, details: None, quick: None }))?
}

/// Which one serves best when nobody has chosen: the lowest. First those that make and change pictures quickly.
pub fn rank(id: &str) -> usize {
    let bare = bare(id);
    match ["flux_2_klein", "z_image_turbo", "flux3_image_klein", "qwen_image_2_1"].iter().position(|w| bare.contains(w)) {
        Some(place) => place,
        // It needs a picture to begin with.
        None if bare.contains("edit") => 10,
        None => 9,
    }
}

/// What makes the first picture of a video when none is given: a quick one for every style first.
pub fn for_a_first_picture(files: &Files) -> Option<String> {
    offered(files).0.into_iter().filter(|id| !bare(id).contains("edit")).min_by_key(|id| rank(id))
}

/// Everything that can make videos here.
pub fn films(files: &Files) -> Vec<String> {
    files.diffusion.iter().filter(|f| film_parts(f, files).is_some()).map(|f| id_of(f)).collect()
}

fn film(id: &str, files: &Files, wish: &Wish) -> Result<Value, String> {
    let (file, FilmParts { encoder, vae, details, quick }) = files.diffusion.iter().filter(|f| id_of(f) == id).find_map(|f| Some((f, film_parts(f, files)?)))
        .ok_or_else(|| format!("ComfyUI has no model \"{id}\" that makes videos, or its files are not all there"))?;
    let only_words = is_big_from_words(id) || is_small_from_words(id);
    if starts_from_a_picture(id) && wish.pictures.is_empty() {
        return Err(format!("\"{id}\" starts from a picture: add one"));
    }
    if only_words && !wish.pictures.is_empty() {
        return Err(format!("\"{id}\" makes videos only from words. For a picture choose another model, such as Wan 2.2 14B from a picture"));
    }
    let mut g = Graph::default();
    let load = |g: &mut Graph, file: &String, lora: Option<&String>, shift: f64| {
        let mut model = if file.ends_with(".gguf") { g.add("UnetLoaderGGUF", json!({"unet_name": file})) } else { g.add("UNETLoader", json!({"unet_name": file, "weight_dtype": "default"})) };
        if let Some(lora) = lora {
            model = g.add("LoraLoaderModelOnly", json!({"model": [model, 0], "lora_name": lora, "strength_model": 1.0}));
        }
        g.add("ModelSamplingSD3", json!({"model": [model, 0], "shift": shift}))
    };
    let clip = g.add("CLIPLoader", json!({"clip_name": encoder, "type": "wan", "device": "default"}));
    let vae = g.add("VAELoader", json!({"vae_name": vae}));
    let yes = g.add("CLIPTextEncode", json!({"clip": [clip, 0], "text": wish.prompt}));
    let no = g.add("CLIPTextEncode", json!({"clip": [clip, 0], "text": wish.negative.as_deref().unwrap_or(NOT_IN_FILMS)}));
    let first = wish.pictures.first().map(|first| g.add("LoadImage", json!({"image": first})));
    let mut start = json!({"vae": [vae, 0], "width": wish.width, "height": wish.height, "length": wish.frames, "batch_size": 1});
    if let Some(first) = first {
        start["start_image"] = json!([first, 0]);
    }
    let (sampled, fps) = if let Some(details) = details {
        // As in ComfyUI's own template for it: half of the steps with each model. It was taught 16
        // pictures a second and five seconds; longer ones turn back to the beginning.
        let steps = steps_of(wish, if quick.is_some() { 4 } else { 20 }).max(2);
        let cfg = wish.cfg.unwrap_or(if quick.is_some() { 1.0 } else { 3.5 });
        let (fast, fast_low) = quick.unzip();
        let high = load(&mut g, file, fast.as_ref(), 5.0);
        let low = load(&mut g, &details, fast_low.as_ref(), 5.0);
        let fps = wish.fps.unwrap_or(BIG_FPS);
        start["length"] = json!(frames_at(wish, fps).min(MOST));
        // Where the words, what is not wanted, and the empty film come from.
        let [yes, no, empty] = if only_words {
            let empty = g.add("EmptyHunyuanLatentVideo", json!({"width": wish.width, "height": wish.height, "length": start["length"], "batch_size": 1}));
            [json!([yes, 0]), json!([no, 0]), json!([empty, 0])]
        } else {
            (start["positive"], start["negative"]) = (json!([yes, 0]), json!([no, 0]));
            let start = g.add("WanImageToVideo", start);
            [json!([start, 0]), json!([start, 1]), json!([start, 2])]
        };
        let half = steps / 2;
        let moved = g.add("KSamplerAdvanced", json!({"model": [high, 0], "positive": yes, "negative": no, "latent_image": empty, "add_noise": "enable", "noise_seed": wish.seed,
            "steps": steps, "cfg": cfg, "sampler_name": "euler", "scheduler": "simple", "start_at_step": 0, "end_at_step": half, "return_with_leftover_noise": "enable"}));
        let done = g.add("KSamplerAdvanced", json!({"model": [low, 0], "positive": yes, "negative": no, "latent_image": [moved, 0], "add_noise": "disable", "noise_seed": 0,
            "steps": steps, "cfg": cfg, "sampler_name": "euler", "scheduler": "simple", "start_at_step": half, "end_at_step": steps, "return_with_leftover_noise": "disable"}));
        (done, fps)
    } else if only_words {
        // As in ComfyUI's own template for it.
        let fps = wish.fps.unwrap_or(BIG_FPS);
        let model = load(&mut g, file, None, 8.0);
        let empty = g.add("EmptyHunyuanLatentVideo", json!({"width": wish.width, "height": wish.height, "length": frames_at(wish, fps).min(MOST), "batch_size": 1}));
        let sampled = g.add("KSampler", json!({"model": [model, 0], "positive": [yes, 0], "negative": [no, 0], "latent_image": [empty, 0], "seed": wish.seed,
            "steps": steps_of(wish, 30), "cfg": wish.cfg.unwrap_or(6.0), "sampler_name": "uni_pc", "scheduler": "simple", "denoise": 1.0}));
        (sampled, fps)
    } else {
        let fps = wish.fps.unwrap_or(FPS);
        start["length"] = json!(frames_at(wish, fps));
        let model = load(&mut g, file, None, 8.0);
        let latent = g.add("Wan22ImageToVideoLatent", start);
        let sampled = g.add("KSampler", json!({"model": [model, 0], "positive": [yes, 0], "negative": [no, 0], "latent_image": [latent, 0], "seed": wish.seed,
            "steps": steps_of(wish, 20), "cfg": wish.cfg.unwrap_or(5.0), "sampler_name": "uni_pc", "scheduler": "simple", "denoise": 1.0}));
        (sampled, fps)
    };
    let decoded = g.add("VAEDecode", json!({"samples": [sampled, 0], "vae": [vae, 0]}));
    let film = g.add("CreateVideo", json!({"images": [decoded, 0], "fps": fps}));
    // ComfyUI has no way to only show a video: it also stays in its output folder.
    g.add("SaveVideo", json!({"video": [film, 0], "filename_prefix": "omni-ai-hub/video", "format": "mp4", "format.codec": "h264"}));
    Ok(Value::Object(g.0))
}

/// The name of a model for programs: its file without the ending.
pub fn id_of(file: &str) -> String {
    let file = file.replace('\\', "/");
    [".safetensors", ".sft", ".ckpt", ".gguf", ".pt"].iter().find_map(|e| file.strip_suffix(e)).unwrap_or(&file).to_string()
}

/// The same model, maybe saved with another precision: "flux-2-klein-4b-fp8" is "flux-2-klein-4b", only lighter.
pub fn same_model(a: &str, b: &str) -> bool {
    const PRECISION: [&str; 10] = ["fp8", "fp16", "fp32", "bf16", "int8", "float8", "scaled", "e4m3fn", "convrot", "opt"];
    let plain = |id: &str| -> Vec<String> {
        let name = id.rsplit('/').next().unwrap_or(id).to_lowercase();
        let mut words: Vec<String> = name.split(['-', '_', '.']).map(String::from).collect();
        while words.len() > 1 && words.last().is_some_and(|w| PRECISION.contains(&w.as_str())) {
            words.pop();
        }
        words
    };
    plain(a) == plain(b)
}

/// A workflow while it is built: ids go up by themselves.
#[derive(Default)]
struct Graph(Map<String, Value>);

impl Graph {
    fn add(&mut self, class: &str, inputs: Value) -> String {
        let id = (self.0.len() + 1).to_string();
        self.0.insert(id.clone(), json!({"class_type": class, "inputs": inputs}));
        id
    }
}

fn steps_of(wish: &Wish, usual: u64) -> u64 {
    wish.steps.unwrap_or(usual).clamp(1, 150)
}

/// The workflow for a model, ready to be sent.
pub fn workflow(id: &str, files: &Files, wish: &Wish) -> Result<Value, String> {
    if wish.frames > 0 {
        return film(id, files, wish);
    }
    let found = [("checkpoints", &files.checkpoints), ("diffusion_models", &files.diffusion)].into_iter().find_map(|(folder, list)| {
        let file = list.iter().find(|f| id_of(f) == id)?;
        Some((family(folder, file)?, file))
    });
    let (family, file) = found.ok_or_else(|| format!("ComfyUI has no model \"{id}\" the Hub knows how to use"))?;
    let parts = parts(family, file, files).map_err(|name| format!("\"{id}\" also needs the file {name}, which ComfyUI does not have"))?;
    let name = bare(file);
    let mut g = Graph::default();
    let edit = !wish.pictures.is_empty();
    if family == Family::QwenEdit && !edit {
        return Err(format!("\"{id}\" only changes a picture that is there. Add one to change, or for a new one choose another model for pictures, such as Z-Image or Flux Klein."));
    }
    if edit && matches!(family, Family::ZImage | Family::QwenImage | Family::Anima | Family::Flux1) {
        return Err(format!("\"{id}\" only makes new pictures. For changing one use Flux Klein or Qwen Image Edit."));
    }
    let picture = |g: &mut Graph, name: &String| g.add("LoadImage", json!({"image": name}));
    let end = |g: &mut Graph, samples: Value, vae: Value| {
        let decoded = g.add("VAEDecode", json!({"samples": samples, "vae": vae}));
        // Kept by the Hub, so not a second time in ComfyUI's own folder.
        g.add("PreviewImage", json!({"images": [decoded, 0]}));
    };
    let size = json!({"width": wish.width, "height": wish.height, "batch_size": 1});
    let negative = wish.negative.clone().unwrap_or_default();

    if family == Family::Checkpoint {
        let model = g.add("CheckpointLoaderSimple", json!({"ckpt_name": file}));
        let quick = ["turbo", "lightning", "hyper", "lcm"].iter().any(|w| name.contains(w));
        let (steps, cfg, sampler, scheduler) = match () {
            _ if quick => (8, 1.5, "euler", "sgm_uniform"),
            _ if name.contains("animagine") => (28, 5.0, "euler_ancestral", "normal"),
            _ => (25, 7.0, "dpmpp_2m", "karras"),
        };
        let usual = if name.contains("animagine") { "lowres, bad anatomy, bad hands, text, error, missing finger, extra digits, cropped, worst quality, low quality, jpeg artifacts, signature, watermark, blurry" } else { "lowres, blurry, deformed, bad anatomy, extra limbs, watermark, text, signature" };
        let yes = g.add("CLIPTextEncode", json!({"clip": [model, 1], "text": wish.prompt}));
        let no = g.add("CLIPTextEncode", json!({"clip": [model, 1], "text": wish.negative.as_deref().unwrap_or(usual)}));
        let (latent, change) = match wish.pictures.first() {
            Some(first) => {
                let loaded = picture(&mut g, first);
                let scaled = g.add("ImageScaleToTotalPixels", json!({"image": [loaded, 0], "upscale_method": "lanczos", "megapixels": 1.0, "resolution_steps": 8}));
                (g.add("VAEEncode", json!({"pixels": [scaled, 0], "vae": [model, 2]})), 0.6)
            }
            None => (g.add("EmptyLatentImage", size), 1.0),
        };
        let sampled = g.add("KSampler", json!({"model": [model, 0], "positive": [yes, 0], "negative": [no, 0], "latent_image": [latent, 0], "seed": wish.seed,
            "steps": steps_of(wish, steps), "cfg": wish.cfg.unwrap_or(cfg), "sampler_name": sampler, "scheduler": scheduler, "denoise": change}));
        end(&mut g, json!([sampled, 0]), json!([model, 2]));
        return Ok(Value::Object(g.0));
    }

    let model = if file.ends_with(".gguf") { g.add("UnetLoaderGGUF", json!({"unet_name": file})) } else { g.add("UNETLoader", json!({"unet_name": file, "weight_dtype": "default"})) };
    let kind = match family {
        Family::Flux3Klein => "flux3",
        Family::Flux2Klein => "flux2",
        Family::ZImage => "lumina2",
        Family::Anima => "stable_diffusion",
        _ => "qwen_image",
    };
    let clip = match parts.encoders.as_slice() {
        [one] => g.add("CLIPLoader", json!({"clip_name": one, "type": kind, "device": "default"})),
        [l, t5, ..] => g.add("DualCLIPLoader", json!({"clip_name1": l, "clip_name2": t5, "type": "flux", "device": "default"})),
        [] => return Err("It has no text encoder".into()),
    };
    let vae = g.add("VAELoader", json!({"vae_name": parts.vae}));
    let text = |g: &mut Graph, text: &str| g.add("CLIPTextEncode", json!({"clip": [clip, 0], "text": text}));
    let sample = |g: &mut Graph, model: Value, yes: Value, no: Value, latent: Value, steps: u64, cfg: f64, sampler: &str| {
        g.add("KSampler", json!({"model": model, "positive": yes, "negative": no, "latent_image": latent, "seed": wish.seed, "steps": steps_of(wish, steps),
            "cfg": wish.cfg.unwrap_or(cfg), "sampler_name": sampler, "scheduler": "simple", "denoise": 1.0}))
    };
    let custom = |g: &mut Graph, guider: String, sigmas: String, latent: Value| {
        let noise = g.add("RandomNoise", json!({"noise_seed": wish.seed}));
        let sampler = g.add("KSamplerSelect", json!({"sampler_name": "euler"}));
        g.add("SamplerCustomAdvanced", json!({"noise": [noise, 0], "guider": [guider, 0], "sampler": [sampler, 0], "sigmas": [sigmas, 0], "latent_image": latent}))
    };

    let sampled = match family {
        Family::Flux3Klein => {
            let yes = text(&mut g, &wish.prompt);
            if edit {
                let no = g.add("ConditioningZeroOut", json!({"conditioning": [yes, 0]}));
                let mut inputs = json!({"positive": [yes, 0], "negative": [no, 0], "vae": [vae, 0], "resolution": "resize", "resolution.megapixels": 1.0});
                for (n, name) in wish.pictures.iter().enumerate() {
                    inputs[format!("images.image{n}")] = json!([picture(&mut g, name), 0]);
                }
                let seen = g.add("ReferenceMultiLatent", inputs);
                let steps = if name.contains("base") { 50 } else { 16 };
                sample(&mut g, json!([model, 0]), json!([seen, 0]), json!([seen, 1]), json!([seen, 2]), steps, 1.0, "euler")
            } else {
                let no = text(&mut g, &negative);
                let latent = g.add("EmptyFlux2LatentImage", size);
                sample(&mut g, json!([model, 0]), json!([yes, 0]), json!([no, 0]), json!([latent, 0]), 15, 1.0, "er_sde")
            }
        }
        Family::Flux2Klein => {
            let base = name.contains("base");
            let mut yes = text(&mut g, &wish.prompt);
            let mut no = if base { text(&mut g, &negative) } else { g.add("ConditioningZeroOut", json!({"conditioning": [yes, 0]})) };
            let (mut width, mut height) = (json!(wish.width), json!(wish.height));
            for (n, name) in wish.pictures.iter().enumerate() {
                let loaded = picture(&mut g, name);
                let scaled = g.add("ImageScaleToTotalPixels", json!({"image": [loaded, 0], "upscale_method": "nearest-exact", "megapixels": 1.0, "resolution_steps": 1}));
                let seen = g.add("VAEEncode", json!({"pixels": [scaled, 0], "vae": [vae, 0]}));
                yes = g.add("ReferenceLatent", json!({"conditioning": [yes, 0], "latent": [seen, 0]}));
                no = g.add("ReferenceLatent", json!({"conditioning": [no, 0], "latent": [seen, 0]}));
                if n == 0 {
                    let of = g.add("GetImageSize", json!({"image": [scaled, 0]}));
                    (width, height) = (json!([of, 0]), json!([of, 1]));
                }
            }
            let latent = g.add("EmptyFlux2LatentImage", json!({"width": width, "height": height, "batch_size": 1}));
            let sigmas = g.add("Flux2Scheduler", json!({"steps": steps_of(wish, if base { 20 } else { 4 }), "width": width, "height": height}));
            let guider = g.add("CFGGuider", json!({"model": [model, 0], "positive": [yes, 0], "negative": [no, 0], "cfg": wish.cfg.unwrap_or(if base { 5.0 } else { 1.0 })}));
            custom(&mut g, guider, sigmas, json!([latent, 0]))
        }
        Family::ZImage => {
            let turbo = name.contains("turbo");
            let shifted = g.add("ModelSamplingAuraFlow", json!({"model": [model, 0], "shift": 3.0}));
            let yes = text(&mut g, &wish.prompt);
            let no = if turbo { g.add("ConditioningZeroOut", json!({"conditioning": [yes, 0]})) } else { text(&mut g, &negative) };
            let latent = g.add("EmptySD3LatentImage", size);
            let (steps, cfg) = if turbo { (8, 1.0) } else { (25, 4.0) };
            sample(&mut g, json!([shifted, 0]), json!([yes, 0]), json!([no, 0]), json!([latent, 0]), steps, cfg, "res_multistep")
        }
        Family::Qwen21 => {
            let turbo = name.contains("turbo");
            let cached = g.add("QwenImage21Cache", json!({"model": [model, 0], "device": "auto", "dtype": "default"}));
            let mut inputs = json!({"clip": [clip, 0], "prompt": wish.prompt, "negative_prompt": negative, "resolution": 1024});
            if edit {
                inputs["vae"] = json!([vae, 0]);
                for (n, name) in wish.pictures.iter().take(10).enumerate() {
                    inputs[format!("images.image_{}", n + 1)] = json!([picture(&mut g, name), 0]);
                }
            }
            let said = g.add("TextEncodeQwenImage21", inputs);
            let latent = if edit { json!([said, 2]) } else { json!([g.add("EmptyLatentImage", size), 0]) };
            if turbo && wish.steps.is_none() {
                let sigmas = g.add("ManualSigmas", json!({"sigmas": "1.0, 0.978453, 0.95418, 0.926626, 0.89508, 0.845148, 0.704534, 0.414568, 0"}));
                let guider = g.add("CFGGuider", json!({"model": [cached, 0], "positive": [said, 0], "negative": [said, 1], "cfg": wish.cfg.unwrap_or(1.0)}));
                custom(&mut g, guider, sigmas, latent)
            } else {
                sample(&mut g, json!([cached, 0]), json!([said, 0]), json!([said, 1]), latent, 25, 1.0, "euler")
            }
        }
        Family::QwenEdit | Family::QwenImage => {
            let mut used = model.clone();
            if family == Family::QwenImage {
                if let Some(lora) = &parts.quick {
                    used = g.add("LoraLoaderModelOnly", json!({"model": [used, 0], "lora_name": lora, "strength_model": 1.0}));
                }
            }
            used = g.add("ModelSamplingAuraFlow", json!({"model": [used, 0], "shift": 3.1}));
            let (yes, no, latent) = if family == Family::QwenEdit {
                used = g.add("CFGNorm", json!({"model": [used, 0], "strength": 1.0}));
                if let Some(lora) = &parts.quick {
                    used = g.add("LoraLoaderModelOnly", json!({"model": [used, 0], "lora_name": lora, "strength_model": 1.0}));
                }
                let first = picture(&mut g, &wish.pictures[0]);
                let first = g.add("FluxKontextImageScale", json!({"image": [first, 0]}));
                let more: Vec<String> = wish.pictures.iter().skip(1).take(2).map(|p| picture(&mut g, p)).collect();
                let mut said = |prompt: &str| {
                    let mut inputs = json!({"clip": [clip, 0], "vae": [vae, 0], "prompt": prompt, "image1": [first, 0]});
                    for (n, id) in more.iter().enumerate() {
                        inputs[format!("image{}", n + 2)] = json!([id, 0]);
                    }
                    let said = g.add("TextEncodeQwenImageEditPlus", inputs);
                    g.add("FluxKontextMultiReferenceLatentMethod", json!({"conditioning": [said, 0], "reference_latents_method": "index_timestep_zero"}))
                };
                let (yes, no) = (said(&wish.prompt), said(&negative));
                (yes, no, g.add("VAEEncode", json!({"pixels": [first, 0], "vae": [vae, 0]})))
            } else {
                (text(&mut g, &wish.prompt), text(&mut g, &negative), g.add("EmptySD3LatentImage", size))
            };
            let (steps, cfg) = if parts.quick.is_some() { (4, 1.0) } else { (40, 3.0) };
            sample(&mut g, json!([used, 0]), json!([yes, 0]), json!([no, 0]), json!([latent, 0]), steps, cfg, "euler")
        }
        Family::Anima => {
            let yes = text(&mut g, &wish.prompt);
            let no = text(&mut g, wish.negative.as_deref().unwrap_or("worst quality, low quality, score_1, score_2, score_3, blurry, jpeg artifacts, sepia"));
            let latent = g.add("EmptyLatentImage", size);
            sample(&mut g, json!([model, 0]), json!([yes, 0]), json!([no, 0]), json!([latent, 0]), 30, 4.0, "euler")
        }
        Family::Flux1 => {
            let quick = name.contains("schnell");
            let said = text(&mut g, &wish.prompt);
            let yes = if quick { said.clone() } else { g.add("FluxGuidance", json!({"conditioning": [said, 0], "guidance": 3.5})) };
            let no = g.add("ConditioningZeroOut", json!({"conditioning": [said, 0]}));
            let latent = g.add("EmptySD3LatentImage", size);
            sample(&mut g, json!([model, 0]), json!([yes, 0]), json!([no, 0]), json!([latent, 0]), if quick { 4 } else { 20 }, 1.0, "euler")
        }
        Family::Checkpoint => unreachable!("built above"),
    };
    end(&mut g, json!([sampled, 0]), json!([vae, 0]));
    Ok(Value::Object(g.0))
}

/// Back from a link to the node where its number is written.
fn number_at(nodes: &Map<String, Value>, link: &Value) -> Option<(String, f64)> {
    let mut link = link;
    for _ in 0..6 {
        let id = link[0].as_str()?;
        let inputs = &nodes.get(id)?["inputs"];
        if let Some(number) = inputs["value"].as_f64() {
            return Some((id.into(), number));
        }
        link = ["value", "values.a"].iter().map(|k| &inputs[*k]).find(|v| v.is_array())?;
    }
    None
}

/// How many pictures a second a workflow shows, and how many it needs for the length that is asked: always 8n + 1, which all of them take.
fn frames_in(nodes: &Map<String, Value>, wish: &Wish) -> (Option<String>, u32) {
    let fps = nodes.values().map(|n| &n["inputs"]["fps"]).find(|v| !v.is_null());
    let (from, fps) = match fps {
        Some(v) if v.is_number() => (None, v.as_f64()),
        Some(link) => number_at(nodes, link).map_or((None, None), |(id, n)| (Some(id), Some(n))),
        None => (None, None),
    };
    let fps = wish.fps.map(f64::from).or(fps).filter(|f| (1.0..=120.0).contains(f) && wish.frames > 0);
    let frames = fps.map_or(wish.frames, |fps| (f64::from(wish.frames - 1) / f64::from(FPS) * fps / 8.0).round().max(1.0) as u32 * 8 + 1);
    let all = nodes.values().filter_map(|n| n["inputs"].as_object()).flat_map(Map::values).filter_map(Value::as_str).collect::<Vec<_>>().join(" ");
    (from, frames.min(made_for("", &all).and_then(|m| m.most).unwrap_or(u32::MAX)))
}

/// Pictures a second, everywhere the workflow says them: beside the video, or in the number it reads.
fn set_fps(nodes: &mut Map<String, Value>, fps: u32) {
    let from: Vec<String> = nodes.values().map(|n| &n["inputs"]["fps"]).filter(|v| v.is_array()).filter_map(|link| number_at(nodes, link)).map(|(id, _)| id).collect();
    for (id, node) in nodes.iter_mut() {
        if node["inputs"]["fps"].is_number() {
            node["inputs"]["fps"] = json!(fps);
        }
        if from.contains(id) {
            node["inputs"]["value"] = json!(fps);
        }
    }
}

/// Everybody who reads this gets the number instead.
fn put_for(nodes: &mut Map<String, Value>, link: &Value, want: u32) {
    for value in nodes.values_mut().filter_map(|n| n["inputs"].as_object_mut()).flat_map(|i| i.values_mut()) {
        if value == link {
            *value = json!(want);
        }
    }
}

/// The size and the length, where they are made: in the empty picture itself, or in the number it reads.
fn set_size(nodes: &mut Map<String, Value>, wish: &Wish) {
    let makers: Vec<String> = nodes.iter().filter(|(_, n)| {
        let (class, inputs) = (n["class_type"].as_str().unwrap_or_default(), &n["inputs"]);
        inputs["width"].is_array() && inputs["height"].is_array() && (class.starts_with("Empty") && class.contains("Latent") || !inputs["length"].is_null())
            || wish.frames > 0 && inputs["length"].is_array() && !inputs["width"].is_null()
    }).map(|(id, _)| id.clone()).collect();
    let (speed, frames) = frames_in(nodes, wish);
    for id in makers {
        for (key, want) in [("width", wish.width), ("height", wish.height), ("length", frames)] {
            let mut link = nodes[&id]["inputs"][key].clone();
            for _ in 0..6 {
                let Some((from, slot)) = link[0].as_str().map(String::from).zip(link[1].as_u64()) else { break };
                let Some(node) = nodes.get_mut(&from).filter(|_| want > 0) else { break };
                match node["class_type"].as_str() {
                    Some("PrimitiveInt") if node["inputs"]["value"].is_number() => {
                        node["inputs"]["value"] = json!(want);
                        break;
                    }
                    Some("PrimitiveInt") => link = node["inputs"]["value"].clone(),
                    Some("ResolutionSelector") => {
                        put_for(nodes, &json!([from, slot]), want);
                        break;
                    }
                    // Seconds by pictures a second: the seconds are set, as the sound may read them too.
                    Some("ComfyMathExpression") if key == "length" => {
                        let inputs = node["inputs"].clone();
                        let parts: Vec<String> = ["values.a", "values.b"].iter().filter_map(|k| number_at(nodes, &inputs[*k])).map(|(id, _)| id).collect();
                        let long = parts.iter().find(|p| parts.len() == 2 && speed.as_ref().is_some_and(|s| parts.contains(s) && s != *p));
                        match long.and_then(|id| nodes.get_mut(id)) {
                            Some(long) => {
                                let seconds = f64::from(wish.frames - 1) / f64::from(FPS);
                                long["inputs"]["value"] = if long["class_type"] == "PrimitiveInt" { json!(seconds.round().max(1.0) as u32) } else { json!(seconds) };
                            }
                            None => put_for(nodes, &json!([from, slot]), want),
                        }
                        break;
                    }
                    // Half of a side, or a side made round: the whole one is before it.
                    Some("ComfyMathExpression") if node["inputs"]["values.b"].is_null() && node["inputs"]["values.a"].is_array() => link = node["inputs"]["values.a"].clone(),
                    _ => break,
                }
            }
        }
    }
}

/// A workflow the user exported from ComfyUI ("Export (API)"): the prompt, the size, the seed and the
/// pictures are put in. `%prompt%` and the like win; without them the places are found.
pub fn fill_in(workflow: &Value, wish: &Wish) -> Result<Value, String> {
    let mut nodes = workflow.as_object().cloned().ok_or(NOT_API)?;
    if nodes.is_empty() || !nodes.values().all(|n| n["class_type"].is_string() && n["inputs"].is_object()) {
        return Err(NOT_API.into());
    }
    let marked = workflow.to_string().contains("%prompt%");
    let mut text_nodes = (Vec::new(), Vec::new());
    for node in nodes.values() {
        let guides = node["class_type"].as_str().is_some_and(|c| c.contains("Guider"));
        for input in ["positive", "conditioning", "cond1", "negative"].into_iter().filter(|i| guides || !i.starts_with("cond")) {
            let into = if input == "negative" { &mut text_nodes.1 } else { &mut text_nodes.0 };
            // Back from the sampler to the node where the words are written.
            let mut link = node["inputs"][input].clone();
            // The node that reads words another one makes: they are put there when no place before it is plain.
            let mut reader = None;
            for _ in 0..24 {
                let Some(id) = link.get(0).and_then(Value::as_str) else { break };
                let Some(from) = nodes.get(id) else { break };
                // A chat model that writes the words anew has orders of its own in its fields.
                let writes = from["class_type"].as_str().is_some_and(|c| c.contains("TextGenerate"));
                let no = if input == "negative" { "negative_prompt" } else { "" };
                if let Some(key) = [no, "text", "prompt", "value", "string", "clip_l", "t5xxl"].into_iter().find(|k| !writes && from["inputs"][*k].is_string()) {
                    into.push((id.to_string(), key));
                    reader = None;
                    break;
                }
                if let Some(key) = ["text", "prompt"].into_iter().find(|k| reader.is_none() && from["inputs"][*k].is_array() && from["class_type"].as_str().is_some_and(|c| c.contains("TextEncode"))) {
                    reader = Some((id.to_string(), key));
                }
                let next = ["text", "prompt", "conditioning", input, "positive", "conditioning_1", "source", "value"].into_iter().find(|k| !writes && from["inputs"][*k].is_array());
                let Some(next) = next else { break };
                link = from["inputs"][next].clone();
            }
            into.extend(reader);
        }
    }
    let frames = if marked { wish.frames } else { frames_in(&nodes, wish).1 };
    if !marked {
        set_size(&mut nodes, wish);
        if let Some(fps) = wish.fps.filter(|_| wish.frames > 0) {
            set_fps(&mut nodes, fps);
        }
    }
    let mut placed = marked;
    // In the order they were put in the workflow: a first picture comes before a last one.
    let mut places: Vec<(Vec<u64>, String)> = nodes.iter().filter(|(_, n)| n["class_type"] == "LoadImage").map(|(id, _)| (id.split(':').map(|n| n.parse().unwrap_or(u64::MAX)).collect(), id.clone())).collect();
    places.sort();
    let pictures: std::collections::BTreeMap<String, &String> = places.into_iter().map(|(_, id)| id).zip(&wish.pictures).collect();
    for (id, node) in nodes.iter_mut() {
        let class = node["class_type"].as_str().unwrap_or("").to_string();
        let Some(inputs) = node["inputs"].as_object_mut() else { continue };
        for (name, value) in inputs.iter_mut() {
            if let Some(text) = value.as_str() {
                let exact = match text {
                    "%width%" => Some(json!(wish.width)),
                    "%height%" => Some(json!(wish.height)),
                    "%seed%" => Some(json!(wish.seed)),
                    "%frames%" => Some(json!(wish.frames)),
                    _ => None,
                };
                *value = exact.unwrap_or_else(|| json!(text.replace("%prompt%", &wish.prompt).replace("%negative%", wish.negative.as_deref().unwrap_or(""))));
            }
            if (name == "seed" || name == "noise_seed") && value.is_number() {
                *value = json!(wish.seed);
            }
        }
        if class == "LoadImage" {
            if let Some(name) = pictures.get(id) {
                inputs.insert("image".into(), json!(name));
            }
        }
        if class.starts_with("Empty") && class.contains("Latent") && inputs.get("width").is_some_and(Value::is_number) && inputs.get("height").is_some_and(Value::is_number) {
            inputs.insert("width".into(), json!(wish.width));
            inputs.insert("height".into(), json!(wish.height));
        }
        // The node that makes room for a video.
        if wish.frames > 0 && inputs.get("length").is_some_and(|l| l.is_number() || l.is_array()) && inputs.get("width").is_some_and(Value::is_number) && inputs.get("height").is_some_and(Value::is_number) {
            inputs.insert("width".into(), json!(wish.width));
            inputs.insert("height".into(), json!(wish.height));
        }
        // How long a video is: "length" beside its size, or in the node that makes room for it.
        if wish.frames > 0 && inputs.get("length").is_some_and(Value::is_number) && inputs.contains_key("width") {
            inputs.insert("length".into(), json!(frames));
        }
        if !marked {
            let yes = text_nodes.0.iter().find(|(n, _)| n == id);
            if let Some((_, key)) = yes {
                inputs.insert((*key).into(), json!(wish.prompt));
                placed = true;
            }
            if let (Some((_, key)), Some(negative)) = (text_nodes.1.iter().find(|n| n.0 == *id && yes.is_none_or(|y| y.1 != n.1)), &wish.negative) {
                inputs.insert((*key).into(), json!(negative));
            }
        }
    }
    let left = nodes.values().filter(|n| n["inputs"]["image"] == crate::comfy_ready::PICTURE).count();
    if left > 0 {
        let all = left + wish.pictures.len();
        return Err(format!("This workflow needs {}. Give {} with the request.", if all == 1 { "a picture".into() } else { format!("{all} pictures") }, if all == 1 { "it" } else { "them" }));
    }
    if !placed {
        return Err("The Hub did not find where the words go in this workflow. Write %prompt% there in ComfyUI and export it again.".into());
    }
    Ok(Value::Object(nodes))
}

const NOT_API: &str = "This is not a workflow for programs. In ComfyUI choose File › Export Workflow (API) and use that file.";

#[cfg(test)]
mod tests {
    use super::*;

    /// The files on a real computer.
    fn files() -> Files {
        let list = |names: &[&str]| names.iter().map(|n| n.to_string()).collect::<Vec<_>>();
        Files {
            checkpoints: list(&["animagine-xl-4.0.safetensors", "hunyuan3d-dit-v2-mv_fp16.safetensors", "sub\\my_turbo_xl.safetensors"]),
            diffusion: list(&["flux3-image-klein-bf16.safetensors", "qwen_image_2.1_turbo_int8_convrot.safetensors", "anima-preview3-base.safetensors", "flux-2-klein-4b-fp8.safetensors",
                "qwen_image_edit_2511_int8_convrot.safetensors", "z_image_turbo_bf16.safetensors", "wan2.2_i2v_high_noise_14B_fp8_scaled.safetensors", "trellis_2_int8_convrot.safetensors",
                "Index-anisora_V3.2_low_noise_model_float8_e4m3fn.safetensors", "flux1-dev-fp8.safetensors", "wan_animate_2.safetensors"]),
            encoders: list(&["qwen3vl_4b_fp8_scaled.safetensors", "qwen3vl_8b_int8_convrot.safetensors", "qwen_2.5_vl_7b_fp8_scaled.safetensors", "qwen_3_06b_base.safetensors", "qwen_3_4b.safetensors", "umt5_xxl_fp8_e4m3fn_scaled.safetensors"]),
            vaes: list(&["ae.safetensors", "flux2-vae.safetensors", "qwen_image_2.1_vae_bf16.safetensors", "qwen_image_vae.safetensors", "trellis_2_shape_vae_bf16.safetensors", "wan_2.1_vae.safetensors"]),
            loras: list(&["Qwen-Image-Edit-2511-Lightning-4steps-V1.0-bf16.safetensors", "wan2.2_i2v_A14b_high_noise_lora_rank64_lightx2v_4step_1022.safetensors"]),
        }
    }
    fn wish(pictures: &[&str]) -> Wish {
        Wish { prompt: "a red fox".into(), width: 1024, height: 768, seed: 7, pictures: pictures.iter().map(|p| p.to_string()).collect(), ..Default::default() }
    }
    fn node<'a>(graph: &'a Value, class: &str) -> &'a Value {
        &graph.as_object().unwrap().values().find(|n| n["class_type"] == class).unwrap_or_else(|| panic!("no {class}"))["inputs"]
    }

    #[test]
    fn a_video_starts_from_a_picture_when_there_is_one() {
        let files = Files { diffusion: vec!["wan2.2_ti2v_5B_fp16.safetensors".into()], encoders: vec!["umt5_xxl_fp8.safetensors".into()], vaes: vec!["wan_2.1_vae.safetensors".into(), "wan2.2_vae.safetensors".into()], ..Default::default() };
        assert_eq!(films(&files), ["wan2.2_ti2v_5B_fp16"]);
        assert!(films(&Files { vaes: vec!["wan_2.1_vae.safetensors".into()], ..files.clone() }).is_empty());
        let wish = Wish { prompt: "a cat".into(), width: 1280, height: 704, frames: 73, pictures: vec!["a.png".into()], ..Default::default() };
        let graph = workflow("wan2.2_ti2v_5B_fp16", &files, &wish).unwrap();
        let latent = graph.as_object().unwrap().values().find(|n| n["class_type"] == "Wan22ImageToVideoLatent").unwrap();
        assert_eq!((latent["inputs"]["length"].as_u64(), latent["inputs"]["start_image"].is_array()), (Some(73), true));
        assert!(workflow("wan2.2_ti2v_5B_fp16", &files, &Wish { frames: 0, ..wish }).is_err(), "it makes no single pictures");
    }

    #[test]
    fn the_big_wan_uses_both_of_its_models_and_what_makes_it_quick() {
        let list = |l: &[&str]| l.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        let id = "wan2.2_i2v_high_noise_14B_fp8_scaled";
        let files = Files {
            diffusion: list(&["wan2.2_i2v_high_noise_14B_fp8_scaled.safetensors", "wan2.2_i2v_low_noise_14B_fp8_scaled.safetensors", "z_image_turbo_bf16.safetensors", "flux-2-klein-4b-fp8.safetensors"]),
            encoders: list(&["umt5_xxl_fp8_e4m3fn_scaled.safetensors", "qwen_3_4b.safetensors"]), vaes: list(&["wan_2.1_vae.safetensors", "ae.safetensors", "flux2-vae.safetensors"]),
            loras: list(&["wan2.2_i2v_alone_lightx2v_4step_high_noise.safetensors", "wan2.2_i2v_lightx2v_4steps_lora_v1_high_noise.safetensors", "wan2.2_i2v_lightx2v_4steps_lora_v1_low_noise.safetensors"]), ..Default::default()
        };
        assert_eq!(films(&files), [id]);
        assert_eq!(for_a_first_picture(&files).unwrap(), "flux-2-klein-4b-fp8");
        let wish = Wish { prompt: "a cat".into(), width: 832, height: 480, frames: 73, pictures: vec!["a.png".into()], ..Default::default() };
        assert!(workflow(id, &files, &Wish { pictures: vec![], ..wish.clone() }).unwrap_err().contains("picture"));
        let all = |graph: &Value, class: &str| graph.as_object().unwrap().values().filter(|n| n["class_type"] == class).map(|n| n["inputs"].clone()).collect::<Vec<_>>();
        let graph = workflow(id, &files, &wish).unwrap();
        // Three seconds, at 16 pictures each.
        assert_eq!((node(&graph, "WanImageToVideo")["length"].as_u64(), node(&graph, "CreateVideo")["fps"].as_u64()), (Some(49), Some(16)));
        let steps = all(&graph, "KSamplerAdvanced").iter().map(|k| (k["start_at_step"].as_u64().unwrap(), k["end_at_step"].as_u64().unwrap(), k["cfg"].as_f64().unwrap())).collect::<Vec<_>>();
        assert!(steps.len() == 2 && steps.contains(&(0, 2, 1.0)) && steps.contains(&(2, 4, 1.0)), "{steps:?}");
        assert!(all(&graph, "LoraLoaderModelOnly").iter().all(|l| l["lora_name"].as_str().unwrap().contains("lora_v1")));
        let slow = workflow(id, &Files { loras: vec![], ..files.clone() }, &Wish { frames: 241, ..wish }).unwrap();
        assert_eq!((all(&slow, "KSamplerAdvanced")[0]["steps"].as_u64(), node(&slow, "WanImageToVideo")["length"].as_u64()), (Some(20), Some(81)));
        assert!(films(&Files { diffusion: list(&["wan2.2_i2v_high_noise_14B_fp8_scaled.safetensors"]), ..files }).is_empty());
    }

    #[test]
    fn those_that_know_only_words_take_no_picture() {
        let list = |l: &[&str]| l.iter().map(|x| format!("{x}.safetensors")).collect::<Vec<_>>();
        let files = Files {
            diffusion: list(&["wan2.2_t2v_high_noise_14B_fp8_scaled", "wan2.2_t2v_low_noise_14B_fp8_scaled", "wan2.1_t2v_1.3B_fp16"]), encoders: list(&["umt5_xxl_fp8_e4m3fn_scaled"]), vaes: list(&["wan_2.1_vae"]),
            loras: list(&["wan2.2_i2v_lightx2v_4steps_lora_v1_high_noise", "wan2.2_i2v_lightx2v_4steps_lora_v1_low_noise", "wan2.2_t2v_lightx2v_4steps_lora_v1.1_high_noise", "wan2.2_t2v_lightx2v_4steps_lora_v1.1_low_noise"]), ..Default::default()
        };
        assert_eq!(films(&files), ["wan2.2_t2v_high_noise_14B_fp8_scaled", "wan2.1_t2v_1.3B_fp16"]);
        for id in films(&files) {
            let wish = Wish { prompt: "a fox runs".into(), width: 832, height: 480, frames: 73, ..Default::default() };
            let graph = workflow(&id, &files, &wish).unwrap();
            assert_eq!(node(&graph, "EmptyHunyuanLatentVideo")["length"].as_u64(), Some(49));
            assert!(!graph.to_string().contains("wan2.2_i2v"), "each has its own quick LoRAs");
            assert!(workflow(&id, &files, &Wish { pictures: vec!["a.png".into()], ..wish }).unwrap_err().contains("only from words"));
        }
    }

    #[test]
    fn only_what_makes_pictures_and_is_whole_is_offered() {
        let (ready, missing) = offered(&files());
        assert_eq!(ready, ["animagine-xl-4.0", "sub/my_turbo_xl", "flux3-image-klein-bf16", "qwen_image_2.1_turbo_int8_convrot", "anima-preview3-base", "flux-2-klein-4b-fp8", "qwen_image_edit_2511_int8_convrot", "z_image_turbo_bf16"]);
        assert_eq!(missing, [("flux1-dev-fp8".to_string(), "clip_l")]);
    }

    #[test]
    fn every_link_leads_to_a_node_that_is_there() {
        for id in offered(&files()).0 {
            for pictures in [&[][..], &["a.png"][..], &["a.png", "b.png"][..]] {
                let Ok(graph) = workflow(&id, &files(), &wish(pictures)) else { continue };
                let nodes = graph.as_object().unwrap();
                for value in nodes.values().flat_map(|n| n["inputs"].as_object().unwrap().values()) {
                    if let Some(link) = value.as_array() {
                        assert!(nodes.contains_key(link[0].as_str().unwrap()), "{id}: {value}");
                    }
                }
                assert!(graph.to_string().contains("a red fox") && nodes.values().any(|n| n["class_type"] == "PreviewImage"));
                assert_eq!(nodes.values().filter(|n| n["class_type"] == "LoadImage").count(), if family("checkpoints", &id) == Some(Family::Checkpoint) && !id.contains("klein") { pictures.len().min(1) } else { pictures.len() }, "{id}");
            }
        }
    }

    #[test]
    fn the_right_helpers_and_settings_are_used() {
        let make = |id: &str, pictures: &[&str]| workflow(id, &files(), &wish(pictures)).unwrap();
        let z = make("z_image_turbo_bf16", &[]);
        assert_eq!((node(&z, "KSampler")["steps"].as_u64(), node(&z, "VAELoader")["vae_name"].as_str(), node(&z, "CLIPLoader")["type"].as_str()), (Some(8), Some("ae.safetensors"), Some("lumina2")));
        assert_eq!(node(&z, "EmptySD3LatentImage")["height"], 768);
        let edit = make("qwen_image_edit_2511_int8_convrot", &["a.png"]);
        assert_eq!((node(&edit, "KSampler")["steps"].as_u64(), node(&edit, "VAELoader")["vae_name"].as_str()), (Some(4), Some("qwen_image_vae.safetensors")), "the quick add-on is there, so 4 steps");
        assert!(workflow("qwen_image_edit_2511_int8_convrot", &files(), &wish(&[])).unwrap_err().contains("Add one"));
        assert!(workflow("z_image_turbo_bf16", &files(), &wish(&["a.png"])).unwrap_err().contains("Klein"));
        assert_eq!(node(&make("qwen_image_2.1_turbo_int8_convrot", &[]), "CLIPLoader")["clip_name"], "qwen3vl_8b_int8_convrot.safetensors");
        assert_eq!(node(&make("sub/my_turbo_xl", &[]), "CheckpointLoaderSimple")["ckpt_name"], "sub\\my_turbo_xl.safetensors");
        assert_eq!(node(&make("animagine-xl-4.0", &["a.png"]), "KSampler")["denoise"], 0.6);
    }

    #[test]
    fn the_first_one_makes_and_changes_pictures() {
        let mut ids = ["animagine-xl-4.0", "qwen_image_edit_2511_int8_convrot", "z_image_turbo_bf16", "flux-2-klein-4b-fp8"];
        ids.sort_by_key(|id| rank(id));
        assert_eq!(ids, ["flux-2-klein-4b-fp8", "z_image_turbo_bf16", "animagine-xl-4.0", "qwen_image_edit_2511_int8_convrot"]);
    }

    #[test]
    fn a_workflow_of_the_user_gets_the_words_the_size_and_the_seed() {
        let own = json!({
            "1": {"class_type": "KSampler", "inputs": {"seed": 1, "positive": ["5", 0], "negative": ["3", 0], "latent_image": ["4", 0]}},
            "2": {"class_type": "CLIPTextEncode", "inputs": {"text": "old", "clip": ["9", 0]}},
            "3": {"class_type": "CLIPTextEncode", "inputs": {"text": "bad", "clip": ["9", 0]}},
            "4": {"class_type": "EmptyLatentImage", "inputs": {"width": 512, "height": 512, "batch_size": 1}},
            "5": {"class_type": "FluxGuidance", "inputs": {"conditioning": ["2", 0], "guidance": 3.5}},
        });
        let done = fill_in(&own, &wish(&[])).unwrap();
        assert_eq!((&done["2"]["inputs"]["text"], &done["3"]["inputs"]["text"], &done["1"]["inputs"]["seed"], &done["4"]["inputs"]["width"]), (&json!("a red fox"), &json!("bad"), &json!(7), &json!(1024)));
        let marked = json!({"1": {"class_type": "X", "inputs": {"words": "photo of %prompt%, sharp", "w": "%width%"}}});
        let done = fill_in(&marked, &wish(&[])).unwrap();
        assert_eq!((&done["1"]["inputs"]["words"], &done["1"]["inputs"]["w"]), (&json!("photo of a red fox, sharp"), &json!(1024)));
        assert!(fill_in(&json!({"nodes": [], "links": []}), &wish(&[])).unwrap_err().contains("Export Workflow (API)"));
        assert!(fill_in(&json!({"1": {"class_type": "X", "inputs": {}}}), &wish(&[])).unwrap_err().contains("%prompt%"));
    }
}
