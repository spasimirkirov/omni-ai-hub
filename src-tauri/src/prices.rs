//! Prices that stay current: once a day the public list of models.dev (MIT) is asked for, and the
//! part about our providers is kept in prices.json. The request says nothing about the user. Until
//! there is an answer, or without one, the last list, or the one built into the program, is used.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use futures_util::StreamExt;
use reqwest::header::{ETAG, IF_NONE_MATCH};
use serde::{Deserialize, Serialize};

use crate::catalog::{self, Catalog, Entry};
use crate::store::Store;
use crate::{info, warn};

pub const SOURCE: &str = "https://models.dev/api.json";
const DAY_MS: i64 = 24 * 60 * 60 * 1000;
/// It is about 8 MB unpacked.
const MAX_LIST: usize = 48 * 1024 * 1024;

/// Our preset and the name models.dev has for it. The same as in scripts/update-catalog.mjs.
const PROVIDERS: [(&str, &str); 13] = [
    ("openai", "openai"),
    ("anthropic", "anthropic"),
    ("gemini", "google"),
    ("deepseek", "deepseek"),
    ("groq", "groq"),
    ("mistral", "mistral"),
    ("deepinfra", "deepinfra"),
    ("together", "togetherai"),
    ("fireworks", "fireworks-ai"),
    ("ollama", "ollama-cloud"),
    ("xai", "xai"),
    ("cohere", "cohere"),
    ("cerebras", "cerebras"),
];

#[derive(Default, Serialize, Deserialize)]
struct Saved {
    etag: String,
    /// When models.dev last answered, in milliseconds.
    checked: i64,
    models: Catalog,
}

#[derive(Deserialize)]
struct TheirProvider {
    #[serde(default)]
    models: HashMap<String, TheirModel>,
}

#[derive(Deserialize)]
struct TheirModel {
    #[serde(default)]
    cost: Cost,
    #[serde(default)]
    modalities: Modalities,
    #[serde(default)]
    reasoning: bool,
    #[serde(default)]
    release_date: String,
    #[serde(default)]
    status: String,
    #[serde(default)]
    limit: Limit,
}

#[derive(Default, Deserialize)]
struct Limit {
    context: Option<u64>,
}

#[derive(Default, Deserialize)]
struct Cost {
    input: Option<f64>,
    output: Option<f64>,
    cache_read: Option<f64>,
}

#[derive(Default, Deserialize)]
struct Modalities {
    #[serde(default)]
    input: Vec<String>,
    #[serde(default)]
    output: Vec<String>,
}

fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

/// Dollars -> micro-dollars.
fn micro(dollars: Option<f64>) -> Option<u64> {
    dollars.filter(|d| d.is_finite() && *d >= 0.0).map(|d| (d * 1e6).round() as u64)
}

/// The part of the list that is about our providers. One that is missing there is left out, so its
/// built-in prices stay in force.
fn reduce(raw: &[u8]) -> Result<Catalog, String> {
    let mut all: HashMap<String, TheirProvider> = serde_json::from_slice(raw).map_err(|e| format!("the list could not be read: {e}"))?;
    let mut out = Catalog::new();
    for (ours, theirs) in PROVIDERS {
        let models = all.remove(theirs).map(|p| p.models).unwrap_or_default();
        if models.is_empty() {
            continue;
        }
        let entry = |m: TheirModel| {
            let has = |list: &[String], what: &str| list.iter().any(|x| x == what);
            let text = has(&m.modalities.output, "text");
            Entry {
                input: micro(m.cost.input),
                out: micro(m.cost.output),
                cached: micro(m.cost.cache_read),
                vision: text && has(&m.modalities.input, "image"),
                reasoning: m.reasoning,
                text,
                released: m.release_date,
                old: m.status == "deprecated",
                context: m.limit.context.filter(|n| *n > 0),
            }
        };
        out.insert(ours.into(), models.into_iter().map(|(id, m)| (id, entry(m))).collect());
    }
    // OpenRouter says its prices itself; only the sizes are taken from here.
    if let Some(router) = all.remove("openrouter").filter(|_| !out.is_empty()) {
        let sizes = router.models.into_iter().filter(|(_, m)| m.limit.context.is_some_and(|n| n > 0));
        out.insert("openrouter".into(), sizes.map(|(id, m)| (id, Entry { context: m.limit.context, ..Default::default() })).collect());
    }
    if out.is_empty() {
        return Err("the list has none of our providers".into());
    }
    Ok(out)
}

fn path_for(store: &Store) -> PathBuf {
    store.path().with_file_name("prices.json")
}

fn read(path: &Path) -> Option<Saved> {
    serde_json::from_slice::<Saved>(&std::fs::read(path).ok()?).ok().filter(|s| !s.models.is_empty())
}

/// Atomic: Pal Engine's copy of the program may be reading it.
fn write(saved: &Saved, path: &Path) -> Result<(), String> {
    let tmp = path.with_file_name(format!(".prices-{}.json", rand::random::<u64>()));
    let text = serde_json::to_vec(saved).map_err(|e| e.to_string())?;
    let dir = path.parent().unwrap_or(Path::new("."));
    std::fs::create_dir_all(dir).and_then(|_| std::fs::write(&tmp, text)).and_then(|_| std::fs::rename(&tmp, path)).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        format!("the prices could not be saved: {e}")
    })
}

