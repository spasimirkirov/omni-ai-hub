//! A model for pictures by its address on Hugging Face, for what is not in our own lists.
//! Nobody checked it, so the user is always asked, and only .safetensors are taken: other kinds
//! of files can hold programs. https://huggingface.co/docs/safetensors

use std::time::Duration;

use serde::Serialize;
use serde_json::{json, Value};

use crate::comfy_get::{fit, File, Pack};
use crate::machine::Machine;

const HOST: &str = "https://huggingface.co";
const SOON: Duration = Duration::from_secs(20);
/// The description of a Stable Diffusion file is well under this.
const LONGEST_HEAD: u64 = 16 * 1024 * 1024;

/// A file on Hugging Face: `repo` is "owner/name".
#[derive(Debug, Clone, PartialEq)]
struct Place {
    repo: String,
    revision: String,
    path: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Found {
    pub name: String,
    pub repo: String,
    pub page: String,
    /// "Stable Diffusion XL" or "Stable Diffusion 1.5".
    pub kind: &'static str,
    pub license: String,
    pub size: u64,
    pub fit: &'static str,
    #[serde(skip)]
    pub pack: Pack,
}

fn read(address: &str) -> Result<Place, String> {
    let wrong = "Give the address of one .safetensors file on huggingface.co, such as https://huggingface.co/owner/model/blob/main/file.safetensors";
    let url = url::Url::parse(address.trim()).map_err(|_| wrong)?;
    if url.scheme() != "https" || url.host_str() != Some("huggingface.co") || url.port().is_some() || !url.username().is_empty() {
        return Err(wrong.into());
    }
    let parts: Vec<&str> = url.path_segments().map(|p| p.collect()).unwrap_or_default();
    let [owner, name, "blob" | "resolve", revision, path @ ..] = parts.as_slice() else { return Err(wrong.into()) };
    // It becomes the name of a file here, so only plain letters; "%" is not one of them.
    let plain = |s: &&str| !s.is_empty() && !s.starts_with('.') && s.chars().all(|c| c.is_ascii_alphanumeric() || "-_.()+".contains(c));
    if path.is_empty() || ![owner, name, revision].into_iter().chain(path).all(plain) || ![".safetensors", ".gguf"].iter().any(|e| path[path.len() - 1].ends_with(e)) {
        return Err(wrong.into());
    }
    Ok(Place { repo: format!("{owner}/{name}"), revision: revision.to_string(), path: path.join("/") })
}

/// Is this the address of one plain .safetensors file on Hugging Face?
pub fn is_file(address: &str) -> bool {
    read(address).is_ok()
}

/// Its address at this very version, its size and its sum. One whose maker asks for something first needs `key`.
pub async fn file(client: &reqwest::Client, address: &str, key: Option<&str>) -> Result<(String, u64, String), String> {
    file_at(client, HOST, address, key).await
}

async fn file_at(client: &reqwest::Client, host: &str, address: &str, key: Option<&str>) -> Result<(String, u64, String), String> {
    let place = read(address)?;
    let api = format!("{host}/api/models/{}", place.repo);
    let ask = async |url: String| -> Result<Value, String> {
        let answer = with(client.get(url), key).timeout(SOON).send().await.map_err(|_| "Hugging Face does not answer.")?;
        match answer.status().as_u16() {
            200 => {}
            401 if key.is_none() => return Err(crate::comfy_lora_shop::HF_NEEDS_YOU.into()),
            401 | 403 => return Err(crate::comfy_lora_shop::HF_AGREE.into()),
            code => return Err(format!("Hugging Face does not have {} any more ({code}).", place.path)),
        }
        let raw = crate::upstream::read_limited(answer, LONGEST_HEAD as usize).await.map_err(|_| "Hugging Face gave a strange answer.")?;
        Ok(serde_json::from_slice(&raw).unwrap_or_default())
    };
    let about = ask(format!("{api}/revision/{}", place.revision)).await?;
    let sha = about["sha"].as_str().filter(|s| s.len() == 40 && s.bytes().all(|b| b.is_ascii_hexdigit())).ok_or("Hugging Face gave a strange answer.")?;
    let folder = place.path.rsplit_once('/').map_or(String::new(), |(dir, _)| format!("/{dir}"));
    let list = ask(format!("{api}/tree/{sha}{folder}?limit=1000")).await?;
    let one = list.as_array().into_iter().flatten().find(|f| f["path"] == place.path.as_str());
    let (size, sum) = one.and_then(|f| f["lfs"]["size"].as_u64().zip(f["lfs"]["oid"].as_str())).filter(|(_, sum)| sum.len() == 64).ok_or_else(|| format!("Hugging Face does not have {} any more.", place.path))?;
    let url = format!("{host}/{}/resolve/{sha}/{}", place.repo, place.path);
    let gated = about["gated"].as_bool() != Some(false);
    Ok((if gated { crate::comfy_lora_shop::open_place(&url, key).await? } else { url }, size, sum.into()))
}

/// Which Stable Diffusion the description at the start of a file tells of; other kinds are not guessed.
fn kind_of(head: &[u8]) -> Option<&'static str> {
    let head = String::from_utf8_lossy(head);
    match () {
        _ if head.contains("\"conditioner.embedders.1.") => Some("Stable Diffusion XL"),
        _ if head.contains("\"cond_stage_model.transformer.") => Some("Stable Diffusion 1.5"),
        _ => None,
    }
}

