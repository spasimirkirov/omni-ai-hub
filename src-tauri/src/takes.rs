//! What can be set for a picture or a video with one model. For ComfyUI it is read off the workflow the Hub
//! would send: what is asked for and does not come out in it, the model does not take.

use serde::Serialize;
use serde_json::{json, Map, Value};

use crate::comfy_recipes::{made_for, MadeFor, Wish};

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Range {
    pub min: f64,
    /// Where a slider ends; more is taken too, but mostly does no good.
    pub max: f64,
    pub usual: f64,
}

/// What is not there cannot be set.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Takes {
    pub model: String,
    pub service: &'static str,
    /// {"normal": {"square": "1024x1024"}}. Empty: it chooses by itself.
    pub sizes: Map<String, Value>,
    /// The most pictures at once.
    pub n: u32,
    pub seed: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub steps: Option<Range>,
    /// Only for models that look at what must not be in the picture.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cfg: Option<Range>,
    /// With a cfg of 1 ComfyUI does not look at it.
    pub negative_prompt: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub seconds: Option<Range>,
    /// Pictures a second of a video.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fps: Option<Range>,
    /// The most pictures of one video, where there is such a limit: more a second means fewer seconds.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub most_frames: Option<u32>,
    /// What the model was made for. More takes much longer and often looks worse.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub best: Option<Best>,
    /// What the model is good for, in a few words.
    #[serde(skip_serializing_if = "str::is_empty")]
    pub about: &'static str,
    /// The kind of LoRAs that fit, as `for` in the list of LoRAs.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub loras: Option<String>,
    pub makes_new: bool,
    /// How many it cannot do without.
    pub pictures: u32,
    /// Can change a picture; for a video: can start from one.
    pub from_picture: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Best {
    pub size: String,
    pub seconds: f64,
}

const SHAPES: [(&str, u32, u32); 6] = [("square", 1024, 1024), ("portrait", 896, 1152), ("wide", 1216, 832), ("tall", 832, 1216), ("very_wide", 1344, 768), ("very_tall", 768, 1344)];

fn sizes(all: &[(&str, f64)]) -> Map<String, Value> {
    let side = |n: u32, by: f64| (f64::from(n) * by / 16.0).round() as u32 * 16;
    all.iter().map(|(name, by)| ((*name).into(), Value::Object(SHAPES.iter().map(|(shape, w, h)| ((*shape).into(), json!(format!("{}x{}", side(*w, *by), side(*h, *by))))).collect()))).collect()
}

/// Sizes the models were taught, and what they still do well.
fn picture_sizes(base: &str) -> Map<String, Value> {
    match base {
        "sd15" => sizes(&[("normal", 0.5), ("large", 0.75)]),
        "sdxl" => sizes(&[("small", 0.75), ("normal", 1.0)]),
        _ => sizes(&[("small", 0.75), ("normal", 1.0), ("large", 1.5)]),
    }
}

fn film_sizes(best: Option<&MadeFor>) -> Map<String, Value> {
    let small = json!({"wide": "832x480", "tall": "480x832", "square": "640x640"});
    let full = json!({"wide": "1280x704", "tall": "704x1280", "square": "960x960"});
    let named = match best {
        // One for small videos only.
        Some(b) if b.small && b.size.0 < 1000 => vec![("normal", small)],
        Some(b) if b.small => vec![("normal", small), ("large", full)],
        _ => vec![("small", small), ("normal", full)],
    };
    named.into_iter().map(|(name, list)| (name.to_string(), list)).collect()
}

/// For a model of a provider online: only what all of them understand.
pub fn online(model: &str, film: bool) -> Takes {
    let service = if film { "video" } else { "images" };
    if film {
        return Takes { service, n: 1, makes_new: true, ..Default::default() };
    }
    let sizes = if model.to_lowercase().contains("gpt-image") {
        Map::from_iter([("normal".to_string(), json!({"square": "1024x1024", "wide": "1536x1024", "tall": "1024x1536"}))])
    } else {
        sizes(&[("normal", 1.0)])
    };
    Takes { service, sizes, n: 10, makes_new: true, from_picture: true, ..Default::default() }
}

const NOT_THIS: &str = "omni-hub-not-this";
const SEED: u64 = 987_654_321;

/// Every value with this name in the workflow.
fn named<'a>(graph: &'a Value, name: &str) -> Vec<&'a Value> {
    graph.as_object().into_iter().flat_map(Map::values).filter_map(|n| n["inputs"].get(name)).collect()
}

