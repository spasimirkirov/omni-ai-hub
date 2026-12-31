//! Looking on Hugging Face for language models that Ollama and LM Studio can run (GGUF files).
//! They download by themselves (control.rs); here is only what there is, in which sizes, and whether it fits.

use reqwest::Client;
use serde::Serialize;
use serde_json::{json, Value};

use crate::comfy_lora_shop::{ask_page, HUGGING_FACE};
use crate::machine::Machine;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Size {
    /// What to write after the name, such as Q4_K_M.
    pub tag: String,
    /// About so many bytes, counted from its parameters; 0 = not known. The exact number is asked for before a download.
    pub size: u64,
    pub fit: &'static str,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Model {
    /// "hf.co/owner/name": "ollama/" or "lmstudio/" goes before it, ":" and the tag after it.
    pub id: String,
    pub name: String,
    pub by: String,
    pub page: String,
    pub downloads: u64,
    pub license: String,
    /// Tokens it can read; 0 = not said.
    pub context: u64,
    pub parameters: u64,
    pub services: Vec<&'static str>,
    /// From the smallest.
    pub sizes: Vec<Size>,
    /// The one of them to take on this computer.
    pub best: String,
}

#[derive(Debug, Default, Serialize)]
pub struct Page {
    pub found: Vec<Model>,
    pub next: String,
}

#[derive(Debug, Clone, Default, serde::Deserialize)]
#[serde(default)]
pub struct Wanted {
    pub words: String,
    /// chat, vision or embeddings
    pub service: String,
    pub newest: bool,
    /// Only those that fit whole on the graphics card.
    pub fits: bool,
    pub next: String,
}

/// Bits for one parameter, as measured on real files.
fn bits(tag: &str) -> f64 {
    let tag = tag.trim_start_matches("UD-");
    let table = [("BF16", 16.0), ("F16", 16.0), ("F32", 32.0), ("Q8", 8.5), ("Q6", 6.6), ("Q5", 5.75), ("Q4_K_S", 4.75), ("Q4", 5.0), ("IQ4", 4.6), ("Q3", 4.15), ("IQ3", 3.5), ("Q2", 3.35), ("IQ2", 2.8), ("IQ1", 2.2)];
    table.iter().find(|(start, _)| tag.starts_with(start)).map_or(0.0, |(_, bits)| *bits)
}

/// "Qwen3-4B-UD-Q4_K_XL.gguf" is UD-Q4_K_XL. None for parts of a split file, helpers and what is in folders.
fn tag_of(file: &str) -> Option<String> {
    static TAG: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| regex::Regex::new(r"(?i)[-._]((?:UD-)?(?:I?Q[1-8](?:_[0-9A-Z]+)*|BF16|F16|F32))\.gguf$").expect("a good pattern"));
    let low = file.to_lowercase();
    if file.contains('/') || ["mmproj", "imatrix", "dflash", "draft", "-mtp-"].iter().any(|w| low.contains(w)) {
        return None;
    }
    TAG.captures(file).map(|c| c[1].to_uppercase())
}

/// Hugging Face counts one file of the repository, sometimes a small helper: what the name says is right then.
fn parameters(name: &str, counted: u64) -> u64 {
    static BIG: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| regex::Regex::new(r"(?i)(?:^|[-_. ])(\d+(?:\.\d+)?)B(?:[-_. ]|$)").expect("a good pattern"));
    match BIG.captures(name).and_then(|c| c[1].parse::<f64>().ok()).map(|b| b * 1e9) {
        Some(named) if !(0.6..1.4).contains(&(counted as f64 / named)) => named as u64,
        _ => counted,
    }
}

/// Whether it fits with a conversation of some pages (8K tokens) beside it. What the conversation takes is counted from how big the
/// model is: about 1 GB for 8 billion parameters and 3 GB for 70.
pub fn fit_chat(size: u64, parameters: u64, machine: &Machine) -> &'static str {
    const GB: f64 = (1u64 << 30) as f64;
    let talk = 0.36 * (parameters as f64 / 1e9).sqrt();
    // 1.5 GB are counted beside every file already; 0.7 of them are for the program itself.
    if size == 0 { "" } else { crate::control::fit_of(size + ((talk + 0.7 - 1.5).max(0.0) * GB) as u64, machine) }
}

pub fn best(sizes: &[Size]) -> String {
    let usual = sizes.iter().find(|s| s.tag == "Q4_K_M");
    // A bigger one is better only a little; one below 3 bits is much worse.
    let fitting = || sizes.iter().rev().find(|s| s.fit == "fits" && bits(&s.tag) < 6.0 && bits(&s.tag) > 3.4);
    usual.filter(|s| s.fit != "too_big" && s.fit != "slower").or_else(fitting).or(usual.filter(|s| s.fit == "slower")).or_else(|| sizes.iter().rev().find(|s| s.fit == "slower")).or(usual).or(sizes.first()).map(|s| s.tag.clone()).unwrap_or_default()
}

