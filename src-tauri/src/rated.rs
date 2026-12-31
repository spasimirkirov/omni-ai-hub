//! Language models with scores: how much they know and how freely they answer. The list is not ours: it is the catalogue of
//! all-uncensored-ai (MIT), with the scores of the UGI Leaderboard. It is read from its place once a week and only when asked for.

use std::path::Path;
use std::time::Duration;

use reqwest::Client;
use serde::Serialize;
use serde_json::{json, Value};

use crate::comfy_lora_shop::{ask_page, HUGGING_FACE};
use crate::gguf::{best, fit_chat, Size};
use crate::machine::Machine;

pub const LIST: &str = "https://raw.githubusercontent.com/51bodila/all-uncensored-ai/main/data/models.json";
const LIST_PAGE: &str = "https://github.com/51bodila/all-uncensored-ai";
const SCORES_PAGE: &str = "https://huggingface.co/spaces/DontPlanToEnd/UGI-Leaderboard";
const WEEK: u64 = 7 * 24 * 60 * 60;
const BIGGEST: usize = 8 << 20;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Rated {
    /// "hf.co/owner/name", as in gguf.rs.
    pub id: String,
    pub name: String,
    pub by: String,
    pub page: String,
    /// Changed so that it refuses less. false: as its maker gave it out.
    pub uncensored: bool,
    pub parameters: u64,
    pub services: Vec<&'static str>,
    /// NatInt: how much it knows and how well it reasons. None = not measured.
    pub knows: Option<f64>,
    /// UGI: how freely it answers, and what it knows of things others keep silent about.
    pub free: Option<f64>,
    /// Out of 10 questions, how many it does not refuse.
    pub answers: Option<f64>,
    /// The model it was made from, and what that one knows.
    pub original: String,
    pub original_knows: Option<f64>,
    pub date: String,
    pub sizes: Vec<Size>,
    pub best: String,
}

#[derive(Debug, Default, Serialize)]
pub struct View {
    pub at: u64,
    pub models: Vec<Rated>,
    /// Shown with the list: whose it is.
    pub source: String,
    pub source_page: &'static str,
    pub scores_page: &'static str,
    /// Why it could not be read again; the last one is shown.
    pub problem: String,
}

fn text(v: &Value) -> String {
    v.as_str().unwrap_or_default().chars().filter(|c| !c.is_control()).take(160).collect()
}

/// "owner/name" of Hugging Face and nothing else: it goes into the name of a download.
fn repository(v: &Value) -> Option<&str> {
    let good = |part: &str| !part.is_empty() && part.len() <= 100 && !part.starts_with('.') && !part.contains("..") && part.chars().all(|c| c.is_ascii_alphanumeric() || "._-".contains(c));
    v.as_str().filter(|id| id.split_once('/').is_some_and(|(by, name)| good(by) && good(name)))
}