async fn part(client: &reqwest::Client, url: &str, key: Option<&str>, from: u64, to: u64) -> Option<Vec<u8>> {
    // Sent on to another host, the key stays behind.
    let answer = with(client.get(url), key).header("range", format!("bytes={from}-{to}")).timeout(SOON).send().await.ok()?;
    // A server that sends everything instead would send gigabytes.
    if answer.status() != 206 {
        return None;
    }
    crate::upstream::read_limited(answer, LONGEST_HEAD as usize + 1).await.ok().map(|b| b.to_vec())
}

fn with(request: reqwest::RequestBuilder, key: Option<&str>) -> reqwest::RequestBuilder {
    if let Some(key) = key { request.bearer_auth(key) } else { request }
}

/// Asks Hugging Face about the file, without downloading it. `key`: of the user, for models whose makers ask for something first.
pub async fn look(client: &reqwest::Client, address: &str, machine: &Machine, key: Option<&str>) -> Result<Found, String> {
    look_at(client, HOST, address, machine, key).await
}

async fn look_at(client: &reqwest::Client, host: &str, address: &str, machine: &Machine, key: Option<&str>) -> Result<Found, String> {
    let place = read(address)?;
    if !place.path.ends_with(".safetensors") {
        return Err("Only a .safetensors file can be used here. A .gguf one works in a workflow.".into());
    }
    let silent = |_| "Hugging Face does not answer.".to_string();
    let about = with(client.get(format!("{host}/api/models/{}/revision/{}", place.repo, place.revision)), key).timeout(SOON).send().await.map_err(silent)?;
    match about.status().as_u16() {
        200 => {}
        401 | 403 | 404 => return Err("This model is not there, or its owner gives it only to people who signed in.".into()),
        code => return Err(format!("Hugging Face answered {code}.")),
    }
    let raw = crate::upstream::read_limited(about, LONGEST_HEAD as usize).await.map_err(|_| "Hugging Face gave a strange answer.")?;
    let about: Value = serde_json::from_slice(&raw).unwrap_or_default();
    let gated = about["gated"].as_bool() != Some(false);
    if gated && key.is_none() {
        return Err("The owner of this model gives it only to people who signed in and agreed to something. Sign in to Hugging Face under Providers › LoRAs.".into());
    }
    // From now on this very version, whatever happens there.
    let sha = about["sha"].as_str().filter(|s| s.len() == 40 && s.bytes().all(|b| b.is_ascii_hexdigit())).ok_or("Hugging Face gave a strange answer.")?;
    let license = about["cardData"]["license_name"].as_str().or(about["cardData"]["license"].as_str()).unwrap_or("not told").chars().take(60).collect();
    let info = with(client.post(format!("{host}/api/models/{}/paths-info/{sha}", place.repo)), key).json(&json!({"paths": [place.path]})).timeout(SOON).send().await.map_err(silent)?;
    if gated && matches!(info.status().as_u16(), 401 | 403) {
        return Err(crate::comfy_lora_shop::HF_AGREE.into());
    }
    let info: Value = info.json().await.unwrap_or_default();
    let (size, sha256) = info[0]["lfs"]["size"].as_u64().zip(info[0]["lfs"]["oid"].as_str()).ok_or("There is no such file in this model.")?;
    let url = format!("{host}/{}/resolve/{sha}/{}", place.repo, place.path);
    let strange = "The file could not be looked into.";
    let start = part(client, &url, key, 0, 7).await.ok_or(strange)?;
    let long = u64::from_le_bytes(start.try_into().map_err(|_| strange)?);
    if !(2..LONGEST_HEAD).contains(&long) {
        return Err("This is not a .safetensors file.".into());
    }
    let kind = kind_of(&part(client, &url, key, 8, 7 + long).await.ok_or(strange)?)
        .ok_or("Only whole Stable Diffusion 1.5 and XL models (checkpoints) can be used by address. This file is something else, or only a part of a model.")?;
    let name = place.path.rsplit('/').next().unwrap_or_default().to_string();
    if !crate::comfy_recipes::makes_pictures(&name) {
        return Err("The name of this file says it is for something else than making pictures.".into());
    }
    let url = if gated { crate::comfy_lora_shop::open_place(&url, key).await? } else { url };
    let pack = Pack {
        id: ADDRESS.into(), name: name.clone(), good_for: String::new(), changes: false, video: false, license, page: format!("{HOST}/{}", place.repo),
        files: vec![File { folder: "checkpoints".into(), name: name.clone(), url, size, sha256: sha256.into() }],
    };
    Ok(Found {
        kind, fit: fit(&pack, machine),
        name, repo: place.repo, page: pack.page.clone(), license: pack.license.clone(), size, pack,
    })
}

