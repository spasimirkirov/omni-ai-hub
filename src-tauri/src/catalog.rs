//! What models can do and what they cost, when the provider does not say: the list of models.dev
//! (MIT; prices.rs keeps it current, a copy is built in), then the name of the model. A price is
//! never guessed.

use std::collections::HashMap;
use std::sync::{OnceLock, RwLock};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::config::{normalize_services, Price, Provider, SERVICES};
use crate::presets::preset_services;
use crate::upstream::OfferedModel;

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Entry {
    #[serde(rename = "in")]
    pub input: Option<u64>,
    pub out: Option<u64>,
    pub cached: Option<u64>,
    #[serde(default)]
    pub vision: bool,
    #[serde(default)]
    pub reasoning: bool,
    #[serde(default)]
    pub text: bool,
    #[serde(default)]
    pub released: String,
    #[serde(default)]
    pub old: bool,
    /// How many tokens it can read.
    #[serde(default)]
    pub context: Option<u64>,
}

pub type Catalog = HashMap<String, HashMap<String, Entry>>;

/// The list that was fetched, and when it was last checked.
static FETCHED: RwLock<Option<(Catalog, i64)>> = RwLock::new(None);

pub fn use_list(list: Catalog, checked: i64) {
    *FETCHED.write().unwrap() = Some((list, checked));
}

/// When the prices were last checked, in milliseconds; None while the built-in ones are used.
pub fn checked() -> Option<i64> {
    FETCHED.read().unwrap().as_ref().map(|(_, at)| *at)
}

/// A provider the fetched list knows is looked up only there: an old price would be wrong.
fn find_in(fetched: Option<&Catalog>, preset: &str, model: &str) -> Option<Entry> {
    static BUILT_IN: OnceLock<Catalog> = OnceLock::new();
    let built_in = BUILT_IN.get_or_init(|| serde_json::from_str(include_str!("../catalog.json")).expect("catalog.json"));
    let models = fetched.and_then(|list| list.get(preset)).or_else(|| built_in.get(preset))?;
    models.get(model.trim_start_matches("models/")).cloned()
}

fn find(preset: &str, model: &str) -> Option<Entry> {
    find_in(FETCHED.read().unwrap().as_ref().map(|(list, _)| list), preset, model)
}

impl Entry {
    fn price(&self) -> Option<Price> {
        Some(Price { input: self.input?, output: self.out.unwrap_or(0), cached: self.cached })
    }
}

/// How many tokens a provider's model can read, when the catalog knows.
pub fn context(provider: &Provider, model: &str) -> Option<u64> {
    find(&provider.preset, model)?.context
}

/// The catalog's price of a provider's model.
pub fn price(provider: &Provider, model: &str) -> Option<Price> {
    find(&provider.preset, model)?.price()
}

const RERANK: &[&str] = &["rerank"];
const EMBED: &[&str] = &["embed", "bge-", "gte-", "e5-", "minilm"];
/// Speech recognition: before the voices, "whisper" names no voice.
const STT: &[&str] = &["whisper", "transcribe", "parakeet", "canary", "stt"];
const VIDEO: &[&str] = &["sora", "veo-", "video", "kling", "hailuo", "seedance"];
const IMAGES: &[&str] = &["flux", "sdxl", "stable-diffusion", "sd3", "dall-e", "gpt-image", "imagen", "-image"];
const TTS: &[&str] = &["tts", "kokoro", "eleven", "orpheus", "sonic", "speech"];
/// Only at the start of the name: they are short.
const DECISION: &[&str] = &["jev", "tev1", "laya"];
const VISION: &[&str] =
    &["-vl", "vision", "gpt-4o", "gpt-5", "claude-", "gemini", "llava", "pixtral", "gemma3", "gemma-3", "qwen2.5vl", "qwen3-vl", "grok-4"];
const REASONING: &[&str] =
    &["gpt-5", "gpt-oss", "deepseek-r1", "reason", "thinking", "qwq", "magistral", "qwen3", "claude-", "gemini-2.5", "gemini-3", "grok-4"];