/// `make` builds the workflow for a wish. None: it makes nothing here.
pub fn of_workflow(model: &str, film: bool, make: impl Fn(&Wish) -> Result<Value, String>) -> Option<Takes> {
    let wish_of = |many: u32| Wish {
        prompt: "a fox".into(), negative: Some(NOT_THIS.into()), width: 1040, height: 624, seed: SEED, frames: if film { 49 } else { 0 },
        pictures: vec!["a.png".into(); many as usize], ..Default::default()
    };
    let own = model.starts_with("workflow/");
    let pictures = if film && !own { 0 } else { (0..=10).find(|n| make(&wish_of(*n)).is_ok()).unwrap_or(0) };
    let wish = |given: bool| wish_of(if given { pictures.max(1) } else { 0 });
    let (new, given) = (make(&wish(false)), make(&wish(true)));
    let (makes_new, from_picture) = (new.is_ok() || film && !own, match (&new, &given) {
        // A workflow of the user takes a picture only when it has a place for one.
        (_, Ok(given)) if own => given.to_string().contains("\"a.png\""),
        (_, given) => given.is_ok(),
    });
    let given_too = given.is_ok();
    let graph = new.or(given).ok()?;
    let with = |steps, cfg| make(&Wish { steps, cfg, ..wish(!makes_new || film && given_too) }).unwrap_or_default();
    let said = graph.to_string();
    let steps = named(&with(Some(7), None), "steps").iter().any(|v| **v == json!(7)).then(|| {
        // One that works by a list of its own has one step less than numbers in it.
        let listed = || named(&graph, "sigmas").iter().find_map(|v| v.as_str()).map(|s| s.matches(',').count() as f64);
        let usual = named(&graph, "steps").iter().find_map(|v| v.as_f64()).or_else(listed).unwrap_or(20.0);
        Range { min: 1.0, max: if usual <= 10.0 { 30.0 } else { 80.0 }, usual }
    });
    let negative_prompt = said.contains(NOT_THIS);
    let cfg = (negative_prompt && named(&with(None, Some(3.25)), "cfg").iter().any(|v| **v == json!(3.25)))
        .then(|| Range { min: 1.0, max: 15.0, usual: named(&graph, "cfg").iter().find_map(|v| v.as_f64()).unwrap_or(1.0) });
    let base = crate::comfy_loras::base_of(model);
    let takes_size = ["width", "value"].iter().any(|k| named(&graph, k).iter().any(|v| **v == json!(1040)));
    let takes_length = film && make(&Wish { frames: 97, ..wish(!makes_new || given_too) }).is_ok_and(|longer| make(&wish(!makes_new || given_too)).is_ok_and(|g| g != longer));
    let best = made_for(model, if own { &said } else { "" }).filter(|_| film);
    let usual_fps = named(&graph, "fps").iter().find_map(|v| v.as_f64()).or(best.map(|b| f64::from(b.fps)));
    // What the workflow does with another speed: the number is in the video, or where the video reads it.
    let faster = || make(&Wish { fps: Some(37), ..wish(!makes_new || given_too) }).is_ok_and(|g| ["fps", "value"].iter().any(|k| named(&g, k).iter().any(|v| v.as_f64() == Some(37.0))));
    Some(Takes {
        model: String::new(), service: if film { "video" } else { "images" },
        sizes: match (takes_size, film) { (false, _) => Map::new(), (_, true) => film_sizes(best.as_ref()), _ => picture_sizes(if own { "" } else { base }) },
        n: if film { 1 } else { 10 }, seed: said.contains(&SEED.to_string()), steps, cfg, negative_prompt,
        seconds: (film && (!own || takes_length)).then(|| Range { min: 1.0, max: if best.is_some_and(|b| b.most.is_some()) { 5.0 } else { 10.0 }, usual: 3.0 }),
        fps: usual_fps.filter(|_| film && faster()).map(|usual| Range { min: 8.0, max: 30.0, usual }),
        most_frames: best.and_then(|b| b.most),
        best: best.map(|b| Best { size: format!("{}x{}", b.size.0, b.size.1), seconds: b.seconds }),
        about: if own { "" } else { crate::comfy_loras::good_for(model) }, loras: (!own).then(|| base.to_string()), makes_new, from_picture, pictures,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::comfy_recipes::{fill_in, workflow, Files};

    fn files() -> Files {
        let list = |names: &[&str]| names.iter().map(|n| format!("{n}.safetensors")).collect::<Vec<_>>();
        Files {
            checkpoints: list(&["juggernaut_xl"]),
            diffusion: list(&["flux-2-klein-4b-fp8", "z_image_turbo_bf16", "z_image_bf16", "qwen_image_2.1_turbo", "qwen_image_edit_2511", "wan2.2_i2v_high_noise_14B_fp8_scaled", "wan2.2_i2v_low_noise_14B_fp8_scaled", "wan2.2_ti2v_5B"]),
            encoders: list(&["qwen_3_4b", "qwen3vl_8b", "qwen_2.5_vl_7b", "umt5_xxl"]),
            vaes: list(&["flux2-vae", "ae", "qwen_image_2.1_vae", "qwen_image_vae", "wan_2.1_vae", "wan2.2_vae"]),
            loras: vec![],
        }
    }

    fn of(model: &str, film: bool) -> Takes {
        let files = files();
        of_workflow(model, film, |wish| workflow(model, &files, wish)).unwrap_or_else(|| panic!("{model}"))
    }

    #[test]
    fn each_model_says_only_what_it_takes() {
        let usual = |r: &Option<Range>| r.as_ref().map(|r| r.usual);
        let klein = of("flux-2-klein-4b-fp8", false);
        assert_eq!((usual(&klein.steps), usual(&klein.cfg), klein.negative_prompt, klein.seed, klein.from_picture, klein.makes_new), (Some(4.0), None, false, true, true, true));
        assert_eq!((klein.loras.as_deref(), &klein.sizes["large"]["square"], klein.seconds), (Some("flux2-klein"), &json!("1536x1536"), None));
        let turbo = of("z_image_turbo_bf16", false);
        assert_eq!((usual(&turbo.steps), turbo.negative_prompt, turbo.from_picture), (Some(8.0), false, false));
        let slow = of("z_image_bf16", false);
        assert_eq!((usual(&slow.steps), usual(&slow.cfg), slow.negative_prompt), (Some(25.0), Some(4.0), true));
        assert_eq!(usual(&of("qwen_image_2.1_turbo", false).steps), Some(8.0), "it has a list of its own");
        let edit = of("qwen_image_edit_2511", false);
        assert_eq!((edit.makes_new, edit.from_picture, edit.sizes.is_empty()), (false, true, true), "the size is that of the picture");
        let checkpoint = of("juggernaut_xl", false);
        assert_eq!((usual(&checkpoint.cfg), checkpoint.sizes.contains_key("large"), checkpoint.from_picture), (Some(7.0), false, true));
    }

    #[test]
    fn videos_have_seconds_and_their_own_sizes() {
        let small = of("wan2.2_ti2v_5B", true);
        assert_eq!((small.service, small.seconds.unwrap().max, &small.sizes["normal"]["wide"], small.n, small.from_picture), ("video", 10.0, &json!("1280x704"), 1, true));
        let big = of("wan2.2_i2v_high_noise_14B_fp8_scaled", true);
        assert_eq!((big.seconds.unwrap().max, &big.sizes["normal"]["wide"], big.makes_new, big.loras.as_deref()), (5.0, &json!("832x480"), true, Some("wan-14b")));
        assert_eq!(big.steps.unwrap().usual, 20.0);
        assert_eq!((big.fps.unwrap().usual, big.most_frames, big.best.unwrap()), (16.0, Some(81), Best { size: "1280x720".into(), seconds: 5.0 }));
        assert_eq!((small.fps.unwrap().usual, small.most_frames, small.best.unwrap().size.as_str()), (24.0, None, "1280x704"));
        // A workflow of the user with the smallest Wan: only what it was made for is offered.
        let flow = json!({"1": {"class_type": "UNETLoader", "inputs": {"unet_name": "wan2.1_t2v_1.3B_fp16.safetensors"}}, "2": {"class_type": "CLIPTextEncode", "inputs": {"text": "x"}},
            "3": {"class_type": "EmptyHunyuanLatentVideo", "inputs": {"width": 832, "height": 480, "length": 33, "batch_size": 1}}, "4": {"class_type": "KSampler", "inputs": {"seed": 1, "steps": 30, "cfg": 6.0, "positive": ["2", 0], "latent_image": ["3", 0]}},
            "5": {"class_type": "CreateVideo", "inputs": {"fps": 16, "images": ["4", 0]}}});
        let own = of_workflow("workflow/mine", true, |wish| fill_in(&flow, wish)).unwrap();
        assert_eq!((own.sizes.len(), own.seconds.unwrap().max, own.best.unwrap().size.as_str(), own.fps.unwrap().usual), (1, 5.0, "832x480", 16.0));
        let long = fill_in(&flow, &Wish { prompt: "a fox".into(), width: 832, height: 480, frames: 241, fps: Some(24), ..Default::default() }).unwrap();
        assert_eq!((&long["3"]["inputs"]["length"], &long["5"]["inputs"]["fps"]), (&json!(81), &json!(24)));
    }

    #[test]
    fn a_workflow_of_the_user_says_what_has_a_place_in_it() {
        let flow = json!({"1": {"class_type": "KSampler", "inputs": {"seed": 1, "steps": 20, "cfg": 7.0, "positive": ["2", 0], "negative": ["3", 0], "latent_image": ["4", 0]}},
            "2": {"class_type": "CLIPTextEncode", "inputs": {"text": "x"}}, "3": {"class_type": "CLIPTextEncode", "inputs": {"text": "y"}}, "4": {"class_type": "EmptyLatentImage", "inputs": {"width": 512, "height": 512}}});
        let takes = of_workflow("workflow/mine", false, |wish| fill_in(&flow, wish)).unwrap();
        assert_eq!((takes.seed, takes.negative_prompt, takes.steps, takes.cfg, takes.loras, takes.from_picture, takes.sizes.is_empty()), (true, true, None, None, None, false, false));
        let mut from = flow.clone();
        from["5"] = json!({"class_type": "LoadImage", "inputs": {"image": crate::comfy_ready::PICTURE}});
        from["6"] = from["5"].clone();
        let takes = of_workflow("workflow/two", false, |wish| fill_in(&from, wish)).unwrap();
        assert_eq!((takes.pictures, takes.makes_new, takes.from_picture), (2, false, true));
        assert!(of_workflow("workflow/none", false, |_| Err("no".into())).is_none());
        assert_eq!(online("gpt-image-2", false).sizes["normal"]["wide"], "1536x1024");
        assert!(online("veo", true).sizes.is_empty());
    }
}
