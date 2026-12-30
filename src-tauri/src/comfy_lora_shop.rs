//! LoRAs to download, looked up in Civitai (https://developer.civitai.com/site/reference/models.md) and
//! Hugging Face at the moment of asking: the Hub keeps no list of its own.

use reqwest::Client;
use serde::Serialize;
use serde_json::{json, Value};

use crate::comfy_get::{File, Pack};
use crate::comfy_loras::is_adult;
use crate::comfy_recipes::id_of;

/// Where its API is, unless the user wrote another address.
pub const CIVITAI: &str = "https://civitai.com/api/v1";
/// The place of its key in the store for keys.
pub const KEY: &str = "site/civitai";
pub const HUGGING_FACE: &str = "https://huggingface.co";
/// Its levels are bits: 1 and 2 are for everybody, from 4 up for adults.
const FOR_ALL: u64 = 3;
/// Civitai gives a bigger number to what it has blocked.
const WORST: u64 = 16;
/// A page is filled from so many answers at most.
const LOOKS: usize = 4;
const PAGE: usize = 24;
const BIGGEST: u64 = 8 << 30;

/// For each family its names in Civitai and in Hugging Face.
const SHELVES: [(&str, &[&str], &[&str]); 13] = [
    ("flux2-klein", &["Flux.2 Klein 4B", "Flux.2 Klein 4B-base"], &["black-forest-labs/FLUX.2-klein-4B", "black-forest-labs/FLUX.2-klein-base-4B"]),
    ("flux3", &["Flux.3 Klein", "Flux.3 Klein-base"], &[]),
    ("flux1", &["Flux.1 D", "Flux.1 S"], &["black-forest-labs/FLUX.1-dev", "black-forest-labs/FLUX.1-schnell"]),
    ("z-image", &["ZImageTurbo", "ZImageBase"], &["Tongyi-MAI/Z-Image-Turbo", "Tongyi-MAI/Z-Image"]),
    ("qwen-image", &["Qwen"], &["Qwen/Qwen-Image-Edit-2511", "Qwen/Qwen-Image-Edit-2509", "Qwen/Qwen-Image", "Qwen/Qwen-Image-2512"]),
    ("qwen-image-2.1", &["Qwen 2.1", "Qwen 2.1 Turbo"], &["Qwen/Qwen-Image-2.1"]),
    ("sdxl", &["SDXL 1.0"], &["stabilityai/stable-diffusion-xl-base-1.0", "cagliostrolab/animagine-xl-4.0"]),
    ("sd15", &["SD 1.5"], &["stable-diffusion-v1-5/stable-diffusion-v1-5", "runwayml/stable-diffusion-v1-5"]),
    ("anima", &["Anima"], &["circlestone-labs/Anima"]),
    ("wan-14b", &["Wan Video 2.2 I2V-A14B"], &["Wan-AI/Wan2.2-I2V-A14B"]),
    ("wan-14b-t2v", &["Wan Video 2.2 T2V-A14B"], &["Wan-AI/Wan2.2-T2V-A14B"]),
    ("wan-1.3b", &["Wan Video 1.3B t2v"], &["Wan-AI/Wan2.1-T2V-1.3B"]),
    ("wan-5b", &["Wan Video 2.2 TI2V-5B"], &["Wan-AI/Wan2.2-TI2V-5B"]),
];

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Found {
    /// "civitai" or "huggingface".
    pub from: &'static str,
    pub name: String,
    pub by: String,
    pub page: String,
    pub downloads: u64,
    pub license: String,
    pub adult: bool,
    /// Its maker gives it only to people who agreed to something on its page.
    pub gated: bool,
    /// What its maker says about it, without their HTML; "" = nothing.
    pub about: String,
    /// What it is filed under there.
    pub tags: Vec<String>,
    /// What its maker allows, one by one.
    pub terms: Vec<&'static str>,
    /// Small ones. Those of a LoRA for adults are veiled until the user wants to see them.
    pub pictures: Vec<String>,
    pub words: String,
    /// What can be downloaded: its name for `get`, how it is called, bytes (0 = not known yet).
    /// and the id the LoRA has once it is here.
    pub files: Vec<(String, String, u64, String)>,
}

#[derive(Debug, Default, PartialEq, Serialize)]
pub struct Page {
    pub found: Vec<Found>,
    /// To go on with; "" = that is all.
    pub next: String,
}

/// Never shown, whatever the user turned on: made for undressing people, or about children.
pub fn is_refused(text: &str) -> bool {
    let name = text.to_lowercase().replace(['-', '_', '.'], " ");
    ["undress", "nudify", "deepnude", "remove clothes", "clothes remov", "clothing remov", "remove clothing", "strip clothes", "underage", "loli", "shota", "jailbait"].iter().any(|w| name.contains(w))
}

/// Young people and pictures for adults do not go together.
fn is_about_the_young(text: &str) -> bool {
    let name = text.to_lowercase().replace(['-', '_', '.'], " ");
    name.split(|c: char| !c.is_alphanumeric()).any(|w| ["teen", "teens", "teenage", "teenager", "child", "children", "kid", "kids", "baby", "young", "younger", "schoolgirl", "minor"].contains(&w)) || name.contains("age slider")
}