/// What a model does, judging by its name.
pub fn guess(id: &str) -> Vec<&'static str> {
    let name = id.to_lowercase();
    let has = |hints: &[&str]| hints.iter().any(|h| name.contains(h));
    for (hints, service) in
        [(RERANK, "rerank"), (EMBED, "embeddings"), (STT, "stt"), (VIDEO, "video"), (IMAGES, "images"), (TTS, "tts")]
    {
        if has(hints) {
            return vec![service];
        }
    }
    let short = name.rsplit('/').next().unwrap_or(&name);
    if DECISION.iter().any(|h| short.starts_with(h)) {
        return vec!["decision"];
    }
    let mut services = vec!["chat"];
    services.extend(has(VISION).then_some("vision"));
    services.extend(has(REASONING).then_some("reasoning"));
    services
}

fn strings(value: Option<&Value>) -> Vec<&str> {
    value.and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_str).collect()).unwrap_or_default()
}

/// What the provider's own list says a model does. Some(empty): nothing an app can ask for.
fn stated(provider: &Provider, entry: &Value) -> Option<Vec<&'static str>> {
    match provider.preset.as_str() {
        "openrouter" => {
            let endpoints = strings(entry.get("endpoints"));
            if endpoints.is_empty() {
                return None;
            }
            let inputs = strings(entry.pointer("/architecture/input_modalities"));
            let mut services = Vec::new();
            for endpoint in endpoints {
                match endpoint.trim_start_matches("/api/v1/") {
                    "chat/completions" => {
                        services.push("chat");
                        services.extend(inputs.contains(&"image").then_some("vision"));
                        services.extend(strings(entry.get("supported_parameters")).contains(&"reasoning").then_some("reasoning"));
                    }
                    "audio/speech" => services.push("tts"),
                    "images" => services.push("images"),
                    "audio/transcriptions" => services.push("stt"),
                    "embeddings" => services.push("embeddings"),
                    "rerank" => services.push("rerank"),
                    "decisions" => services.push("decision"),
                    "videos" => services.push("video"),
                    _ => {}
                }
            }
            Some(services)
        }
        "cohere" => {
            let endpoints = strings(entry.get("endpoints"));
            let mut services = Vec::new();
            for (endpoint, service) in [("chat", "chat"), ("embed", "embeddings"), ("rerank", "rerank")] {
                services.extend(endpoints.contains(&endpoint).then_some(service));
            }
            services.extend((services.contains(&"chat") && strings(entry.get("features")).contains(&"vision")).then_some("vision"));
            Some(services)
        }
        "typesafe" => Some(vec!["decision"]),
        // Its own list (/api/tags); an older Ollama says nothing about abilities.
        "ollama-local" | "ollama-network" => {
            let able = strings(entry.get("capabilities"));
            if able.is_empty() {
                return None;
            }
            let mut services = Vec::new();
            let chat = able.contains(&"completion");
            for (ability, service) in [("completion", "chat"), ("vision", "vision"), ("thinking", "reasoning"), ("embedding", "embeddings"), ("decision", "decision")] {
                let fits = chat || !matches!(service, "vision" | "reasoning");
                services.extend((fits && able.contains(&ability)).then_some(service));
            }
            Some(services)
        }
        "venice" => {
            let able = |what: &str| entry.pointer(&format!("/model_spec/capabilities/{what}")).and_then(Value::as_bool) == Some(true);
            if entry.pointer("/model_spec/offline").and_then(Value::as_bool) == Some(true) {
                return Some(vec![]);
            }
            match entry.get("type").and_then(Value::as_str)? {
                "text" => {
                    let mut services = vec!["chat"];
                    services.extend(able("supportsVision").then_some("vision"));
                    services.extend(able("supportsReasoning").then_some("reasoning"));
                    Some(services)
                }
                "image" => Some(vec!["images"]),
                "tts" => Some(vec!["tts"]),
                "asr" => Some(vec!["stt"]),
                "embedding" => Some(vec!["embeddings"]),
                // Its videos, music and tools for pictures are asked for in ways of their own.
                _ => Some(vec![]),
            }
        }
        "together" => match entry.get("type").and_then(Value::as_str)? {
            "image" => Some(vec!["images"]),
            "embedding" => Some(vec!["embeddings"]),
            "chat" => None,
            "audio" => Some(vec!["tts"]),
            _ => Some(vec![]),
        },
        _ => None,
    }
}