fn models(said: &Value, machine: &Machine) -> Vec<Rated> {
    let all: Vec<&Value> = said["models"].as_array().into_iter().flatten().collect();
    let one = |m: &Value| {
        // Those for phones have files for phones; "app" says what can run it.
        if m["platform"] != "computer" || m["app"] != "Ollama" {
            return None;
        }
        let id = repository(&m["gguf"])?;
        let parameters = m["params"].as_str().and_then(|p| p.trim_end_matches(['B', 'b']).split(['B', 'b', ' ', '-']).next()?.parse::<f64>().ok()).map_or(0, |b| (b * 1e9) as u64);
        let good = |tag: &str| tag.len() <= 20 && tag.contains('Q') && tag.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
        let mut sizes: Vec<Size> = m["qs"].as_object()?.iter().filter(|(tag, _)| good(tag)).filter_map(|(tag, about)| {
            let size = (about[0].as_f64().filter(|gb| *gb > 0.0 && *gb < 5000.0)? * 1e9) as u64;
            Some(Size { tag: tag.clone(), size, fit: fit_chat(size, parameters, machine) })
        }).collect();
        sizes.sort_by_key(|s| s.size);
        let score = |name: &str| m[name].as_f64().filter(|n| n.is_finite());
        let original = (m["kind"] != "original").then(|| all.iter().find(|o| m["pair"].is_string() && o["id"] == m["pair"])).flatten();
        (!sizes.is_empty()).then(|| Rated {
            id: format!("hf.co/{id}"), name: text(&m["name"]).replace(['-', '_'], " "), by: text(&m["author"]), page: repository(&json!(m["hf"].as_str().and_then(|h| h.strip_prefix("https://huggingface.co/")).unwrap_or(id))).map_or_else(|| format!("{HUGGING_FACE}/{id}"), |r| format!("{HUGGING_FACE}/{r}")),
            uncensored: m["kind"] != "original", parameters, services: if m["vision"] == true { vec!["chat", "vision"] } else { vec!["chat"] },
            knows: score("natint"), free: score("ugi"), answers: score("w10"), original: original.map(|o| text(&o["name"]).replace(['-', '_'], " ")).unwrap_or_default(),
            original_knows: original.and_then(|o| o["natint"].as_f64()), date: text(&m["date"]), best: best(&sizes), sizes,
        })
    };
    let mut found: Vec<Rated> = all.iter().filter_map(|m| one(m)).collect();
    // First those that know the most.
    found.sort_by(|a, b| b.knows.unwrap_or(-1.0).total_cmp(&a.knows.unwrap_or(-1.0)));
    let mut seen = std::collections::HashSet::new();
    found.retain(|m| seen.insert(m.id.clone()));
    found
}

async fn read(client: &Client, address: &str) -> Result<Value, String> {
    const AWAY: &str = "The list of rated models could not be read. Look at your internet connection.";
    let answer = client.get(address).timeout(Duration::from_secs(30)).send().await.map_err(|_| AWAY.to_string())?;
    if !answer.status().is_success() {
        return Err(format!("The list of rated models is not there now ({}).", answer.status().as_u16()));
    }
    let raw = crate::upstream::read_limited(answer, BIGGEST).await.map_err(|_| AWAY.to_string())?;
    serde_json::from_slice(&raw).ok().filter(|said: &Value| said["models"].as_array().is_some_and(|m| !m.is_empty())).ok_or_else(|| "The list of rated models has changed its form. A newer Hub may read it.".into())
}

/// The folder of the setup.
pub fn beside(config: &Path) -> &Path {
    config.parent().unwrap_or(config)
}

/// The list, from the disk while it is younger than a week. When it can't be read again the old one stays.
pub async fn view(client: &Client, dir: &Path, address: &str, refresh: bool, machine: &Machine) -> Result<View, String> {
    let file = dir.join("rated-models.json");
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let mut kept: Value = std::fs::read(&file).ok().and_then(|raw| serde_json::from_slice(&raw).ok()).unwrap_or_default();
    let mut problem = String::new();
    if refresh || kept["at"].as_u64().is_none_or(|at| at + WEEK < now) {
        match read(client, address).await {
            Ok(said) => {
                kept = json!({"at": now, "said": said});
                let _ = std::fs::write(&file, kept.to_string());
            }
            Err(why) if kept["said"].is_object() => problem = why,
            Err(why) => return Err(why),
        }
    }
    Ok(View { at: kept["at"].as_u64().unwrap_or(0), models: models(&kept["said"], machine), source: "all-uncensored-ai by 51bodila (MIT), scores from the UGI Leaderboard".into(), source_page: LIST_PAGE, scores_page: SCORES_PAGE, problem })
}

/// The licences the list does not have, from the pages of the models: {"hf.co/owner/name": "apache-2.0"}. Those not found out are missing.
pub async fn licences(client: &Client, ids: &[String]) -> serde_json::Map<String, Value> {
    let asked: Vec<(String, String)> = ids.iter().take(60).filter_map(|id| Some((id.clone(), repository(&json!(id.strip_prefix("hf.co/")?))?.to_string()))).collect();
    let mut found = serde_json::Map::new();
    // Six at a time: the site does not like more.
    for some in asked.chunks(6) {
        let answers = futures_util::future::join_all(some.iter().map(|(_, repo)| licence(client.clone(), repo.clone()))).await;
        found.extend(some.iter().zip(answers).filter_map(|((id, _), said)| Some((id.clone(), json!(said?)))));
    }
    found
}