/// Civitai says which ones show somebody real; Hugging Face does not, so its words have to do.
fn is_about_somebody_real(text: &str) -> bool {
    let name = text.to_lowercase().replace(['-', '_', '.'], " ");
    name.split(|c: char| !c.is_alphanumeric()).any(|w| ["celebrity", "celebrities", "celeb", "celebs", "actress", "actor", "influencer", "streamer", "youtuber", "deepfake", "faceswap", "lookalike"].contains(&w)) || name.contains("real person") || name.contains("face swap")
}

fn shelf(base: &str) -> Result<&'static (&'static str, &'static [&'static str], &'static [&'static str]), String> {
    SHELVES.iter().find(|(id, ..)| *id == base).ok_or_else(|| "Nothing is known for this kind of model.".into())
}

/// Civitai as the user set it up.
#[derive(Clone)]
pub struct Site {
    pub address: String,
    pub key: Option<String>,
    /// The key is that of a sign-in: it goes only to Civitai's own two addresses.
    pub signed_in: bool,
}

impl Site {
    /// The key goes only to the address the user gave and to Civitai's own two.
    pub fn takes_key(&self, address: &str) -> bool {
        let host = |a: &str| url::Url::parse(a).ok().filter(|u| u.scheme() == "https").and_then(|u| u.host_str().map(String::from));
        host(address).is_some_and(|h| ["civitai.com", "civitai.red"].contains(&h.as_str()) || !self.signed_in && Some(h) == host(&self.address))
    }

    /// Whether it answers, and whose key it is.
    pub async fn check(&self, client: &Client) -> Result<String, String> {
        ask(client, &format!("{}/models", self.address), &[("limit", "1".into())], None).await?;
        let Some(key) = &self.key else { return Ok("It works, without a key.".into()) };
        let me = ask(client, &format!("{}/me", self.address), &[], Some(key)).await.map_err(|_| "Civitai does not accept this key.")?;
        Ok(format!("It works. The key is of {}.", me["username"].as_str().unwrap_or("your account")))
    }
}

/// An address for the API: https only, and without a slash at the end. "" = Civitai's own.
pub fn address_of(typed: &str) -> Result<String, String> {
    let typed = typed.trim().trim_end_matches('/');
    if typed.is_empty() {
        return Ok(CIVITAI.into());
    }
    let url = url::Url::parse(typed).ok().filter(|u| u.scheme() == "https" && u.host_str().is_some() && u.username().is_empty() && u.query().is_none()).ok_or("The address begins with https://, as https://civitai.com/api/v1")?;
    Ok(if url.path() == "/" { format!("{typed}/api/v1") } else { typed.into() })
}

async fn ask(client: &Client, address: &str, query: &[(&str, String)], key: Option<&str>) -> Result<Value, String> {
    ask_page(client, address, query, key).await.map(|(said, _)| said)
}

/// Also the cursor of the next page, which Hugging Face puts in a header.
pub async fn ask_page(client: &Client, address: &str, query: &[(&str, String)], key: Option<&str>) -> Result<(Value, Option<String>), String> {
    let site = if address.starts_with(HUGGING_FACE) { "Hugging Face" } else { "Civitai" };
    let mut request = client.get(address);
    if let Some(key) = key {
        request = request.bearer_auth(key);
    }
    let answer = request.query(query).timeout(std::time::Duration::from_secs(30)).send().await.map_err(|_| format!("{site} does not answer. Look at your internet connection."))?;
    let next = answer.headers().get("link").and_then(|l| l.to_str().ok()).and_then(next_cursor);
    match answer.status().as_u16() {
        200 => answer.json().await.map(|said| (said, next)).map_err(|_| format!("{site} gave an answer the Hub does not understand.")),
        404 => Err("It is not there any more.".into()),
        429 => Err(format!("{site} wants you to wait a little.")),
        451 => Err(format!("{site} is not available in your country.")),
        other => Err(format!("{site} answered with an error ({other}).")),
    }
}

/// `<https://…?cursor=abc>; rel="next"`
fn next_cursor(link: &str) -> Option<String> {
    let (address, _) = link.split(',').find(|l| l.contains("rel=\"next\""))?.trim().strip_prefix('<')?.split_once('>')?;
    reqwest::Url::parse(address).ok()?.query_pairs().find(|(k, _)| k == "cursor").map(|(_, v)| v.into_owned())
}

fn text(v: &Value) -> String {
    v.as_str().unwrap_or_default().trim().to_string()
}

/// The start of a description in HTML as plain text.
pub fn plain(html: &str, name: &str) -> String {
    static PARTS: std::sync::LazyLock<[regex::Regex; 3]> = std::sync::LazyLock::new(|| [r"(?is)<(script|style)\b.*?</(script|style)>", r"(?s)<[^>]*>", r"https?://\S+"].map(|r| regex::Regex::new(r).expect("a good pattern")));
    let mut text = html.replace("</strong>", "").replace("<strong>", "");
    for part in PARTS.iter() {
        text = part.replace_all(&text, " ").into_owned();
    }
    for (code, sign) in [("&nbsp;", " "), ("&quot;", "\""), ("&#39;", "'"), ("&lt;", "<"), ("&gt;", ">"), ("&amp;", "&")] {
        text = text.replace(code, sign);
    }
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    // Many begin with their own name, which stands above already.
    let text = text.strip_prefix(name).unwrap_or(&text).trim_start_matches([' ', ':', '-', '.', '!']);
    text.chars().take(300).collect()
}