/// "0.0000003" dollars a token -> micro-dollars per million tokens.
fn listed_price(entry: &Value) -> Option<Price> {
    let read = |key: &str| -> Option<u64> {
        let value: f64 = entry.pointer(&format!("/pricing/{key}"))?.as_str()?.parse().ok()?;
        (value >= 0.0).then(|| (value * 1e12).round() as u64)
    };
    Some(Price { input: read("prompt")?, output: read("completion")?, cached: read("input_cache_read") })
}

/// Venice: dollars for a million tokens.
fn venice_price(entry: &Value) -> Option<Price> {
    let read = |key: &str| entry.pointer(&format!("/model_spec/pricing/{key}/usd"))?.as_f64().filter(|v| *v >= 0.0).map(|v| (v * 1e6).round() as u64);
    (entry["type"] == "text").then_some(())?;
    Some(Price { input: read("input")?, output: read("output")?, cached: read("cache_input") })
}

/// How private a model is, where its provider says so. What only the Hub would have to encrypt is not promised.
fn privacy(provider: &Provider, entry: &Value) -> String {
    if provider.preset != "venice" {
        return String::new();
    }
    if entry.pointer("/model_spec/capabilities/supportsTeeAttestation").and_then(Value::as_bool) == Some(true) {
        return "tee".into();
    }
    entry.pointer("/model_spec/privacy").and_then(Value::as_str).filter(|p| ["private", "anonymized"].contains(p)).unwrap_or("").into()
}

/// One line of a provider's model list; None when no app could use the model.
pub fn describe(provider: &Provider, id: &str, entry: &Value) -> Option<OfferedModel> {
    let known = find(&provider.preset, id);
    let from_openrouter = provider.preset == "openrouter";
    let mut services: Vec<String> = match stated(provider, entry) {
        Some(services) if services.is_empty() => return None,
        Some(services) => services.iter().map(|s| s.to_string()).collect(),
        None => {
            let mut guessed = guess(id);
            if let Some(known) = known.as_ref().filter(|k| k.text && guessed[0] == "chat") {
                guessed = vec!["chat"];
                guessed.extend(known.vision.then_some("vision"));
                guessed.extend(known.reasoning.then_some("reasoning"));
            }
            let offered = preset_services(&provider.preset);
            // Any chat model may turn out to see or think: providers add that over time.
            let allowed = |s: &str| offered.contains(&s) || (matches!(s, "vision" | "reasoning") && offered.contains(&"chat"));
            guessed.into_iter().filter(|s| allowed(s)).map(String::from).collect()
        }
    };
    if !services.is_empty() {
        services = normalize_services(&services);
    }
    let created = entry.get("created").and_then(Value::as_i64).filter(|t| (from_openrouter || provider.preset == "venice") && *t > 0);
    Some(OfferedModel {
        id: id.to_string(),
        free: false,
        services,
        // Only what a token costs: other kinds are priced in ways this number does not say.
        price: if from_openrouter { listed_price(entry) } else if provider.preset == "venice" { venice_price(entry) } else { known.as_ref().and_then(Entry::price) },
        recommended: false,
        privacy: privacy(provider, entry),
        released: known.map(|k| k.released.clone()).filter(|r| !r.is_empty()).or(created.map(|t| format!("{t:012}"))).unwrap_or_default(),
    })
}