fn model(said: &Value, embeds: bool, machine: &Machine) -> Option<Model> {
    let id = said["id"].as_str()?;
    let (by, name) = id.split_once('/')?;
    // Ollama and LM Studio do not have the sign-in of the Hub.
    if said["gated"] == true || said["gated"].is_string() {
        return None;
    }
    let files: Vec<&str> = said["siblings"].as_array()?.iter().filter_map(|f| f["rfilename"].as_str()).collect();
    let tags: Vec<&str> = said["tags"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    let parameters = parameters(name, said["gguf"]["total"].as_u64().unwrap_or(0));
    let mut sizes: Vec<Size> = vec![];
    for tag in files.iter().filter_map(|f| tag_of(f)) {
        if !sizes.iter().any(|s| s.tag == tag) {
            let size = (parameters as f64 * bits(&tag) / 8.0) as u64;
            sizes.push(Size { fit: if embeds { crate::control::fit_of(size, machine) } else { fit_chat(size, parameters, machine) }, size, tag });
        }
    }
    if sizes.is_empty() {
        return None;
    }
    sizes.sort_by(|a, b| a.size.cmp(&b.size).then_with(|| a.tag.cmp(&b.tag)));
    let services = if embeds { vec!["embeddings"] } else if files.iter().any(|f| f.to_lowercase().contains("mmproj")) { vec!["chat", "vision"] } else { vec!["chat"] };
    let short = ["-GGUF", "-gguf", "_GGUF", ".GGUF"].iter().fold(name, |n, end| n.strip_suffix(end).unwrap_or(n));
    Some(Model {
        id: format!("hf.co/{id}"), name: short.replace(['-', '_'], " "), by: by.into(), page: format!("{HUGGING_FACE}/{id}"), downloads: said["downloads"].as_u64().unwrap_or(0),
        license: tags.iter().find_map(|t| t.strip_prefix("license:")).unwrap_or("licence not said").into(),
        context: said["gguf"]["context_length"].as_u64().unwrap_or(0), parameters, services, best: best(&sizes), sizes,
    })
}

pub async fn search(client: &Client, wanted: &Wanted, machine: &Machine) -> Result<Page, String> {
    let kinds: &[&str] = match wanted.service.as_str() {
        "" | "chat" => &["text-generation", "image-text-to-text"],
        "vision" => &["image-text-to-text"],
        "embeddings" => &["sentence-similarity", "feature-extraction"],
        _ => return Err("Look for service=chat, vision or embeddings.".into()),
    };
    let from_here: Vec<Option<String>> = serde_json::from_str(&wanted.next).ok().filter(|l: &Vec<_>| l.len() == kinds.len()).unwrap_or_else(|| vec![Some(String::new()); kinds.len()]);
    let looks = kinds.iter().zip(from_here).map(|(kind, cursor)| {
        let mut query = vec![("filter", "gguf".to_string()), ("pipeline_tag", kind.to_string()), ("sort", if wanted.newest { "createdAt" } else { "downloads" }.into()), ("limit", "48".into())];
        query.extend(["gguf", "downloads", "tags", "gated", "siblings"].map(|part| ("expand", part.to_string())));
        if !wanted.words.trim().is_empty() {
            query.push(("search", wanted.words.trim().into()));
        }
        async move {
            let Some(cursor) = cursor else { return Ok((Value::Null, None)) };
            if !cursor.is_empty() {
                query.push(("cursor", cursor));
            }
            ask_page(client, &format!("{HUGGING_FACE}/api/models"), &query, None).await
        }
    });
    let (mut page, mut goes_on) = (Page::default(), vec![]);
    for answer in futures_util::future::join_all(looks).await {
        let (answer, next) = answer?;
        goes_on.push(next);
        page.found.extend(answer.as_array().into_iter().flatten().filter_map(|m| model(m, wanted.service == "embeddings", machine)).filter(|m| !wanted.fits || m.sizes.iter().any(|s| s.tag == m.best && s.fit == "fits")));
    }
    if !wanted.newest {
        page.found.sort_by_key(|m| std::cmp::Reverse(m.downloads));
    }
    if goes_on.iter().any(Option::is_some) {
        page.next = json!(goes_on).to_string();
    }
    Ok(page)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sizes_are_read_from_the_names_of_the_files() {
        let tags = ["Qwen3-4B-Q4_K_M.gguf", "Qwen3-4B-UD-Q4_K_XL.gguf", "model.q8_0.gguf", "a-BF16.gguf", "mmproj-a-BF16.gguf", "MTP/a-Q8_0.gguf", "a-Q8_0-00001-of-00002.gguf", "a-IQ4_XS.gguf", "README.md"].map(tag_of);
        assert_eq!(tags.map(|t| t.unwrap_or_default()), ["Q4_K_M", "UD-Q4_K_XL", "Q8_0", "BF16", "", "", "", "IQ4_XS", ""]);
    }

    #[test]
    fn a_helper_is_not_taken_for_the_whole_model() {
        assert_eq!(parameters("Qwen4-35B-A3B-UD-GGUF", 34_531_328), 35_000_000_000);
        assert_eq!(parameters("Qwen3-4B-GGUF", 4_022_468_096), 4_022_468_096);
        assert_eq!(parameters("gemma-4-E4B-it", 7_518_069_290), 7_518_069_290);
        assert_eq!(parameters("nomic-embed", 136_727_040), 136_727_040);
    }

    fn said(parameters: u64) -> Value {
        let files: Vec<Value> = ["m-Q8_0.gguf", "m-Q4_K_M.gguf", "m-Q3_K_M.gguf", "m-IQ1_S.gguf", "mmproj-m.gguf"].iter().map(|f| json!({"rfilename": f})).collect();
        json!({"id": "some/Nice-Model-GGUF", "gated": false, "downloads": 5, "tags": ["gguf", "license:mit"], "gguf": {"total": parameters, "context_length": 32768},
            "siblings": files})
    }

    #[test]
    fn the_best_one_is_the_usual_one_or_the_biggest_that_fits() {
        let machine = Machine { ram_total: 32 << 30, cards: vec![crate::machine::Card { total: 16 << 30, ..Default::default() }], ..Default::default() };
        let small = model(&said(4_000_000_000), false, &machine).unwrap();
        assert_eq!((small.name.as_str(), small.best.as_str(), small.sizes[0].tag.as_str(), &small.services), ("Nice Model", "Q4_K_M", "IQ1_S", &vec!["chat", "vision"]));
        assert_eq!(model(&said(26_000_000_000), false, &machine).unwrap().best, "Q3_K_M");
        let huge = model(&said(400_000_000_000), false, &machine).unwrap();
        assert!(huge.sizes.iter().all(|s| s.fit == "too_big"));
        let mut gated = said(1);
        gated["gated"] = json!("manual");
        assert_eq!(model(&gated, false, &machine), None);
    }

    #[test]
    fn the_conversation_needs_room_too() {
        let machine = Machine { ram_total: 32 << 30, cards: vec![crate::machine::Card { total: 16 << 30, ..Default::default() }], ..Default::default() };
        let size = 14 << 30;
        assert_eq!((fit_chat(size, 4_000_000_000, &machine), fit_chat(size, 24_000_000_000, &machine), fit_chat(0, 1, &machine)), ("fits", "slower", ""));
    }

    #[tokio::test]
    #[ignore = "asks the real site"]
    async fn hugging_face_has_models() {
        let client = crate::engine::client();
        for service in ["chat", "vision", "embeddings"] {
            let mut wanted = Wanted { service: service.into(), ..Default::default() };
            let first = search(&client, &wanted, &crate::machine::look()).await.unwrap();
            wanted.next = first.next.clone();
            let second = search(&client, &wanted, &crate::machine::look()).await.unwrap();
            println!("{service} {} {} {:?}", first.found.len(), second.found.len(), first.found.iter().take(3).map(|m| (&m.id, &m.best, m.parameters, m.sizes.iter().find(|s| s.tag == m.best).map(|s| s.size))).collect::<Vec<_>>());
            assert!(!first.found.is_empty() && second.found.iter().all(|m| first.found.iter().all(|f| f.id != m.id)));
        }
        // The size that was counted is near the one the registry says.
        let one = search(&client, &Wanted { words: "unsloth/Qwen3-4B-GGUF".into(), ..Default::default() }, &crate::machine::look()).await.unwrap();
        let counted = one.found.iter().find(|m| m.id == "hf.co/unsloth/Qwen3-4B-GGUF").unwrap().sizes.iter().find(|s| s.tag == "Q4_K_M").unwrap().size;
        let exact = crate::control::size_on_hugging_face(&client, "hf.co/unsloth/Qwen3-4B-GGUF:Q4_K_M").await.unwrap();
        assert!(counted.abs_diff(exact) < exact / 20, "{counted} {exact}");
        assert_eq!(crate::control::size_on_hugging_face(&client, "hf.co/unsloth/Qwen3-4B-GGUF:nope").await, Some(0));
    }
}