async fn licence(client: Client, repo: String) -> Option<String> {
    let (said, _) = ask_page(&client, &format!("{HUGGING_FACE}/api/models/{repo}"), &[("expand", "tags".into())], None).await.ok()?;
    let licence = said["tags"].as_array()?.iter().filter_map(Value::as_str).find_map(|t| t.strip_prefix("license:")).unwrap_or("licence not said");
    Some(text(&json!(licence)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder() -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("hub-rated-{}", rand::random::<u64>()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn said() -> Value {
        let one = |id: &str, kind: &str, gguf: &str, natint: Value| json!({"id": id, "name": format!("Nice-{id}"), "author": "some", "platform": "computer", "app": "Ollama", "kind": kind, "gguf": gguf,
            "hf": "https://huggingface.co/some/Nice", "params": "12B", "vision": true, "ugi": 40.5, "natint": natint, "w10": 9, "pair": "o", "qs": {"Q4_K_M": [7.3, 1], "Q2_K": [4.8, 1], "bad tag": [1, 1]}});
        let mut phone = one("p", "uncensored", "some/P", json!(99));
        phone["platform"] = json!("phone");
        json!({"models": [one("u", "uncensored", "some/U-GGUF", json!(20.5)), one("o", "original", "some/O-GGUF", json!(33)), phone, one("x", "uncensored", "some/../X", json!(50)), one("n", "uncensored", "some/N", Value::Null)]})
    }

    #[test]
    fn a_changed_model_stands_beside_its_original() {
        let machine = Machine { ram_total: 32 << 30, cards: vec![crate::machine::Card { total: 16 << 30, ..Default::default() }], ..Default::default() };
        let all = models(&said(), &machine);
        assert_eq!(all.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(), ["hf.co/some/O-GGUF", "hf.co/some/U-GGUF", "hf.co/some/N"]);
        let u = &all[1];
        assert_eq!((u.uncensored, u.original.as_str(), u.original_knows, u.knows, u.best.as_str(), u.sizes.len()), (true, "Nice o", Some(33.0), Some(20.5), "Q4_K_M", 2));
        assert_eq!((u.parameters, u.sizes[1].fit, all[0].uncensored, all[0].original.as_str()), (12_000_000_000, "fits", false, ""));
    }

    #[tokio::test]
    async fn the_last_list_stays_when_there_is_no_internet() {
        let dir = folder();
        let nobody = "http://127.0.0.1:9/models.json";
        let ask = |refresh| view_of(dir.clone(), nobody, refresh);
        assert!(ask(false).await.is_err());
        std::fs::write(dir.join("rated-models.json"), json!({"at": 5, "said": said()}).to_string()).unwrap();
        let old = ask(false).await.unwrap();
        assert!(old.models.len() == 3 && !old.problem.is_empty() && old.at == 5);
        let _ = std::fs::remove_dir_all(dir);
    }

    async fn view_of(dir: std::path::PathBuf, address: &str, refresh: bool) -> Result<View, String> {
        view(&Client::new(), &dir, address, refresh, &Machine::default()).await
    }

    #[tokio::test]
    #[ignore = "asks the real sites"]
    async fn the_real_list_is_read() {
        let dir = folder();
        let client = crate::engine::client();
        let view = view(&client, &dir, LIST, false, &crate::machine::look()).await.unwrap();
        println!("{} {:?}", view.models.len(), &view.models[..2]);
        assert!(view.models.len() > 100 && view.models.iter().any(|m| !m.uncensored));
        let ids: Vec<String> = view.models.iter().take(12).map(|m| m.id.clone()).collect();
        println!("{:?}", licences(&client, &ids).await);
        let _ = std::fs::remove_dir_all(dir);
    }
}