/// A few models worth having on from the start: everything on the user's own server, else the
/// newest chat models and one of each other kind.
pub fn recommend(provider: &Provider, models: &mut [OfferedModel]) {
    let category = provider.preset().map(|p| p.category).unwrap_or("custom");
    if category != "cloud" && (category != "custom" || models.len() <= 20) {
        models.iter_mut().for_each(|m| m.recommended = !m.services.is_empty());
        return;
    }
    let dated = regex::Regex::new(r"-(\d{4}-\d{2}-\d{2}|\d{8}|\d{4})$").unwrap();
    let odd = ["preview", "exp", "latest", "beta", "guard", "moderation", "realtime", "audio", "search", ":", "-pro", "auto", "e2ee", "uncensored", "abliterated", "lustify"];
    let plain = |m: &OfferedModel| !dated.is_match(&m.id) && !odd.iter().any(|w| m.id.contains(w));
    let mut order: Vec<usize> = (0..models.len()).collect();
    order.sort_by(|a, b| models[*b].released.cmp(&models[*a].released).then(models[*a].id.cmp(&models[*b].id)));
    let mut chosen: Vec<usize> = Vec::new();
    let is_chat = |m: &OfferedModel| m.services.first().is_some_and(|s| s == "chat");
    if provider.preset == "openrouter" {
        for lab in ["openai/", "anthropic/", "google/", "deepseek/", "x-ai/"] {
            chosen.extend(order.iter().find(|i| models[**i].id.starts_with(lab) && is_chat(&models[**i]) && plain(&models[**i])));
        }
        // A new account has no credit yet: this one answers all the same.
        chosen.extend(order.iter().find(|i| models[**i].id == "openrouter/free"));
    } else {
        let current = |m: &OfferedModel| find(&provider.preset, &m.id).is_some_and(|k| k.text && !k.old);
        chosen.extend(order.iter().filter(|i| is_chat(&models[**i]) && plain(&models[**i]) && current(&models[**i])).take(5));
        if chosen.is_empty() {
            chosen.extend(order.iter().filter(|i| is_chat(&models[**i])).take(5));
        }
        for service in SERVICES.iter().filter(|s| !["chat", "vision", "reasoning"].contains(s)) {
            let one = |plain_only: bool| {
                order.iter().find(|i| models[**i].services.iter().any(|s| s == service) && (!plain_only || plain(&models[**i])))
            };
            chosen.extend(one(true).or_else(|| one(false)));
        }
    }
    chosen.into_iter().for_each(|i| models[i].recommended = true);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::upstream::parse_model_list;
    use serde_json::json;

    fn provider(preset: &str) -> Provider {
        Provider { id: "p".into(), name: "P".into(), preset: preset.into(), ..Default::default() }
    }
    fn list(preset: &str, data: Value) -> Vec<OfferedModel> {
        parse_model_list(json!({ "data": data }).to_string().as_bytes(), &provider(preset)).unwrap()
    }

    #[test]
    fn venice_says_what_a_model_does_costs_and_keeps() {
        let text = |id: &str, tee: bool, privacy: &str| json!({"id": id, "type": "text", "created": 1794268800, "model_spec": {"privacy": privacy, "offline": false,
            "pricing": {"input": {"usd": 5}, "cache_input": {"usd": 0.25}, "output": {"usd": 25}}, "capabilities": {"supportsVision": true, "supportsReasoning": false, "supportsTeeAttestation": tee}}});
        let mut gone = text("gone", false, "private");
        gone["model_spec"]["offline"] = json!(true);
        let models = list("venice", json!([text("a", false, "anonymized"), text("b", true, "private"), gone, {"id": "k", "type": "tts", "model_spec": {"privacy": "private", "pricing": {"input": {"usd": 3.5}}}}, {"id": "v", "type": "video", "model_spec": {}}]));
        let seen: Vec<_> = models.iter().map(|m| (m.id.as_str(), m.services.join(" "), m.privacy.as_str(), m.price.as_ref().map(|p| p.output))).collect();
        assert_eq!(seen, [("a", "chat vision".to_string(), "anonymized", Some(25_000_000)), ("b", "chat vision".into(), "tee", Some(25_000_000)), ("k", "tts".into(), "private", None)]);
    }

    #[test]
    fn kinds_are_guessed_from_names() {
        for (id, services) in [
            ("bge-reranker-v2-m3", vec!["rerank"]),
            ("text-embedding-3-small", vec!["embeddings"]),
            ("whisper-large-v3", vec!["stt"]),
            ("gpt-4o-mini-tts", vec!["tts"]),
            ("gemini-2.5-flash-image", vec!["images"]),
            ("sora-2", vec!["video"]),
            ("llama-3.3-70b", vec!["chat"]),
            ("together/tev1:0.8b", vec!["decision"]),
            ("qwen3-vl-8b", vec!["chat", "vision", "reasoning"]),
        ] {
            assert_eq!(guess(id), services, "{id}");
        }
    }

    #[test]
    fn ollama_says_itself_what_a_model_does() {
        let models = list("ollama-local", json!([
            {"name": "a-judge:1b", "capabilities": ["decision"]},
            {"name": "b:latest", "capabilities": ["embedding"]},
            {"name": "c:e2b", "capabilities": ["completion", "vision", "audio", "tools", "thinking"]},
            {"name": "tev1:0.8b"},
        ]));
        let services: Vec<_> = models.iter().map(|m| m.services.join(" ")).collect();
        assert_eq!(services, ["decision", "embeddings", "chat vision reasoning", "decision"]);
    }

    #[test]
    fn a_fetched_price_replaces_the_built_in_one() {
        let entry = Entry { input: Some(7), ..Default::default() };
        let fetched = Catalog::from([("openai".to_string(), HashMap::from([("gpt-4o".to_string(), entry)]))]);
        assert_eq!(find_in(Some(&fetched), "openai", "gpt-4o").unwrap().input, Some(7));
        assert!(find_in(Some(&fetched), "openai", "gpt-4.1").is_none(), "gone from the list: its old price is not used");
        assert!(find_in(Some(&fetched), "anthropic", "gpt-4o").is_none());
        assert_eq!(find_in(None, "openai", "gpt-4o").unwrap().input, Some(2_500_000));
    }

    #[test]
    fn the_catalog_knows_prices_and_abilities() {
        let price = price(&provider("openai"), "gpt-4o").unwrap();
        assert_eq!((price.input, price.output, price.cached), (2_500_000, 10_000_000, Some(1_250_000)));
        assert!(super::price(&provider("openai"), "no-such-model").is_none());
        assert!(super::price(&provider("custom"), "gpt-4o").is_none(), "someone else's server has its own price");
        let models = list("deepseek", json!([{"id": "deepseek-chat"}]));
        assert_eq!(models[0].services[0], "chat");
    }

    #[test]
    fn openrouter_says_what_each_model_does_and_costs() {
        let models = list("openrouter", json!([
            {"id": "openai/a", "created": 5, "endpoints": ["/api/v1/chat/completions"], "supported_parameters": ["reasoning"],
             "architecture": {"input_modalities": ["text", "image"]}, "pricing": {"prompt": "0.0000003", "completion": "0.0000012"}},
            {"id": "openai/old", "created": 1, "endpoints": ["/api/v1/chat/completions"]},
            {"id": "x/batch", "endpoints": ["/api/v1/batches"]},
            {"id": "x/jev", "endpoints": ["/api/v1/decisions"]},
            {"id": "x/v", "endpoints": ["/api/v1/videos"]}
        ]));
        assert_eq!(models.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(), ["openai/a", "openai/old", "x/jev", "x/v"]);
        assert_eq!(models[0].services, ["chat", "vision", "reasoning"]);
        assert_eq!(models[0].price, Some(Price { input: 300_000, output: 1_200_000, cached: None }));
        assert!(models[0].recommended && !models[1].recommended);
        assert_eq!((models[2].services[0].as_str(), models[3].services[0].as_str()), ("decision", "video"));
    }

    #[test]
    fn a_new_openrouter_account_has_a_free_model_on() {
        let models = list("openrouter", json!([
            {"id": "openai/a", "created": 5, "endpoints": ["/api/v1/chat/completions"]},
            {"id": "openrouter/free", "created": 1, "endpoints": ["/api/v1/chat/completions"]},
            {"id": "openrouter/auto", "created": 1, "endpoints": ["/api/v1/chat/completions"]}
        ]));
        assert_eq!(models.iter().filter(|m| m.recommended).map(|m| m.id.as_str()).collect::<Vec<_>>(), ["openai/a", "openrouter/free"]);
    }

    #[test]
    fn cerebras_models_have_prices_and_abilities() {
        assert!(price(&provider("cerebras"), "gpt-oss-120b").is_some());
        let models = list("cerebras", json!([{"id": "gpt-oss-120b"}, {"id": "qwen-3.8-27b"}]));
        assert_eq!(models[0].services, ["chat", "reasoning"]);
        assert_eq!(models[1].services, ["chat", "vision", "reasoning"]);
    }

    #[test]
    fn a_new_connection_starts_with_a_few_models_and_a_local_one_with_all() {
        let ids: Vec<Value> = (0..40).map(|n| json!({"id": format!("zz-{n:02}")})).chain([json!({"id": "gpt-4o"}), json!({"id": "tts-1"})]).collect();
        let cloud = list("openai", json!(ids));
        let on: Vec<&str> = cloud.iter().filter(|m| m.recommended).map(|m| m.id.as_str()).collect();
        assert!(on.contains(&"tts-1") && on.len() <= 6, "{on:?}");
        assert!(list("ollama-local", json!(ids[..40])).iter().all(|m| m.recommended));
    }
}