/// The name of the download, among those of the sets.
pub const ADDRESS: &str = "address";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_plain_safetensors_file_on_hugging_face_is_taken() {
        let good = read("https://huggingface.co/a/b/blob/main/sub/x-1.0.safetensors?download=true").unwrap();
        assert_eq!(good, Place { repo: "a/b".into(), revision: "main".into(), path: "sub/x-1.0.safetensors".into() });
        for bad in ["http://huggingface.co/a/b/blob/main/x.safetensors", "https://huggingface.co.evil.com/a/b/blob/main/x.safetensors", "https://me@huggingface.co/a/b/blob/main/x.safetensors",
            "https://huggingface.co/a/b/blob/main/x.ckpt", "https://huggingface.co/a/b", "https://huggingface.co/a/b/blob/main/..%5Cx.safetensors", "https://huggingface.co/a/b/blob/main/.safetensors",
            "https://civitai.com/a/b/blob/main/x.safetensors", "x.safetensors"] {
            assert!(read(bad).is_err(), "{bad}");
        }
    }

    #[tokio::test]
    #[ignore = "asks the real Hugging Face, and reads the start of one file"]
    async fn a_real_model_is_recognised() {
        let found = look(&crate::engine::client(), "https://huggingface.co/stabilityai/sdxl-turbo/blob/main/sd_xl_turbo_1.0_fp16.safetensors", &Machine::default(), None).await.unwrap();
        assert_eq!((found.kind, found.size), ("Stable Diffusion XL", 6_938_081_905));
    }

    #[tokio::test]
    async fn a_file_is_looked_into_before_anything_is_downloaded() {
        use axum::{extract::Path, http::{HeaderMap, StatusCode}, routing::{get, post}, Json, Router};
        let sha = "a".repeat(40);
        let app = Router::new()
            .route("/api/models/{owner}/{name}/revision/main", get(move |Path((_, name)): Path<(String, String)>| async move { Json(json!({"sha": sha, "gated": if name == "closed" { json!("auto") } else { json!(false) }, "cardData": {"license": "mit"}})) }))
            .route("/api/models/{owner}/{name}/paths-info/{sha}", post(|| async { Json(json!([{"lfs": {"size": 7_000_000_000_u64, "oid": "b".repeat(64)}}])) }))
            .route("/{owner}/{name}/resolve/{sha}/{file}", get(|Path((_, name, _, _)): Path<(String, String, String, String)>, headers: HeaderMap| async move {
                let head = if name == "lora" { "{\"lora_unet.x\":{}}" } else { "{\"conditioner.embedders.1.model\":{}}" };
                let whole = [&(head.len() as u64).to_le_bytes()[..], head.as_bytes()].concat();
                let range = headers["range"].to_str().unwrap().trim_start_matches("bytes=").split_once('-').map(|(a, b)| (a.parse::<usize>().unwrap(), b.parse::<usize>().unwrap())).unwrap();
                (StatusCode::PARTIAL_CONTENT, whole[range.0..=range.1].to_vec())
            }));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let host = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, app).await });
        let (client, machine) = (reqwest::Client::new(), Machine::default());
        let ask = |name: &str| { let address = format!("https://huggingface.co/me/{name}/blob/main/x.safetensors"); let (client, host, machine) = (&client, &host, &machine); async move { look_at(client, host, &address, machine, None).await } };
        let good = ask("good").await.unwrap();
        assert_eq!((good.kind, good.size, good.license.as_str(), good.pack.files[0].sha256.len()), ("Stable Diffusion XL", 7_000_000_000, "mit", 64));
        assert!(good.pack.files[0].url.contains(&"a".repeat(40)), "the version is fixed");
        assert!(ask("lora").await.unwrap_err().contains("something else"));
        assert!(ask("closed").await.unwrap_err().contains("signed in"));
    }
}