fn words_of(version: &Value) -> String {
    version["trainedWords"].as_array().into_iter().flatten().filter_map(Value::as_str).map(|w| w.trim().trim_matches(',')).filter(|w| !w.is_empty()).take(1).collect::<String>().chars().take(300).collect()
}

/// The files of one version that ComfyUI can use. Wan 14B can have two.
fn civitai_files(version: &Value) -> Vec<File> {
    let all: Vec<&Value> = version["files"].as_array().into_iter().flatten()
        .filter(|f| f["type"] == "Model" && f["virusScanResult"] != "Danger" && f["name"].as_str().is_some_and(|n| n.to_lowercase().ends_with(".safetensors"))).collect();
    let half = |f: &&&Value| f["name"].as_str().is_some_and(|n| { let n = n.to_lowercase(); n.contains("high") || n.contains("low") });
    let halves: Vec<&Value> = all.iter().filter(half).copied().collect();
    let chosen = if halves.len() == 2 { halves } else { all.iter().find(|f| f["primary"] == true).or(all.first()).copied().into_iter().collect() };
    chosen.into_iter().filter_map(|f| Some(File {
        folder: "loras".into(), name: safe_name(f["name"].as_str()?), url: f["downloadUrl"].as_str().filter(|u| u.starts_with("https://"))?.into(),
        // Theirs is rounded: the true size comes with the file itself.
        size: (f["sizeKB"].as_f64()? * 1024.0).round() as u64, sha256: f["hashes"]["SHA256"].as_str().filter(|h| h.len() == 64)?.to_lowercase(),
    })).collect()
}

fn civitai(model: &Value, names: &[&str]) -> Option<Found> {
    let name = text(&model["name"]);
    let tags: Vec<&str> = model["tags"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    if model["poi"] == true || model["minor"] == true || is_refused(&name) || tags.iter().any(|t| is_refused(t)) {
        return None;
    }
    let about = plain(model["description"].as_str().unwrap_or_default(), &name);
    if is_refused(&about) {
        return None;
    }
    let versions: Vec<&Value> = model["modelVersions"].as_array()?.iter().filter(|v| names.contains(&v["baseModel"].as_str().unwrap_or_default())).collect();
    let files: Vec<_> = versions.iter().filter_map(|v| {
        let files = civitai_files(v);
        (!files.is_empty()).then(|| (v["id"].to_string(), text(&v["name"]), files.iter().map(|f| f.size).sum(), id_of(&files[0].name)))
    }).take(8).collect();
    let first = versions.first()?;
    let trade = &model["allowCommercialUse"];
    let sells = trade.as_str().is_some_and(|t| t.contains("Image") || t.contains("Sell")) || trade.as_array().is_some_and(|l| l.iter().any(|t| t == "Image" || t == "Sell"));
    // Their own "not for adults" lets such ones through, so the level counts.
    let adult = model["nsfw"] == true || model["nsfwLevel"].as_u64().is_none_or(|l| l == 0 || l > FOR_ALL) || is_adult(&name) || tags.iter().any(|t| is_adult(t));
    let pictures = first["images"].as_array().into_iter().flatten().filter(|i| {
        let level = i["nsfwLevel"].as_u64().unwrap_or(0);
        // One for adults only when Civitai says for sure that nobody young and nobody real is on it.
        i["type"] == "image" && match level {
            1..=FOR_ALL => i["minor"] != true && i["poi"] != true,
            _ => adult && (1..=WORST).contains(&level) && i["minor"] == false && i["poi"] == false,
        }
    }).filter_map(|i| i["url"].as_str()).filter(|u| u.starts_with("https://image.civitai.com/")).map(|u| u.replace("/original=true/", "/width=450/")).take(8).collect();
    let young = is_about_the_young(&name) || tags.iter().any(|t| is_about_the_young(t));
    (!files.is_empty() && !(adult && young)).then(|| Found {
        from: "civitai", by: text(&model["creator"]["username"]), page: format!("https://civitai.com/models/{}", model["id"]), downloads: model["stats"]["downloadCount"].as_u64().unwrap_or(0),
        license: if sells { "Its pictures may be sold" } else { "Not for selling its pictures" }.into(),
        adult, pictures, words: words_of(first), files, name, about, gated: false, terms: terms(model),
        tags: tags.iter().filter(|t| t.len() <= 40).take(10).map(|t| t.to_string()).collect(),
    })
}

/// The five switches a maker has on Civitai, in words.
fn terms(model: &Value) -> Vec<&'static str> {
    let trade = &model["allowCommercialUse"];
    let may = |what: &str| trade.as_str().is_some_and(|t| t.contains(what)) || trade.as_array().is_some_and(|l| l.iter().any(|t| t == what));
    vec![
        if may("Image") || may("Sell") { "You may sell pictures made with it." } else { "You may not sell pictures made with it." },
        if may("Sell") { "You may sell the LoRA itself, or a model it is mixed into." } else { "You may not sell the LoRA itself, or a model it is mixed into." },
        if model["allowNoCredit"] == true { "You need not name its maker." } else { "Name its maker when you share what you made." },
        if model["allowDerivatives"] == true { "You may share mixes made with it." } else { "You may not share mixes made with it." },
        if model["allowDifferentLicense"] == true { "A mix may have other terms." } else { "A mix keeps these terms." },
    ]
}

