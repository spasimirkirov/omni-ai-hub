//! A file of a workflow by its address on Hugging Face. Only .safetensors and .gguf are taken: other kinds
//! of files can hold programs. https://huggingface.co/docs/safetensors

use std::time::Duration;

use serde_json::Value;

const HOST: &str = "https://huggingface.co";
const SOON: Duration = Duration::from_secs(20);
/// What it says about a model is well under this.
const LONGEST_HEAD: u64 = 16 * 1024 * 1024;

/// A file on Hugging Face: `repo` is "owner/name".
#[derive(Debug, Clone, PartialEq)]
struct Place {
    repo: String,
    revision: String,
    path: String,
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

fn with(request: reqwest::RequestBuilder, key: Option<&str>) -> reqwest::RequestBuilder {
    if let Some(key) = key { request.bearer_auth(key) } else { request }
}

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
}