/// The newest list there is: the saved one when it has not changed since.
async fn fetch(source: &str, saved: Option<Saved>) -> Result<Saved, String> {
    let failed = |e: reqwest::Error| format!("models.dev did not answer: {}", e.without_url());
    let client = reqwest::Client::builder().timeout(Duration::from_secs(60)).build().map_err(failed)?;
    let mut request = client.get(source);
    if let Some(saved) = saved.as_ref().filter(|s| !s.etag.is_empty()) {
        request = request.header(IF_NONE_MATCH, &saved.etag);
    }
    let answer = request.send().await.map_err(failed)?;
    if let (304, Some(saved)) = (answer.status().as_u16(), saved) {
        return Ok(Saved { checked: now(), ..saved });
    }
    if !answer.status().is_success() {
        return Err(format!("models.dev answered with {}", answer.status().as_u16()));
    }
    let etag = answer.headers().get(ETAG).and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
    let mut raw = Vec::new();
    let mut body = answer.bytes_stream();
    while let Some(chunk) = body.next().await {
        raw.extend_from_slice(&chunk.map_err(failed)?);
        if raw.len() > MAX_LIST {
            return Err("the list is too long".into());
        }
    }
    let models = tokio::task::spawn_blocking(move || reduce(&raw)).await.map_err(|e| e.to_string())??;
    Ok(Saved { etag, checked: now(), models })
}

/// Asks now. An error leaves the prices as they were.
pub async fn update(store: &Store) -> Result<(), String> {
    let path = path_for(store);
    let saved = fetch(SOURCE, read(&path)).await?;
    let written = write(&saved, &path);
    catalog::use_list(saved.models, saved.checked);
    written
}

/// Puts the saved list in force, then looks once a day for a newer one, for as long as the program runs.
pub async fn keep_fresh(store: Arc<Store>) {
    loop {
        // The other copy of the program may have asked already.
        let checked = read(&path_for(&store)).map(|saved| {
            let checked = saved.checked;
            catalog::use_list(saved.models, checked);
            checked
        });
        // The program starts first; one that ends at once asks for nothing.
        tokio::time::sleep(Duration::from_secs(5)).await;
        let age = now() - checked.unwrap_or(0);
        if store.config().settings.update_prices && !(0..DAY_MS).contains(&age) {
            match update(&store).await {
                Ok(()) => info!("The prices are up to date"),
                Err(problem) => warn!("The prices were not updated: {problem}"),
            }
        }
        tokio::time::sleep(Duration::from_secs(60 * 60)).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::{HeaderMap, StatusCode};
    use axum::response::IntoResponse;
    use axum::routing::get;
    use serde_json::json;

    fn theirs() -> String {
        json!({
            "openai": {"models": {"gpt-9": {
                "cost": {"input": 1.25, "output": 10, "cache_read": 0.125}, "reasoning": true, "limit": {"context": 400000, "output": 8}, "release_date": "2026-12-01",
                "modalities": {"input": ["text", "image"], "output": ["text"]}}, "odd": {"cost": {"input": -1}}}},
            "google": {"models": {}},
            "openrouter": {"models": {"a/b": {"cost": {"input": 5}, "limit": {"context": 9000}}, "no-size": {}}},
            "somebody-else": {"models": {"x": {}}},
        })
        .to_string()
    }

    #[test]
    fn only_our_providers_are_kept_and_prices_are_whole_numbers() {
        let list = reduce(theirs().as_bytes()).unwrap();
        assert_eq!(list.len(), 2, "an empty provider keeps its built-in prices");
        assert_eq!((list["openai"]["gpt-9"].context, list["openai"]["odd"].context), (Some(400_000), None));
        let router = &list["openrouter"];
        assert_eq!((router.len(), router["a/b"].context, router["a/b"].input), (1, Some(9000), None), "OpenRouter says its prices itself");
        let gpt = &list["openai"]["gpt-9"];
        assert_eq!((gpt.input, gpt.out, gpt.cached), (Some(1_250_000), Some(10_000_000), Some(125_000)));
        assert!(gpt.vision && gpt.reasoning && gpt.text && !gpt.old);
        assert_eq!(list["openai"]["odd"].input, None, "a senseless price is no price");
        assert!(reduce(b"<html>").is_err());
        assert!(reduce(b"{}").is_err());
    }

    #[tokio::test]
    async fn an_unchanged_list_is_not_sent_again_and_an_error_changes_nothing() {
        let list = get(|headers: HeaderMap| async move {
            match headers.get(IF_NONE_MATCH).is_some_and(|v| v == "\"one\"") {
                true => StatusCode::NOT_MODIFIED.into_response(),
                false => ([(ETAG, "\"one\"")], theirs()).into_response(),
            }
        });
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let app = axum::Router::new().route("/list", list).route("/broken", get(|| async { StatusCode::BAD_GATEWAY }));
        tokio::spawn(async move { axum::serve(listener, app).await });

        let first = fetch(&format!("{base}/list"), None).await.unwrap();
        assert_eq!(first.etag, "\"one\"");
        let path = std::env::temp_dir().join(format!("omni-prices-{}.json", rand::random::<u64>()));
        write(&Saved { checked: 5, ..first }, &path).unwrap();
        let again = fetch(&format!("{base}/list"), read(&path)).await.unwrap();
        assert!(again.checked > 5);
        assert_eq!(again.models["openai"]["gpt-9"].input, Some(1_250_000));
        assert!(fetch(&format!("{base}/broken"), read(&path)).await.is_err());
        std::fs::write(&path, "{oops").unwrap();
        assert!(read(&path).is_none(), "a damaged file is asked for again");
        std::fs::remove_file(path).unwrap();
    }
}