fn hugging_face(model: &Value) -> Option<Found> {
    let id = text(&model["id"]);
    let tags: Vec<&str> = model["tags"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    if is_refused(&id) || tags.iter().any(|t| is_refused(t)) || !tags.contains(&"lora") {
        return None;
    }
    let files: Vec<_> = model["siblings"].as_array().into_iter().flatten().filter_map(|f| f["rfilename"].as_str()).filter(|f| f.ends_with(".safetensors") && !f.contains('/') && !is_refused(f))
        .map(|f| (format!("{id}/{f}"), f.trim_end_matches(".safetensors").to_string(), 0, id_of(&hugging_name(&id, f)))).take(12).collect();
    let (by, name) = id.split_once('/')?;
    let words: String = text(&model["cardData"]["instance_prompt"]).chars().take(300).collect();
    let adult = tags.contains(&"not-for-all-audiences") || is_adult(&id) || is_adult(&words) || files.iter().any(|f: &(String, String, u64, String)| is_adult(&f.1)) || tags.iter().any(|t| is_adult(t));
    let never = |t: &str| is_about_the_young(t) || is_about_somebody_real(t);
    let bad = adult && (never(&id) || never(&words) || tags.iter().any(|t| never(t)));
    (!files.is_empty() && !bad).then(|| Found {
        from: "huggingface", name: name.replace(['-', '_'], " "), by: by.into(), page: format!("{HUGGING_FACE}/{id}"), downloads: model["downloads"].as_u64().unwrap_or(0),
        license: tags.iter().find_map(|t| t.strip_prefix("license:")).unwrap_or("licence not said").into(),
        adult, gated: model["gated"] == true || model["gated"].is_string(), about: String::new(), tags: vec![], terms: vec![], pictures: vec![], words, files,
    })
}

/// What the user looks for. `safe` and `adult`: which of the two are shown.
#[derive(Debug, Clone, Default, serde::Deserialize)]
#[serde(default)]
pub struct Wanted {
    pub from: String,
    pub base: String,
    pub words: String,
    /// Only Civitai files them under something.
    pub tag: String,
    pub newest: bool,
    pub next: String,
    pub safe: bool,
    pub adult: bool,
}

/// What there is for one family of models.
pub async fn search(client: &Client, site: &Site, wanted: &Wanted) -> Result<Page, String> {
    let (_, civitai_names, repos) = shelf(&wanted.base)?;
    let (from, words, tag, newest) = (wanted.from.as_str(), wanted.words.trim(), wanted.tag.trim(), wanted.newest);
    let shown = |f: &Found| if f.adult { wanted.adult } else { wanted.safe };
    if is_refused(words) || is_refused(tag) || !(wanted.safe || wanted.adult) {
        return Ok(Page::default());
    }
    let mut page = Page::default();
    if from == "huggingface" {
        // One family can be of several repositories, and each goes on from its own place; None: that one has ended.
        // Those for adults are few among thousands: they are asked for by their mark, and by the word in their name.
        let mut asks: Vec<(&str, bool, &str)> = vec![];
        for repo in repos.iter() {
            if wanted.safe {
                asks.push((repo, false, words));
            }
            if wanted.adult {
                asks.push((repo, true, words));
                if words.is_empty() {
                    asks.push((repo, false, "nsfw"));
                }
            }
        }
        let from_here: Vec<Option<String>> = serde_json::from_str(&wanted.next).ok().filter(|l: &Vec<_>| l.len() == asks.len()).unwrap_or_else(|| vec![Some(String::new()); asks.len()]);
        let looks = asks.into_iter().zip(from_here).map(|((repo, marked, words), cursor)| {
            let mut query = vec![("filter", format!("base_model:adapter:{repo}")), ("sort", if newest { "createdAt" } else { "downloads" }.to_string()), ("limit", "60".into()), ("full", "true".into()), ("cardData", "true".into())];
            if marked {
                query.push(("filter", "not-for-all-audiences".into()));
            }
            if !words.is_empty() {
                query.push(("search", words.into()));
            }
            async move {
                let Some(cursor) = cursor else { return Ok((Value::Null, None)) };
                if !cursor.is_empty() {
                    query.push(("cursor", cursor));
                }
                ask_page(client, &format!("{HUGGING_FACE}/api/models"), &query, None).await
            }
        });
        let mut goes_on = Vec::new();
        for answer in futures_util::future::join_all(looks).await {
            let (answer, next) = answer?;
            goes_on.push(next);
            for found in answer.as_array().into_iter().flatten().filter_map(hugging_face).filter(shown) {
                if !page.found.iter().any(|f| f.page == found.page) {
                    page.found.push(found);
                }
            }
        }
        if !newest {
            page.found.sort_by_key(|f| std::cmp::Reverse(f.downloads));
        }
        if goes_on.iter().any(Option::is_some) {
            page.next = json!(goes_on).to_string();
        }
        return Ok(page);
    }
    page.next = wanted.next.clone();
    for _ in 0..LOOKS {
        let mut query = vec![("types", "LORA".to_string()), ("limit", "60".into()), ("nsfw", wanted.adult.to_string()), ("sort", if newest { "Newest" } else { "Most Downloaded" }.into())];
        query.extend(civitai_names.iter().map(|n| ("baseModels", n.to_string())));
        if !words.is_empty() {
            query.push(("query", words.into()));
        }
        if !tag.is_empty() {
            query.push(("tag", tag.to_lowercase()));
        }
        if !page.next.is_empty() {
            query.push(("cursor", page.next.clone()));
        }
        let answer = ask(client, &format!("{}/models", site.address), &query, None).await?;
        page.found.extend(answer["items"].as_array().into_iter().flatten().filter_map(|m| civitai(m, civitai_names)).filter(shown));
        page.next = answer["metadata"]["nextCursor"].as_str().map(String::from).or_else(|| answer["metadata"]["nextCursor"].as_u64().map(|n| n.to_string())).unwrap_or_default();
        if page.next.is_empty() || page.found.len() >= PAGE {
            break;
        }
    }
    Ok(page)
}

/// A name for a file on this disk, whatever the site says.
fn safe_name(name: &str) -> String {
    let name = name.rsplit(['/', '\\']).next().unwrap_or_default();
    let stem = name.get(..name.len().saturating_sub(".safetensors".len())).unwrap_or("lora");
    let stem: String = stem.chars().map(|c| if c.is_alphanumeric() || "-_.".contains(c) { c } else { '_' }).take(120).collect();
    format!("{}.safetensors", stem.trim_matches(['.', '_']).trim_start_matches('-'))
}

/// "pytorch_lora_weights" says nothing: such a file is called as its page.
fn hugging_name(repo: &str, file: &str) -> String {
    let own = repo.rsplit('/').next().unwrap_or(repo);
    match file {
        _ if file.starts_with("pytorch_lora_weights.") => safe_name(&file.replacen("pytorch_lora_weights", own, 1)),
        "lora.safetensors" | "adapter_model.safetensors" | "model.safetensors" => safe_name(&format!("{own}.safetensors")),
        _ => safe_name(file),
    }
}

pub struct Chosen {
    pub pack: Pack,
    /// Where Civitai has a picture of what it does.
    pub picture: Option<String>,
    pub words: String,
    pub about: String,
    pub adult: bool,
}

/// One that was chosen, asked for again: the page is not believed.
pub async fn choose(client: &Client, site: &Site, from: &str, base: &str, id: &str, adults: bool) -> Result<Chosen, String> {
    let (_, civitai_names, _) = shelf(base)?;
    let (found, mut files) = if from == "huggingface" {
        let (repo, file) = id.rsplit_once('/').filter(|(repo, _)| repo.split('/').count() == 2 && repo.chars().all(|c| c.is_ascii_alphanumeric() || "-_./".contains(c)) && !repo.contains("..")).ok_or("Unknown LoRA")?;
        let model = ask(client, &format!("{HUGGING_FACE}/api/models/{repo}"), &[("blobs", "true".into())], site.key.as_deref()).await?;
        let found = hugging_face(&model).ok_or("This one cannot be downloaded here.")?;
        let one = model["siblings"].as_array().into_iter().flatten().find(|f| f["rfilename"] == file).ok_or("This file is not there any more.")?;
        let whole = File {
            folder: "loras".into(), name: hugging_name(repo, file), url: format!("{HUGGING_FACE}/{repo}/resolve/{}/{}", text(&model["sha"]), file.replace(' ', "%20").replace('#', "%23")),
            size: one["lfs"]["size"].as_u64().ok_or("This file cannot be checked, so it is not downloaded.")?, sha256: text(&one["lfs"]["sha256"]),
        };
        (found, vec![whole])
    } else {
        if id.is_empty() || !id.chars().all(|c| c.is_ascii_digit()) {
            return Err("Unknown LoRA".into());
        }
        let version = ask(client, &format!("{}/model-versions/{id}", site.address), &[], None).await?;
        let model = ask(client, &format!("{}/models/{}", site.address, version["modelId"]), &[], None).await?;
        let found = civitai(&model, civitai_names).ok_or("This one cannot be downloaded here.")?;
        (found, civitai_files(&version))
    };
    if found.adult && !adults {
        return Err("This LoRA is for adults. Turn them on under LoRAs first.".into());
    }
    if files.is_empty() || files.iter().any(|f| f.sha256.len() != 64 || f.size > BIGGEST) {
        return Err("This file cannot be checked, so it is not downloaded.".into());
    }
    if from == "huggingface" && found.gated {
        for file in &mut files {
            file.url = open_place(&file.url, site.key.as_deref()).await?;
        }
    }
    if from != "huggingface" {
        for file in &mut files {
            (file.url, file.size) = place_of(client, site, &file.url).await?;
        }
    }
    let about = crate::comfy_loras::in_short(&format!("{}. {}", found.name, found.about));
    let key = format!("lora-{}", files[0].name.trim_end_matches(".safetensors"));
    let pack = Pack { id: key, name: found.name, good_for: String::new(), changes: false, video: false, license: found.license, page: found.page, files };
    Ok(Chosen { pack, picture: found.pictures.into_iter().next(), words: found.words, about, adult: found.adult })
}

/// Only from where Civitai keeps them. Without one the LoRA is as good.
pub async fn picture(client: &Client, address: &str) -> Option<Vec<u8>> {
    let ours = address.starts_with("https://image.civitai.com/");
    let answer = client.get(address).timeout(std::time::Duration::from_secs(15)).send().await.ok().filter(|a| ours && a.status().is_success())?;
    crate::upstream::read_limited(answer, 4 * 1024 * 1024).await.ok().map(|raw| raw.to_vec())
}

/// Where Civitai keeps the file, and its true size. The key goes only to Civitai itself, not to that place.
async fn place_of(client: &Client, site: &Site, address: &str) -> Result<(String, u64), String> {
    let still = Client::builder().redirect(reqwest::redirect::Policy::none()).user_agent("OmniAiHub").timeout(std::time::Duration::from_secs(30)).build().map_err(|e| e.to_string())?;
    let mut request = still.get(address);
    let key = site.key.as_deref().filter(|_| site.takes_key(address));
    if let Some(key) = key {
        request = request.bearer_auth(key);
    }
    let answer = request.send().await.map_err(|_| "Civitai does not answer. Look at your internet connection.")?;
    let place = answer.headers().get("location").and_then(|l| l.to_str().ok()).filter(|l| l.starts_with("https://")).map(String::from);
    let place = match (answer.status().as_u16(), place) {
        (300..=399, Some(place)) if !place.contains("/login") => place,
        (401, _) | (300..=399, _) if key.is_none() => return Err(NEEDS_KEY.into()),
        (401, _) => return Err(NOT_ACCEPTED.into()),
        (403, _) => return Err("Its maker does not let everybody download it, or wants to be paid for it. See its page.".into()),
        (other, _) => return Err(format!("Civitai did not give the file ({other}).")),
    };
    // One byte is asked for, to hear how many there are.
    let whole = client.get(&place).header("range", "bytes=0-0").send().await.ok()
        .and_then(|a| a.headers().get("content-range")?.to_str().ok()?.rsplit('/').next()?.parse().ok()).ok_or("Civitai did not say how big the file is.")?;
    if whole > BIGGEST {
        return Err("This file is too big for a LoRA.".into());
    }
    Ok((place, whole))
}

/// Where Hugging Face keeps a file whose maker asks for something first. That address needs no token.
pub async fn open_place(address: &str, key: Option<&str>) -> Result<String, String> {
    let Some(key) = key else { return Err(HF_NEEDS_YOU.into()) };
    let still = Client::builder().redirect(reqwest::redirect::Policy::none()).user_agent("OmniAiHub").timeout(std::time::Duration::from_secs(30)).build().map_err(|e| e.to_string())?;
    let answer = still.head(address).bearer_auth(key).send().await.map_err(|_| "Hugging Face does not answer. Look at your internet connection.")?;
    let place = answer.headers().get("location").and_then(|l| l.to_str().ok()).filter(|l| l.starts_with("https://"));
    match (answer.status().as_u16(), place) {
        (300..=399, Some(place)) => Ok(place.into()),
        (401, _) => Err(HF_NOT_ACCEPTED.into()),
        (403, _) => Err(HF_AGREE.into()),
        (other, _) => Err(format!("Hugging Face did not give the file ({other}).")),
    }
}

/// The place of its key in the store for keys.
pub const HF_KEY: &str = "site/huggingface";
/// The window knows what to open by these three.
pub const HF_NEEDS_YOU: &str = "Its maker wants you to be signed in on Hugging Face.";
pub const HF_NOT_ACCEPTED: &str = "Hugging Face does not accept your key any more. Sign in again, or paste a new key.";
pub const HF_AGREE: &str = "Its maker wants you to agree to something first. Open its page on Hugging Face, agree there, then press Download again.";

/// Whose key it is.
pub async fn hugging_face_check(client: &Client, key: &str) -> Result<String, String> {
    let me = ask(client, &format!("{HUGGING_FACE}/api/whoami-v2"), &[], Some(key)).await.map_err(|_| "Hugging Face does not accept this key.")?;
    Ok(format!("It works. The key is of {}.", me["name"].as_str().unwrap_or("your account")))
}

pub const NOT_ACCEPTED: &str = "Civitai does not accept your key any more. Sign in again, or paste a new key.";
/// The window asks for the key when it hears this.
pub const NEEDS_KEY: &str = "Its maker wants you to be signed in on Civitai: sign in, or use your free Civitai key.";

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn pictures_for_adults_come_only_with_a_lora_for_adults_and_never_of_the_young_or_real_people() {
        let mut one = model("Ink", 1);
        let picture = |n: u8, level: u64, minor: Value, poi: bool| json!({"type": "image", "nsfwLevel": level, "minor": minor, "poi": poi, "url": format!("https://image.civitai.com/x/original=true/{n}.jpeg")});
        one["modelVersions"][1]["images"] = json!([picture(1, 16, json!(false), false), picture(2, 1, json!(false), false), picture(3, 16, json!(true), false), picture(4, 16, json!(false), true), picture(5, 16, Value::Null, false), picture(6, 32, json!(false), false)]);
        let shown = |m: &Value| civitai(m, &["SDXL 1.0"]).unwrap().pictures.iter().map(|u| u.rsplit('/').next().unwrap().to_string()).collect::<Vec<_>>();
        assert_eq!(shown(&one), ["2.jpeg"]);
        one["nsfwLevel"] = json!(16);
        assert_eq!(shown(&one), ["1.jpeg", "2.jpeg"]);
    }

    fn model(name: &str, level: u64) -> Value {
        json!({"id": 7, "name": name, "nsfw": false, "nsfwLevel": level, "poi": false, "minor": false, "tags": ["style"], "creator": {"username": "ann"}, "stats": {"downloadCount": 5}, "allowCommercialUse": "{Image,RentCivit}",
            "modelVersions": [{"id": 1, "name": "v2", "baseModel": "Other"}, {"id": 2, "name": "v1", "baseModel": "SDXL 1.0", "trainedWords": ["ink style,"],
                "images": [{"type": "image", "nsfwLevel": 8, "url": "https://image.civitai.com/a/original=true/1.jpeg"}, {"type": "image", "nsfwLevel": 1, "url": "https://image.civitai.com/b/original=true/2.jpeg"}],
                "files": [{"type": "Model", "primary": true, "name": "My ink (v1).safetensors", "sizeKB": 2.0, "hashes": {"SHA256": "A".repeat(64)}, "downloadUrl": "https://civitai.com/api/download/models/2"}, {"type": "Training Data", "name": "x.zip"}]}]})
    }

    #[test]
    fn what_civitai_calls_safe_is_looked_at_again() {
        let of = |m: &Value| civitai(m, &["SDXL 1.0"]);
        let good = of(&model("Ink", 1)).unwrap();
        assert_eq!((good.adult, good.pictures.join(" ").as_str(), good.words.as_str(), good.files.clone()), (false, "https://image.civitai.com/b/width=450/2.jpeg", "ink style", vec![("2".to_string(), "v1".to_string(), 2048, "My_ink__v1".to_string())]));
        assert!(of(&model("Ink", 29)).unwrap().adult && of(&model("NSFW MASTER", 1)).unwrap().adult && of(&model("Ink", 0)).unwrap().adult);
        assert!(of(&model("Undress Helper", 29)).is_none() && of(&model("Age Slider", 29)).is_none(), "not even for adults");
        assert!(of(&model("Age Slider", 1)).is_some());
        for bad in ["poi", "minor"] {
            let mut m = model("Somebody", 1);
            m[bad] = true.into();
            assert!(of(&m).is_none(), "{bad}");
        }
        assert!(civitai(&model("Ink", 1), &["Anima"]).is_none(), "for another model");
        assert_eq!(civitai_files(&model("Ink", 1)["modelVersions"][1])[0].name, "My_ink__v1.safetensors");
        assert_eq!([safe_name("../../x.safetensors"), safe_name("a b.safetensors")], ["x.safetensors", "a_b.safetensors"]);
    }

    #[test]
    fn hugging_face_marks_those_for_adults() {
        let repo = |id: &str, tag: &str| json!({"id": id, "downloads": 3, "tags": ["lora", "license:mit", tag], "siblings": [{"rfilename": "a.safetensors"}, {"rfilename": "old/b.safetensors"}, {"rfilename": "README.md"}]});
        let good = hugging_face(&repo("ann/pixel-art", "x")).unwrap();
        assert_eq!((good.name.as_str(), good.license.as_str(), good.adult, good.files.len()), ("pixel art", "mit", false, 1));
        assert!(hugging_face(&repo("ann/pixel-art", "not-for-all-audiences")).unwrap().adult && hugging_face(&repo("ann/a-nsfw-lora", "x")).unwrap().adult);
        assert!(hugging_face(&repo("ann/nudify", "x")).is_none());
        assert_eq!([hugging_name("a/pixel", "pytorch_lora_weights.comfyui.safetensors"), hugging_name("a/pixel", "lora.safetensors"), hugging_name("a/pixel", "v1.safetensors")], ["pixel.comfyui.safetensors", "pixel.safetensors", "v1.safetensors"]);
    }

    #[test]
    fn the_key_goes_only_where_the_user_said() {
        assert_eq!([address_of("").unwrap(), address_of("https://civitai.red/").unwrap(), address_of(" https://a.example/api/v1/ ").unwrap()], [CIVITAI, "https://civitai.red/api/v1", "https://a.example/api/v1"]);
        assert!(address_of("http://civitai.com").is_err() && address_of("civitai").is_err());
        let site = Site { address: "https://a.example/api/v1".into(), key: Some("k".into()), signed_in: false };
        assert!(site.takes_key("https://civitai.com/api/download/models/1") && site.takes_key("https://a.example/x"));
        assert!(!Site { signed_in: true, ..site.clone() }.takes_key("https://a.example/x"));
        assert!(!site.takes_key("https://civitai.com.evil.example/x") && !site.takes_key("http://civitai.com/x"));
    }

    #[test]
    fn one_that_asks_for_something_is_shown_and_told() {
        let one = |gated: Value| hugging_face(&json!({"id": "a/b", "gated": gated, "tags": ["lora"], "siblings": [{"rfilename": "b.safetensors"}]})).unwrap().gated;
        assert_eq!((one(json!("auto")), one(json!(false)), one(Value::Null)), (true, false, false));
    }

    #[test]
    fn words_for_adults_make_one_for_adults() {
        let one = |words: &str| hugging_face(&json!({"id": "a/b", "tags": ["lora"], "siblings": [{"rfilename": "b.safetensors"}], "cardData": {"instance_prompt": words}})).unwrap().adult;
        assert_eq!((one("photo, nsfw, art"), one("pixel art")), (true, false));
    }

    #[test]
    fn the_terms_of_its_maker_are_told_in_words() {
        let strict = terms(&json!({"allowCommercialUse": ["RentCivit"], "allowNoCredit": false, "allowDerivatives": false}));
        assert_eq!((strict[0], strict[2]), ("You may not sell pictures made with it.", "Name its maker when you share what you made."));
        assert_eq!(terms(&json!({"allowCommercialUse": "{Image,Rent}"}))[..2], ["You may sell pictures made with it.", "You may not sell the LoRA itself, or a model it is mixed into."]);
    }

    #[test]
    fn a_description_is_plain_text() {
        let html = "<h1><strong>My ink</strong></h1><p>For <b>ink</b> &amp; paper.<br />See https://x.y/z</p><script>bad()</script><p>Strength&nbsp;1 &lt; 2</p>";
        assert_eq!(plain(html, "My ink"), "For ink & paper. See Strength 1 < 2");
        assert_eq!(plain("", "x"), "");
    }

    #[test]
    fn the_next_page_is_read_from_the_header() {
        assert_eq!(next_cursor(r#"<https://huggingface.co/api/models?limit=60&cursor=ab%3D%3D>; rel="next""#).as_deref(), Some("ab=="));
        assert_eq!(next_cursor(r#"<https://huggingface.co/api/models?cursor=x>; rel="prev""#), None);
        assert_eq!(next_cursor("nonsense"), None);
    }

    #[test]
    fn those_for_adults_are_never_of_somebody_real_or_young() {
        let made = |id: &str, tag: &str| hugging_face(&json!({"id": format!("x/{id}"), "tags": ["lora", tag], "siblings": [{"rfilename": "a.safetensors"}]})).map(|f| f.adult);
        assert_eq!(made("ink-style", "not-for-all-audiences"), Some(true));
        assert_eq!(made("ink-celebrity", "art"), Some(false));
        for (id, tag) in [("celebrity-pack", "not-for-all-audiences"), ("pack-nsfw", "real-person"), ("teen-nsfw", "art")] {
            assert_eq!(made(id, tag), None, "{id}");
        }
    }

    #[tokio::test]
    #[ignore = "asks the real site"]
    async fn those_for_adults_are_found_next_page() {
        let client = crate::engine::client();
        let site = Site { address: CIVITAI.into(), key: None, signed_in: false };
        for (base, ..) in SHELVES {
            let page = search(&client, &site, &Wanted { from: "huggingface".into(), base: base.into(), adult: true, ..Default::default() }).await.unwrap();
            println!("{base} {}", page.found.len());
            assert!(page.found.iter().all(|f| f.adult) && (base != "sdxl" || page.found.len() > 10));
        }
    }

    #[tokio::test]
    #[ignore = "asks the real site"]
    async fn hugging_face_goes_on_to_the_next_page() {
        let client = crate::engine::client();
        let site = Site { address: CIVITAI.into(), key: None, signed_in: false };
        let mut wanted = Wanted { from: "huggingface".into(), base: "sdxl".into(), safe: true, ..Default::default() };
        let first = search(&client, &site, &wanted).await.unwrap();
        wanted.next = first.next.clone();
        let second = search(&client, &site, &wanted).await.unwrap();
        assert!(!second.found.is_empty() && second.found.iter().all(|f| first.found.iter().all(|g| g.page != f.page)));
    }

    #[tokio::test]
    #[ignore = "asks the real sites"]
    async fn the_real_sites_answer() {
        let client = crate::engine::client();
        let site = Site { address: CIVITAI.into(), key: None, signed_in: false };
        println!("{:?}", site.check(&client).await);
        println!("{:?}", Site { key: Some("wrong".into()), ..site.clone() }.check(&client).await);
        for (base, ..) in SHELVES {
            for from in ["civitai", "huggingface"] {
                let page = search(&client, &site, &Wanted { from: from.into(), base: base.into(), safe: true, ..Default::default() }).await.unwrap();
                println!("{base} {from} {} {:?}", page.found.len(), page.found.iter().take(4).map(|f| &f.name).collect::<Vec<_>>());
            }
        }
        let page = search(&client, &site, &Wanted { from: "civitai".into(), base: "sdxl".into(), words: "watercolor".into(), tag: "style".into(), safe: true, ..Default::default() }).await.unwrap();
        println!("watercolor {:?}", page.found.iter().take(4).map(|f| &f.name).collect::<Vec<_>>());
        for f in page.found.iter().take(3) {
            println!("{:?}", choose(&client, &site, "civitai", "sdxl", &f.files[0].0, false).await.map(|c| (c.pack.files[0].name.clone(), c.pack.files[0].size)));
        }
        let one = choose(&client, &site, "huggingface", "sdxl", "nerijs/pixel-art-xl/pixel-art-xl.safetensors", false).await.unwrap();
        println!("{:?}", one.pack.files);
        let small = choose(&client, &site, "civitai", "sdxl", &page.found.iter().find(|f| f.files[0].2 < 20_000_000).unwrap().files[0].0, false).await.unwrap();
        let dir = std::env::temp_dir().join(format!("hub-lora-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let got = crate::comfy_get::Downloads::default().get(&small.pack, None, &dir).await;
        let there = std::fs::metadata(dir.join("loras").join(&small.pack.files[0].name)).map(|m| m.len());
        let _ = std::fs::remove_dir_all(&dir);
        println!("downloaded {got:?} {there:?}");
        assert_eq!((got, there.ok()), (Ok(()), Some(small.pack.files[0].size)));
    }
}
