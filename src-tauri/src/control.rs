//! What a connected program can do with the Hub, as it could with Ollama or LM Studio: see which models can be
//! had, have one downloaded, load and unload one, and have its own size of context. Downloads ask the user first,
//! unless they allowed this program to do it by itself (offering.rs).

use std::collections::HashMap;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::Duration;

use axum::body::Bytes;
use axum::extract::{Extension, Query, State};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use futures_util::StreamExt;
use serde::Serialize;
use serde_json::{json, Value};

use crate::comfy_get::{self, PACKS};
use crate::config::{ability_named, Config, ModelEntry, Provider};
use crate::downloads::{History, What, STOPPED};
use crate::graphics::{self, Loaded};
use crate::machine::{self, Machine};
use crate::presets::{preset_for, Preset};
use crate::routing::{split_model, Target};
use crate::server::{bad_request, error_answer, parse_object, AppState, Caller, Shared};
use crate::upstream::{list_models, UpstreamError};
use crate::{comfy, room, speech};

pub const OLLAMA: &str = "ollama-local";
pub const LMSTUDIO: &str = "lmstudio-local";
/// How Ollama writes a model of Hugging Face; the Hub writes it so for LM Studio too.
pub const FACE: &str = "hf.co/";
const LIBRARY: &str = "https://registry.ollama.ai/v2";
/// The Hub's own entries in Ollama: the same files with another size of context.
pub const SIZED: &str = "omni-context/";
const SOON: Duration = Duration::from_millis(2500);

/// Good ones to begin with; every other name of Ollama's library works too. (name, megabytes, abilities, about)
const FROM_OLLAMA: [(&str, u64, &str, &str); 15] = [
    ("qwen3.5:2b", 2680, "chat vision reasoning", "Small and quick. Sees pictures and uses tools."),
    ("qwen3.5:4b", 3320, "chat vision reasoning", "Small, and good for its size. Sees pictures and uses tools."),
    ("qwen3.5:9b", 6550, "chat vision reasoning", "For a card with 12 GB. Sees pictures and uses tools."),
    ("gemma4:e2b", 4590, "chat vision reasoning", "Google's small one. Sees pictures and uses tools."),
    ("gemma4:e4b", 6580, "chat vision reasoning", "Google's middle one. Sees pictures and uses tools."),
    ("gemma4:12b", 8020, "chat vision reasoning", "Google's bigger one, for a card with 12 GB or more. Sees pictures and uses tools."),
    ("ministral-3:8b", 6020, "chat vision", "By Mistral. Sees pictures and uses tools."),
    ("qwen3:4b-instruct-2507-q4_K_M", 2498, "chat", "Small and quick text model that answers without thinking first. Good for shortening long chats."),
    ("tev1:0.8b-q8_0", 830, "decision", "Very quick decisions, on every computer."),
    ("tev1:latest", 4610, "decision reasoning", "Decisions, bigger and more exact."),
    ("embeddinggemma:300m", 620, "embeddings", "Search by meaning, small, by Google."),
    ("embeddinggemma-2:270m", 304, "embeddings", "Search by meaning, by Google. The newer one, for text only."),
    ("embeddinggemma-2:740m", 1285, "embeddings", "Search by meaning, by Google. The newer one, bigger."),
    ("qwen3-embedding:0.6b", 640, "embeddings", "Search by meaning, small."),
    ("bge-m3:latest", 1160, "embeddings", "Search by meaning, in many languages."),
];

/// A model a program can use now or have.
#[derive(Debug, Clone, Default, Serialize)]
pub struct Item {
    /// What to ask for in POST /v1/hub/requests.
    pub id: String,
    pub object: &'static str,
    pub name: String,
    pub about: String,
    pub services: Vec<String>,
    /// Short codes; null = not known, or it is no matter of languages.
    pub languages: Option<Vec<String>>,
    /// The program that runs it: "ollama", "lmstudio", "comfyui" or "hub".
    pub engine: &'static str,
    /// Bytes to download; 0 = not known.
    pub size: u64,
    /// "fits", "slower", "too_big", or "" when it is not known.
    pub fit: &'static str,
    /// Its files are on this computer.
    pub installed: bool,
    /// What to send as `model` in a request; null until it is on in the Hub.
    pub model: Option<String>,
    /// This program can use it now.
    pub usable: bool,
}

/// How a model of this size gets on with this computer.
pub fn fit_of(size: u64, machine: &Machine) -> &'static str {
    if size == 0 { "" } else { comfy_get::fit_size(size, machine) }
}

/// Ollama's own way to write a name: "gemma4" is "gemma4:latest".
pub fn whole_name(name: &str) -> Option<String> {
    let good = !name.is_empty() && name.len() <= 200 && name.starts_with(|c: char| c.is_ascii_alphanumeric()) && !name.contains("..") && !name.contains("//")
        && name.chars().all(|c| c.is_ascii_alphanumeric() || "._-/:".contains(c)) && !name.starts_with(SIZED) && !name.ends_with(['/', ':']);
    good.then(|| if name.rsplit('/').next().is_some_and(|last| last.contains(':')) { name.to_string() } else { format!("{name}:latest") })
}

fn same_name(preset: &str, a: &str, b: &str) -> bool {
    a == b || preset == OLLAMA && whole_name(a).zip(whole_name(b)).is_some_and(|(a, b)| a.eq_ignore_ascii_case(&b))
}

/// The provider of this kind, or what it would be.
pub fn provider_of(config: &Config, preset: &'static Preset) -> Provider {
    let all = || config.providers.iter().filter(|p| p.preset == preset.id);
    all().find(|p| p.is_here()).or_else(|| all().next()).cloned()
        .unwrap_or_else(|| Provider { id: preset.id.into(), name: preset.name.into(), base_url: preset.base_url.into(), preset: preset.id.into(), ..Default::default() })
}

pub fn root_of(provider: &Provider) -> &str {
    provider.base_url.trim_end_matches('/').trim_end_matches("/v1")
}

/// The full name of a model that is on, whatever its provider is called here.
pub fn on(config: &Config, preset: &str, model: &str) -> Option<String> {
    let find = |provider: &Provider| {
        let used = || provider.models.iter().filter(|m| !m.services.is_empty());
        let lighter = || used().find(|m| preset == comfy::PRESET && crate::comfy_recipes::same_model(&m.id, model));
        used().find(|m| same_name(preset, &m.id, model)).or_else(lighter).map(|m| format!("{}/{}", provider.id, m.id))
    };
    // The one on this computer first, then those on others.
    let mut all: Vec<&Provider> = config.providers.iter().filter(|p| p.preset == preset).collect();
    all.sort_by_key(|p| !p.is_here());
    all.into_iter().find_map(find)
}

/// The same for a name as `wish` takes it, such as "comfyui/z-image-turbo". Asks nobody.
pub fn ready(config: &Config, asked: &str) -> Option<String> {
    let (preset, name) = split_model(asked)?;
    match preset {
        comfy::PRESET => on(config, preset, &crate::comfy_recipes::id_of(&PACKS.iter().find(|p| p.id == name)?.files[0].name)),
        OLLAMA => on(config, preset, &whole_name(name)?),
        _ => on(config, preset, name),
    }
}

/// None: the program does not answer.
async fn there(state: &AppState, preset: &'static str) -> Option<Vec<crate::upstream::OfferedModel>> {
    let config = state.store.config();
    let provider = provider_of(&config, preset_for(preset)?);
    let key = state.store.key(&provider.id);
    tokio::time::timeout(SOON, list_models(&state.client, &provider, &key)).await.ok()?.ok()
}

/// Everything on this computer that can be had without a key. Second: which of the programs that run models answer.
pub async fn catalogue(state: &AppState, caller: &Caller) -> (Vec<Item>, Value) {
    let config = state.store.config();
    let (ollama, lmstudio, machine) = tokio::join!(there(state, OLLAMA), there(state, LMSTUDIO), tokio::task::spawn_blocking(machine::look));
    let machine = machine.unwrap_or_default();
    let item = |preset: &'static str, engine, model: &str, name: &str, services: Vec<String>| {
        let on = on(&config, preset, model);
        let usable = on.as_ref().is_some_and(|m| caller.allows_model(m)) && services.iter().any(|s| caller.allows_service(s));
        Item { id: format!("{preset}/{model}"), object: "model", name: name.into(), services, engine, model: on, usable, ..Default::default() }
    };
    let mut all = vec![];
    for engine in speech::ENGINES {
        let Some(preset) = preset_for(engine) else { continue };
        let model = speech::models(engine).remove(0);
        let size = speech::size(engine);
        all.push(Item {
            about: preset.description.into(), languages: speech::languages(engine), size, fit: "fits", installed: config.providers.iter().any(|p| p.preset == engine),
            ..item(preset.id, "hub", &model.id, preset.name, model.services)
        });
    }
    let mine = |preset: &'static str, engine, list: &Option<Vec<crate::upstream::OfferedModel>>| -> Vec<Item> {
        list.iter().flatten().map(|m| Item { installed: true, fit: "", ..item(preset, engine, &m.id, &m.id, m.services.clone()) }).collect()
    };
    let here = mine(OLLAMA, "ollama", &ollama);
    for (name, size, services, about) in FROM_OLLAMA.iter().filter(|(name, ..)| !here.iter().any(|i| same_name(OLLAMA, &i.name, name))) {
        let size = size * 1_000_000;
        all.push(Item { about: (*about).into(), size, fit: fit_of(size, &machine), ..item(OLLAMA, "ollama", name, name, services.split(' ').map(String::from).collect()) });
    }
    all.extend(here);
    all.extend(mine(LMSTUDIO, "lmstudio", &lmstudio));
    let folder = state.comfy.get().and_then(|c| c.models_folder());
    for offer in comfy_get::offers(None, folder.as_deref(), &machine) {
        let services = vec![if offer.video { "video" } else { "images" }.to_string()];
        let made = item(comfy::PRESET, "comfyui", &offer.model, &offer.name, services);
        all.push(Item { id: format!("{}/{}", comfy::PRESET, offer.id), about: offer.good_for, size: offer.size, fit: offer.fit, installed: offer.missing == 0 || made.model.is_some(), ..made });
    }
    let engines = json!({
        "ollama": {"answers": ollama.is_some(), "any_name": true}, "lmstudio": {"answers": lmstudio.is_some(), "any_name": true},
        "comfyui": {"answers": folder.is_some(), "any_name": false}, "hub": {"answers": true, "any_name": false},
    });
    (all, engines)
}

/// ?service=tts&language=bg&search=small&installed=false
async fn models(State(state): State<Shared>, Extension(caller): Extension<Caller>, Query(q): Query<HashMap<String, String>>) -> Response {
    let (mut all, engines) = catalogue(&state, &caller).await;
    let text = |name: &str| q.get(name).map(|v| v.trim().to_lowercase()).filter(|v| !v.is_empty());
    if let Some(service) = text("service") {
        let service = ability_named(&service).map_or(service.clone(), String::from);
        all.retain(|i| i.services.contains(&service));
    }
    if let Some(language) = text("language").map(|l| crate::language::short(&l)) {
        all.retain(|i| i.languages.as_ref().is_none_or(|l| l.contains(&language)));
    }
    if let Some(words) = text("search") {
        all.retain(|i| words.split_whitespace().all(|w| format!("{} {} {}", i.id, i.name, i.about).to_lowercase().contains(w)));
    }
    if let Some(installed) = text("installed") {
        all.retain(|i| i.installed == (installed == "true"));
    }
    let by_itself = caller.app().is_none_or(|a| a.may_get);
    Json(json!({"object": "list", "data": all, "engines": engines, "may_download": by_itself})).into_response()
}

/// ?search=qwen&service=chat&order=newest&next=…: models of Hugging Face for Ollama and LM Studio.
async fn find(State(state): State<Shared>, Query(q): Query<HashMap<String, String>>) -> Response {
    let text = |name: &str| q.get(name).map(|v| v.trim().to_string()).unwrap_or_default();
    let service = text("service");
    let wanted = crate::gguf::Wanted { words: text("search"), service: ability_named(&service).map_or(service.clone(), String::from), newest: text("order") == "newest", fits: text("fits") == "true", next: text("next") };
    let machine = tokio::task::spawn_blocking(machine::look).await.unwrap_or_default();
    match crate::gguf::search(&state.client, &wanted, &machine).await {
        Ok(page) => Json(json!({"object": "list", "data": page.found, "next": page.next})).into_response(),
        Err(why) => error_answer(&UpstreamError::new(502, why, "not_found_out", "api_error")),
    }
}

/// Models with scores: what they know and how freely they answer.
async fn rated(State(state): State<Shared>) -> Response {
    let machine = tokio::task::spawn_blocking(machine::look).await.unwrap_or_default();
    match crate::rated::view(&state.client, crate::rated::beside(state.store.path()), crate::rated::LIST, false, &machine).await {
        Ok(view) => Json(json!({"object": "list", "data": view.models, "read_at": view.at, "source": view.source, "source_page": view.source_page, "scores_page": view.scores_page})).into_response(),
        Err(why) => error_answer(&UpstreamError::new(502, why, "not_found_out", "api_error")),
    }
}

/// The LoRAs for pictures.
async fn loras(State(state): State<Shared>) -> Response {
    let config = state.store.config();
    let mut all = match (state.comfy.get(), comfy::mine(&config)) {
        (Some(comfy), Some(provider)) => comfy.loras(provider).await,
        _ => vec![],
    };
    all.retain(|l| !l.helper);
    Json(json!({"object": "list", "data": all})).into_response()
}

/// ?id=…: the small picture of one, for a list to choose from.
async fn lora_picture(State(state): State<Shared>, Query(q): Query<HashMap<String, String>>) -> Response {
    let config = state.store.config();
    let raw = match (state.comfy.get(), comfy::mine(&config), q.get("id")) {
        (Some(comfy), Some(provider), Some(id)) => comfy.lora_picture(provider, id).await,
        _ => None,
    };
    match raw {
        Some(raw) => ([("content-type", if raw.starts_with(b"\x89PNG") { "image/png" } else if raw.starts_with(b"RIFF") { "image/webp" } else { "image/jpeg" })], raw).into_response(),
        None => error_answer(&UpstreamError::new(404, "There is no picture for this LoRA.", "picture_not_found", "invalid_request_error")),
    }
}

/// ?service=video&task=image-to-video&search=upscale: whole workflows that come with ComfyUI. Each is had by its id, as a model is.
async fn workflows(State(state): State<Shared>, Query(q): Query<HashMap<String, String>>) -> Response {
    let mut all = match state.comfy.get() {
        Some(comfy) => comfy.ready_ones().await,
        None => vec![],
    };
    if let Some(service) = q.get("service") {
        all.retain(|r| r.video == (service == "video"));
    }
    if let Some(task) = q.get("task") {
        all.retain(|r| r.task == task);
    }
    let words = q.get("search").map(|w| w.to_lowercase()).unwrap_or_default();
    all.retain(|r| { let text = format!("{} {} {}", r.name, r.about, r.tags.join(" ")).to_lowercase(); words.split_whitespace().all(|w| text.contains(w)) });
    let config = state.store.config();
    let data: Vec<Value> = all.into_iter().map(|r| {
        let mut one = json!(r);
        one["id"] = json!(format!("{}/{READY}{}", comfy::PRESET, r.id));
        one["model"] = json!(on(&config, comfy::PRESET, &format!("workflow/{}", r.name)));
        one["service"] = json!(if r.video { "video" } else { "images" });
        one
    }).collect();
    Json(json!({"object": "list", "data": data})).into_response()
}

async fn workflow_picture(State(state): State<Shared>, Query(q): Query<HashMap<String, String>>) -> Response {
    let id = q.get("id").map(|id| id.trim_start_matches("comfyui/").trim_start_matches(READY).to_string()).unwrap_or_default();
    let raw = match state.comfy.get() {
        Some(comfy) => comfy.ready_picture(id).await,
        None => None,
    };
    match raw {
        Some(raw) => ([("content-type", "image/webp")], raw).into_response(),
        None => error_answer(&UpstreamError::new(404, "There is no picture for this workflow.", "picture_not_found", "invalid_request_error")),
    }
}

/// Before the name of a workflow that comes with ComfyUI.
pub const READY: &str = "ready/";

/// What can be set for a picture or a video with this model.
pub async fn takes(state: &AppState, provider: &Provider, model: &str) -> Result<crate::takes::Takes, String> {
    let services = provider.model_services(model).unwrap_or_default();
    let film = services.iter().any(|s| *s == "video");
    if !film && !services.iter().any(|s| *s == "images") {
        return Err(format!("\"{model}\" makes no pictures and no videos."));
    }
    let takes = if provider.adapter() == "comfyui" {
        let comfy = state.comfy.get().ok_or("ComfyUI is used only while Omni AI Hub is open.")?;
        comfy.takes(provider, model, film).await.ok_or_else(|| format!("{} cannot tell about \"{model}\" now.", provider.name))?
    } else {
        let takes = crate::takes::online(model, film);
        // It makes one at a time, and changes pictures in a way of its own.
        if provider.preset == "venice" { crate::takes::Takes { n: 1, from_picture: false, ..takes } } else { takes }
    };
    Ok(crate::takes::Takes { model: format!("{}/{model}", provider.id), ..takes })
}

/// ?model=image: so that a program shows only what the model takes.
async fn options(State(state): State<Shared>, Extension(caller): Extension<Caller>, Query(q): Query<HashMap<String, String>>) -> Response {
    let asked = json!({"model": q.get("model").map_or("image", String::as_str)}).to_string();
    let (provider, model, ..) = match named(&state, &caller, asked.as_bytes()) {
        Ok(found) => found,
        Err(error) => return error_answer(&error),
    };
    match takes(&state, &provider, &model).await {
        Ok(takes) => Json(takes).into_response(),
        Err(why) => error_answer(&UpstreamError::new(400, why, "no_options", "invalid_request_error")),
    }
}

/// What a program wants to have, checked: nothing is asked of the user that cannot be done.
#[derive(Debug, Clone, PartialEq)]
pub struct Wish {
    pub preset: &'static str,
    /// For ComfyUI the set.
    pub model: String,
    pub name: String,
    pub about: String,
    pub warning: String,
    pub size: u64,
    pub installed: bool,
    /// Of an engine that downloads its voices one by one.
    pub voice: String,
    /// As in downloads.rs.
    pub key: String,
}

fn no_engine(preset: &str) -> UpstreamError {
    let (name, page) = if preset == OLLAMA { ("Ollama", "https://ollama.com/download") } else { ("LM Studio", "https://lmstudio.ai/download") };
    UpstreamError::new(503, format!("{name} does not answer on this computer. Start it, or get it from {page}, and try again."), "engine_not_running", "api_error")
}

pub enum Found {
    /// On already, with its full name.
    Here(String),
    ToGet(Wish),
}
use Found::*;

pub async fn wish(state: &AppState, asked: &str, language: &str, voice: &str) -> Result<Found, UpstreamError> {
    let wrong = |message: String, code| bad_request(message, code);
    let unknown = || bad_request(format!("There is no model \"{asked}\" to get. GET /v1/hub/models lists them."), "unknown_model");
    let Some((engine, name)) = split_model(asked) else { return Err(unknown()) };
    let config = state.store.config();
    // Also by the name the provider has here.
    let engine = config.provider(engine).map_or(engine, |p| p.preset.as_str()).to_string();
    let machine = || async { tokio::task::spawn_blocking(machine::look).await.unwrap_or_default() };
    let too_big = |name: &str| wrong(format!("{name} is too big for this computer."), "too_big");
    match engine.as_str() {
        e if speech::ENGINES.contains(&e) => {
            let preset = preset_for(e).expect("each engine has one");
            let voices = state.speech.get().map_or_else(|| speech::voices(e), |s| s.voices(e, None));
            let speaks = speech::languages(e);
            if !language.is_empty() && speaks.as_ref().is_some_and(|l| !l.contains(&crate::language::short(language))) {
                return Err(wrong(format!("{} does not know \"{language}\". GET /v1/hub/models?language={language} lists those that do.", preset.name), "unknown_language"));
            }
            let voice = match voice {
                "" if !language.is_empty() => crate::remembered::first(&voices, language).unwrap_or_default(),
                "" => String::new(),
                named if voices.iter().any(|v| v["id"] == named) => named.to_string(),
                named => return Err(wrong(format!("There is no voice \"{named}\" here."), "invalid_voice")),
            };
            let model = speech::models(e).remove(0).id;
            let there = on(&config, e, &model);
            let voice = speech::file_of(e, &voice, language);
            let has_voice = voice.is_empty() || state.speech.get().is_some_and(|s| s.has(preset.id, &voice));
            if let Some(there) = there.clone().filter(|_| has_voice) {
                return Ok(Here(there));
            }
            let name = if voice.is_empty() || !speech::SPARES.contains(&e) { preset.name.to_string() } else { format!("{}, voice {voice}", preset.name) };
            Ok(ToGet(Wish { preset: preset.id, model, name, about: preset.description.into(), warning: preset.warning.into(), size: if there.is_some() { 0 } else { speech::size(e) }, installed: false, voice, key: format!("speech/{e}") }))
        }
        comfy::PRESET if name.starts_with(READY) => {
            let id = &name[READY.len()..];
            let Some(comfy) = state.comfy.get() else { return Err(unknown()) };
            let Some(ready) = comfy.ready_ones().await.into_iter().find(|r| r.id == id) else { return Err(unknown()) };
            if let Some(there) = on(&config, comfy::PRESET, &format!("workflow/{}", ready.name)) {
                return Ok(Here(there));
            }
            if ready.fit == "too_big" {
                return Err(too_big(&ready.name));
            }
            Ok(ToGet(Wish { preset: comfy::PRESET, model: name.into(), key: format!("comfy/{}", crate::comfy_ready::key_of(&ready.name)), name: ready.name, about: ready.about, warning: String::new(), size: ready.missing, installed: ready.missing == 0, voice: String::new() }))
        }
        comfy::PRESET => {
            let Some(pack) = PACKS.iter().find(|p| p.id == name || crate::comfy_recipes::id_of(&p.files[0].name) == name) else { return Err(unknown()) };
            if let Some(there) = on(&config, comfy::PRESET, &crate::comfy_recipes::id_of(&pack.files[0].name)) {
                return Ok(Here(there));
            }
            let machine = machine().await;
            if comfy_get::fit(pack, &machine) == "too_big" {
                return Err(too_big(&pack.name));
            }
            let folder = state.comfy.get().and_then(|c| c.models_folder());
            let size = comfy_get::offers(None, folder.as_deref(), &machine).into_iter().find(|o| o.id == pack.id).map_or(0, |o| o.missing);
            Ok(ToGet(Wish { preset: comfy::PRESET, model: pack.id.clone(), name: pack.name.clone(), about: pack.good_for.clone(), warning: String::new(), size, installed: size == 0, voice: String::new(), key: format!("comfy/{}", pack.id) }))
        }
        "ollama" | OLLAMA | "lmstudio" | LMSTUDIO => {
            let preset = if engine.starts_with("ollama") { OLLAMA } else { LMSTUDIO };
            let Some(whole) = whole_name(name) else { return Err(unknown()) };
            let model = if preset == OLLAMA { whole.clone() } else { name.to_string() };
            if let Some(there) = on(&config, preset, &model) {
                return Ok(Here(there));
            }
            let Some(list) = there(state, preset).await else { return Err(no_engine(preset)) };
            let mut wish = Wish { preset, name: model.clone(), about: String::new(), warning: String::new(), size: 0, installed: false, voice: String::new(), key: format!("{preset}/{model}"), model };
            if let Some(m) = list.iter().find(|m| same_name(preset, &m.id, &wish.model)) {
                (wish.model, wish.installed) = (m.id.clone(), true);
                return Ok(ToGet(wish));
            }
            let known = FROM_OLLAMA.iter().find(|(name, ..)| preset == OLLAMA && same_name(OLLAMA, name, &wish.model));
            wish.about = known.map_or(String::new(), |(.., about)| (*about).into());
            if preset == OLLAMA || whole.starts_with(FACE) {
                match size_there(&state.client, LIBRARY, &whole).await {
                    Some(0) => return Err(unknown()),
                    size => wish.size = size.unwrap_or(0),
                }
            }
            if fit_of(wish.size, &machine().await) == "too_big" {
                return Err(too_big(&wish.name));
            }
            if known.is_none() {
                wish.warning = "It is not one of those we have looked at. Allow it only if you know it.".into();
            }
            Ok(ToGet(wish))
        }
        _ => Err(unknown()),
    }
}

/// Bytes in Ollama's library. Some(0): there is no such model; None: it is somewhere else, or it does not answer.
async fn size_there(client: &reqwest::Client, library: &str, name: &str) -> Option<u64> {
    if name.starts_with(FACE) {
        return size_on_hugging_face(client, name).await;
    }
    let (path, tag) = name.rsplit_once(':')?;
    let path = match path.split('/').count() {
        1 => format!("library/{path}"),
        2 => path.to_string(),
        _ => return None,
    };
    let answer = client.get(format!("{library}/{path}/manifests/{tag}")).header("accept", "application/vnd.docker.distribution.manifest.v2+json").timeout(Duration::from_secs(8)).send().await.ok()?;
    if answer.status() == 404 {
        return Some(0);
    }
    let said: Value = answer.error_for_status().ok()?.json().await.ok()?;
    Some(said["layers"].as_array()?.iter().filter_map(|l| l["size"].as_u64()).sum()).filter(|n| *n > 0)
}

/// The same for "hf.co/owner/name:Q4_K_M": Hugging Face answers Ollama as its library does.
pub async fn size_on_hugging_face(client: &reqwest::Client, name: &str) -> Option<u64> {
    let (path, tag) = name.strip_prefix(FACE)?.rsplit_once(':')?;
    if path.split('/').count() != 2 {
        return Some(0);
    }
    let answer = client.get(format!("https://huggingface.co/v2/{path}/manifests/{tag}")).header("accept", "application/vnd.docker.distribution.manifest.v2+json").timeout(Duration::from_secs(8)).send().await.ok()?;
    // 400: no such size, or it is in parts, which Ollama cannot read. 401: private, or its maker asks for something first.
    if [400, 401, 403, 404].contains(&answer.status().as_u16()) {
        return Some(0);
    }
    let said: Value = answer.error_for_status().ok()?.json().await.ok()?;
    Some(said["layers"].as_array()?.iter().filter_map(|l| l["size"].as_u64()).sum()).filter(|n| *n > 0)
}

fn beginning<'a>(name: &str, key: String, from: &'a str, size: u64, cancel: Option<Arc<AtomicBool>>) -> What<'a> {
    What { name: name.into(), key, kind: "model", from, folder: None, size, cancel }
}

/// Ollama downloads it itself, and goes on where it stopped the last time.
pub async fn pull(client: &reqwest::Client, history: &History, root: &str, name: &str, size: u64) -> Result<(), String> {
    let cancel = Arc::new(AtomicBool::new(false));
    let get = history.begin(beginning(name, format!("{OLLAMA}/{name}"), if name.starts_with(FACE) { "https://huggingface.co" } else { "https://ollama.com" }, size, Some(cancel.clone())));
    let work = async {
        let gone = |_| "Ollama stopped answering.".to_string();
        let answer = client.post(format!("{root}/api/pull")).json(&json!({"model": name})).send().await.map_err(gone)?;
        let mut stream = answer.bytes_stream();
        let (mut rest, mut parts) = (Vec::new(), HashMap::<String, (u64, u64)>::new());
        while let Some(chunk) = stream.next().await {
            rest.extend_from_slice(&chunk.map_err(gone)?);
            while let Some(end) = rest.iter().position(|b| *b == b'\n') {
                let line: Vec<u8> = rest.drain(..=end).collect();
                if let Some(done) = pulled(&line, &mut parts)? {
                    return if done { Ok(()) } else { Err("Ollama could not get it.".into()) };
                }
                get.size(parts.values().map(|p| p.1).sum::<u64>().max(size));
                get.seen(parts.values().map(|p| p.0).sum());
            }
        }
        match pulled(&rest, &mut parts)? {
            Some(true) => Ok(()),
            _ => Err("Ollama ended before it was ready.".to_string()),
        }
    };
    // Hanging up is how Ollama is told to stop.
    let result = tokio::select! {
        result = work => result,
        _ = crate::engine::cancelled(&cancel) => Err(STOPPED.to_string()),
    };
    get.end(&result);
    result
}

/// One line of what Ollama says. Some(true): it is ready.
fn pulled(line: &[u8], parts: &mut HashMap<String, (u64, u64)>) -> Result<Option<bool>, String> {
    let Ok(said) = serde_json::from_slice::<Value>(line) else { return Ok(None) };
    if let Some(problem) = said["error"].as_str() {
        return Err(format!("Ollama: {problem}"));
    }
    if let (Some(digest), Some(total)) = (said["digest"].as_str(), said["total"].as_u64()) {
        parts.insert(digest.into(), (said["completed"].as_u64().unwrap_or(0), total));
    }
    Ok((said["status"] == "success").then_some(true))
}

/// It takes the address of a model on Hugging Face, and the size on its own.
fn lmstudio_wish(name: &str) -> Value {
    match name.strip_prefix(FACE).map(|rest| rest.rsplit_once(':').unwrap_or((rest, "latest"))) {
        Some((path, "latest")) => json!({"model": format!("https://huggingface.co/{path}")}),
        Some((path, tag)) => json!({"model": format!("https://huggingface.co/{path}"), "quantization": tag}),
        None => json!({"model": name}),
    }
}

/// LM Studio downloads it itself. It cannot be told to stop from outside.
pub async fn fetch_lmstudio(client: &reqwest::Client, history: &History, root: &str, key: &str, name: &str) -> Result<(), String> {
    let get = history.begin(beginning(name, format!("{LMSTUDIO}/{name}"), "https://lmstudio.ai", 0, None));
    let ask = |request: reqwest::RequestBuilder| async {
        let request = if key.is_empty() { request } else { request.bearer_auth(key) };
        let answer = request.timeout(Duration::from_secs(30)).send().await.map_err(|_| "LM Studio stopped answering.".to_string())?;
        let good = answer.status().is_success();
        let said: Value = answer.json().await.unwrap_or_default();
        if good { Ok(said) } else { Err(format!("LM Studio: {}", said["error"]["message"].as_str().or(said["error"].as_str()).unwrap_or("it could not get this model"))) }
    };
    let work = async {
        let mut said = ask(client.post(format!("{root}/api/v1/models/download")).json(&lmstudio_wish(name))).await?;
        let job = said["job_id"].as_str().unwrap_or("").to_string();
        loop {
            get.size(said["total_size_bytes"].as_u64().unwrap_or(0));
            get.seen(said["downloaded_bytes"].as_u64().unwrap_or(0));
            match said["status"].as_str().unwrap_or("") {
                "completed" | "already_downloaded" => return Ok(()),
                "downloading" | "paused" if !job.is_empty() => {}
                _ => return Err("LM Studio could not get it.".to_string()),
            }
            tokio::time::sleep(Duration::from_secs(1)).await;
            said = ask(client.get(format!("{root}/api/v1/models/download/status/{job}"))).await?;
        }
    };
    let result = work.await;
    get.end(&result);
    result
}

/// How far the download of `key` is now.
pub fn progress(state: &AppState, key: &str) -> Option<Value> {
    let entry = state.tools.get()?.history.list().into_iter().find(|e| e.key == key && e.state == "now")?;
    Some(json!({"done": entry.done, "size": entry.size, "waiting": entry.waiting, "note": entry.note, "can_stop": entry.can_stop}))
}

/// Stops the download of `key`, if it goes on.
pub fn stop(state: &AppState, key: &str) {
    if let Some(history) = state.tools.get().map(|t| &t.history) {
        history.list().iter().filter(|e| e.key == key && e.state == "now").for_each(|e| history.stop(e.id));
    }
}

/// Turns on a model its provider has now.
/// `before`: what LM Studio had until the download; it gives a file from Hugging Face a name of its own.
pub fn entry(offered: Vec<crate::upstream::OfferedModel>, before: &[String], preset: &str, name: &str) -> Option<ModelEntry> {
    let last = |id: &str| {
        let id = id.rsplit('/').next().unwrap_or("").to_lowercase();
        if name.starts_with(FACE) { id.split([':', '@']).next().unwrap_or("").trim_end_matches("-gguf").to_string() } else { id }
    };
    if preset == LMSTUDIO && name.starts_with(FACE) {
        let mut new = offered.iter().filter(|m| !before.contains(&m.id));
        if let (Some(only), None) = (new.next(), new.next()) {
            return Some(ModelEntry { id: only.id.clone(), services: if only.services.is_empty() { vec!["chat".into()] } else { only.services.clone() }, ..Default::default() });
        }
    }
    // LM Studio lists "google/gemma-4" by a name of its own.
    let at = offered.iter().position(|m| same_name(preset, &m.id, name)).or_else(|| offered.iter().position(|m| preset == LMSTUDIO && last(&m.id) == last(name)))?;
    offered.into_iter().nth(at).map(|m| ModelEntry { id: m.id, services: if m.services.is_empty() { vec!["chat".into()] } else { m.services }, ..Default::default() })
}

/// A name that can be a part of another one.
fn plain(model: &str) -> String {
    model.chars().map(|c| if c.is_ascii_alphanumeric() || ".-_".contains(c) { c.to_ascii_lowercase() } else { '-' }).collect()
}

/// The name to ask for so that the model reads this many tokens. The same one when its engine has no such name (room.rs loads LM Studio's).
pub async fn sized(state: &AppState, target: &Target, tokens: Option<u64>) -> String {
    let (model, root) = (target.model.clone(), root_of(&target.provider).to_string());
    let Some(tokens) = tokens.filter(|n| *n > 0) else { return model };
    if target.provider.preset != OLLAMA {
        return model;
    }
    // Ollama's documented way: the OpenAI-compatible address takes no size.
    let name = format!("{SIZED}{}:{tokens}", plain(&model));
    let mut made = state.sized.lock().await;
    // Each computer has entries of its own.
    let there = format!("{root} {name}");
    if made.contains(&there) {
        return name;
    }
    let ask = state.client.post(format!("{root}/api/create")).json(&json!({"model": name, "from": model, "parameters": {"num_ctx": tokens}, "stream": false}));
    match ask.timeout(Duration::from_secs(20)).send().await {
        Ok(answer) if answer.status().is_success() => {
            made.insert(there);
            name
        }
        _ => {
            crate::warn!("Ollama did not set the context of {model}: its usual one is used");
            model
        }
    }
}

/// Takes the Hub's own entries out of Ollama; they are made again when needed. While they are there, a model
/// that is removed in Ollama would keep its place on the disk.
pub async fn tidy(state: &AppState) {
    let mut made = state.sized.lock().await;
    for provider in state.store.config().providers.iter().filter(|p| p.preset == OLLAMA) {
        let root = root_of(provider);
        let list = async { state.client.get(format!("{root}/api/tags")).timeout(SOON).send().await.ok()?.json::<Value>().await.ok() };
        let list = list.await.unwrap_or_default();
        for name in list["models"].as_array().into_iter().flatten().filter_map(|m| m["name"].as_str()).filter(|n| n.starts_with(SIZED)) {
            let _ = state.client.delete(format!("{root}/api/delete")).json(&json!({"model": name})).timeout(SOON).send().await;
        }
    }
    made.clear();
}

/// What is in memory now, and who fills the graphics card.
pub async fn status(state: &AppState) -> Result<graphics::Status, String> {
    use graphics::{in_lmstudio, in_ollama, title};
    let config = state.store.config();
    let (comfy, tools) = (config.comfy_folder.clone(), state.tools.get().map(|t| t.dir().to_path_buf()).unwrap_or_default());
    let client = &state.client;
    let at = |preset: &str| room::address(state, preset);
    let (ollama, lmstudio) = (at("ollama"), at("lmstudio"));
    let (status, ollama, lmstudio) = tokio::join!(
        tokio::task::spawn_blocking(move || graphics::look(&comfy, &tools)),
        async { if let Some((root, _)) = &ollama { in_ollama(client, root).await } else { vec![] } },
        async { if let Some((root, key)) = &lmstudio { in_lmstudio(client, root, key).await } else { vec![] } },
    );
    // Our own entries by the name of the model they are.
    let ollama = ollama.into_iter().map(|mut l| {
        let named = config.providers.iter().filter(|p| room::engine_here(&config, p).is_some()).flat_map(|p| p.models.iter().filter(|m| is(&l, p, &m.id))).next().map(|m| m.id.clone());
        l.name = named.filter(|_| l.id.starts_with(SIZED)).unwrap_or(l.name);
        l
    });
    let mut status = status.map_err(|e| e.to_string())?.with(ollama.chain(lmstudio).collect());
    // ComfyUI does not tell which models it holds, only its program is seen.
    let held = status.held_by("comfyui");
    if held > 0 {
        status.loaded.push(Loaded { engine: "comfyui", name: "Models for pictures and videos".into(), program: title("comfyui").into(), held, ..Default::default() });
    }
    let voices = state.speech.get().map(|s| s.up()).unwrap_or_default();
    let on_card = voices.iter().filter(|(_, _, device, _)| device != "cpu").count();
    for (id, name, device, pids) in voices {
        let held = match status.held_in(&pids) {
            _ if device == "cpu" => 0,
            // Which one takes how much is not known: only the sum of all.
            0 if on_card == 1 => status.held_by("speech"),
            held => held,
        };
        let ram = graphics::ram_of(&pids);
        let about = if device == "cpu" { "on the processor" } else { "on the graphics card" };
        status.loaded.push(Loaded { engine: "speech", id: id.into(), name: name.into(), program: "Voice and hearing".into(), about: about.into(), held, ram });
    }
    Ok(status)
}

/// What is in memory where this one runs.
async fn beside(state: &AppState, provider: &Provider) -> Vec<Loaded> {
    if room::engine_of(&provider.preset).is_some() && room::engine_here(&state.store.config(), provider).is_none() {
        return room::loaded_in(state, provider).await;
    }
    if let Some(comfy) = state.comfy.get().filter(|c| provider.preset == comfy::PRESET && !c.is_mine(provider)) {
        // It does not tell what it holds.
        return if comfy.ready(provider).await.is_ok() { vec![Loaded { engine: "comfyui", about: "on another computer".into(), ..Default::default() }] } else { vec![] };
    }
    status(state).await.unwrap_or_default().loaded
}

/// Is this loaded one the model of the setup?
fn is(loaded: &Loaded, provider: &Provider, model: &str) -> bool {
    match loaded.engine {
        "speech" => loaded.id == provider.preset,
        "comfyui" => provider.preset == comfy::PRESET,
        "ollama" => provider.preset == OLLAMA && (same_name(OLLAMA, &loaded.id, model) || loaded.id.strip_prefix(SIZED).and_then(|n| n.rsplit_once(':')).is_some_and(|(n, _)| n == plain(model))),
        "lmstudio" => provider.preset == LMSTUDIO && (loaded.id == model || loaded.id.split(':').next() == Some(model)),
        _ => false,
    }
}

async fn loaded(State(state): State<Shared>, Extension(caller): Extension<Caller>) -> Response {
    let status = match status(&state).await {
        Ok(status) => status,
        Err(why) => return error_answer(&UpstreamError::new(500, why, "not_known", "api_error")),
    };
    let config = state.store.config();
    let name = |l: &Loaded| config.providers.iter().filter(|p| room::engine_of(&p.preset).is_none() || room::engine_here(&config, p).is_some()).find_map(|p| p.models.iter().find(|m| is(l, p, &m.id)).map(|m| format!("{}/{}", p.id, m.id))).filter(|m| l.engine != "comfyui" && caller.allows_model(m));
    let list: Vec<Value> = status.loaded.iter().map(|l| json!({"model": name(l), "name": l.name, "program": l.program, "about": l.about, "card_bytes": l.held, "ram_bytes": l.ram})).collect();
    // The other programs of the user are nobody's business.
    Json(json!({"object": "list", "data": list, "card": status.card})).into_response()
}

/// A model of this computer that is on and that this program may use; a word means the one in use for it.
fn named(state: &AppState, caller: &Caller, raw: &[u8]) -> Result<(Provider, String, String, Option<u64>), UpstreamError> {
    let body = parse_object(raw)?;
    let asked = body.get("model").and_then(Value::as_str).unwrap_or("").trim();
    let config = state.store.config();
    let missing = || UpstreamError::new(404, format!("There is no model \"{asked}\" on. GET /v1/models lists them."), "model_not_found", "invalid_request_error");
    let word = ability_named(asked);
    let full = match word {
        Some(ability) => caller.chosen(&config, ability).first().cloned().ok_or_else(missing)?,
        None => asked.to_string(),
    };
    let (provider, model) = split_model(&full).and_then(|(p, m)| Some((config.provider(p)?, m))).ok_or_else(missing)?;
    let services = provider.model_services(model).ok_or_else(missing)?;
    let ability = word.map(String::from).or_else(|| services.first().cloned()).unwrap_or_default();
    if !caller.allows_model(&full) || !caller.allows_service(&ability) {
        return Err(UpstreamError::new(403, format!("{} may not use this. Change it in Omni AI Hub, Connections.", caller.name), "not_allowed", "permission_error"));
    }
    if !provider.is_local() || provider.preset == "edge" {
        return Err(bad_request(format!("{} is online: there is nothing to load.", provider.name), "not_local"));
    }
    let context = body.get("context_length").and_then(Value::as_u64).or_else(|| crate::remembered::shown(caller.app(), &ability).get("context_length").and_then(Value::as_u64));
    if context.is_some_and(|n| !(512..=2_000_000).contains(&n)) {
        return Err(bad_request("context_length is a number of tokens, from 512 to 2000000.", "invalid_request"));
    }
    Ok((provider.clone(), model.to_string(), ability, context))
}

/// Answers when it is in memory.
async fn load(State(state): State<Shared>, Extension(caller): Extension<Caller>, raw: Bytes) -> Response {
    let (provider, model, ability, context) = match named(&state, &caller, &raw) {
        Ok(found) => found,
        Err(error) => return error_answer(&error),
    };
    let full = format!("{}/{model}", provider.id);
    room::choose_sized(state.clone(), ability, full.clone(), context).await;
    match beside(&state, &provider).await.iter().find(|l| is(l, &provider, &model)) {
        Some(l) => Json(json!({"model": full, "loaded": true, "about": l.about, "card_bytes": l.held, "ram_bytes": l.ram})).into_response(),
        None => error_answer(&UpstreamError::new(502, format!("{} did not load it.", provider.name), "not_loaded", "api_error")),
    }
}

/// The next question loads it again. Not while it is answering somebody.
async fn unload(State(state): State<Shared>, Extension(caller): Extension<Caller>, raw: Bytes) -> Response {
    let (provider, model, ..) = match named(&state, &caller, &raw) {
        Ok(found) => found,
        Err(error) => return error_answer(&error),
    };
    let full = format!("{}/{model}", provider.id);
    let busy = || error_answer(&UpstreamError::new(409, "It is answering somebody now. Try again in a moment.", "busy", "api_error"));
    if state.room.answers(&full) || provider.preset == comfy::PRESET && state.comfy.get().is_some_and(|c| c.is_working()) {
        return busy();
    }
    for l in beside(&state, &provider).await.iter().filter(|l| is(l, &provider, &model)) {
        let done = match l.engine {
            "speech" => {
                if let Some(speech) = state.speech.get() {
                    speech.unload(&provider.preset).await;
                }
                Ok(())
            }
            "comfyui" => {
                if let Some(comfy) = state.comfy.get() {
                    comfy.free(&provider).await;
                }
                Ok(())
            }
            engine => room::let_go(&state, &provider, engine, &l.id).await,
        };
        if let Err(why) = done {
            return error_answer(&UpstreamError::new(502, why, "not_unloaded", "api_error"));
        }
    }
    Json(json!({"model": full, "loaded": false})).into_response()
}

/// What this program has asked for and is not ready yet. The work of others is nobody's business.
async fn tasks(State(state): State<Shared>, Extension(caller): Extension<Caller>) -> Response {
    let list: Vec<Value> = state.doings.list().iter().filter(|d| d.state == "now" && !d.kind.is_empty() && d.app == caller.id)
        .map(|d| json!({"id": d.id, "kind": d.kind, "model": d.model, "state": if d.waits { "waiting" } else { "running" }, "started_at": d.at / 1000, "seconds": d.took_ms / 1000, "progress": d.progress})).collect();
    Json(json!({"object": "list", "data": list})).into_response()
}

async fn stop_task(State(state): State<Shared>, Extension(caller): Extension<Caller>, axum::extract::Path(id): axum::extract::Path<u64>) -> Response {
    if state.doings.stop(id, Some(&caller.id)) {
        return Json(json!({"id": id, "stopped": true})).into_response();
    }
    error_answer(&UpstreamError::new(404, "There is no such task of yours, or it is over.", "task_not_found", "invalid_request_error"))
}

pub fn routes() -> Router<Shared> {
    Router::new().route("/v1/hub/tasks", get(tasks)).route("/v1/hub/tasks/{id}", axum::routing::delete(stop_task)).route("/v1/hub/loras", get(loras)).route("/v1/hub/loras/picture", get(lora_picture)).route("/v1/hub/models/options", get(options)).route("/v1/hub/workflows", get(workflows)).route("/v1/hub/workflows/picture", get(workflow_picture)).route("/v1/hub/models", get(models)).route("/v1/hub/models/find", get(find)).route("/v1/hub/models/rated", get(rated)).route("/v1/hub/loaded", get(loaded)).route("/v1/hub/load", post(load)).route("/v1/hub/unload", post(unload))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_model_of_hugging_face_goes_to_lm_studio_by_its_address_and_is_found_by_its_new_name() {
        assert_eq!(lmstudio_wish("hf.co/some/Nice-4B-GGUF:Q4_K_M"), json!({"model": "https://huggingface.co/some/Nice-4B-GGUF", "quantization": "Q4_K_M"}));
        assert_eq!(lmstudio_wish("openai/gpt-oss-20b"), json!({"model": "openai/gpt-oss-20b"}));
        let list = |ids: &[&str]| ids.iter().map(|id| crate::upstream::OfferedModel { id: id.to_string(), ..Default::default() }).collect::<Vec<_>>();
        let found = |ids: &[&str], before: &[&str]| entry(list(ids), &before.iter().map(|s| s.to_string()).collect::<Vec<_>>(), LMSTUDIO, "hf.co/some/Nice-4B-GGUF:Q4_K_M").map(|m| m.id);
        assert_eq!(found(&["a", "nice-4b-by-some"], &["a"]).as_deref(), Some("nice-4b-by-some"));
        assert_eq!(found(&["a", "some/nice-4b"], &["a", "some/nice-4b"]).as_deref(), Some("some/nice-4b"));
        assert_eq!(found(&["a"], &["a"]), None);
    }

    #[test]
    fn a_model_that_is_here_with_another_precision_is_not_offered_again() {
        let models = ["flux-2-klein-4b-fp8", "z_image_turbo_bf16", "animagine-xl-4.0", "qwen_image_2.1_turbo_int8_convrot"].map(|id| ModelEntry { id: id.into(), services: vec!["images".into()], ..Default::default() });
        let provider = Provider { id: "comfy".into(), preset: comfy::PRESET.into(), models: models.into(), ..Default::default() };
        let config = Config { providers: vec![provider], ..Default::default() };
        let here = |id: &str| ready(&config, &format!("{}/{id}", comfy::PRESET));
        assert_eq!(here("flux2-klein-4b").as_deref(), Some("comfy/flux-2-klein-4b-fp8"));
        assert_eq!(here("z-image-turbo").as_deref(), Some("comfy/z_image_turbo_bf16"));
        assert_eq!((here("sdxl"), here("qwen-image-edit-2511")), (None, None));
    }

    #[test]
    fn the_handbook_names_only_models_that_can_be_had() {
        let book = include_str!("../../ui/src/screens/Handbook.tsx");
        let ids: Vec<&str> = book.split(" get: '").skip(1).filter_map(|rest| rest.split('\'').next()).collect();
        assert!(ids.len() > 20);
        for id in ids {
            let (engine, name) = split_model(id).unwrap();
            let known = match engine {
                OLLAMA => FROM_OLLAMA.iter().any(|(known, ..)| *known == name),
                comfy::PRESET => PACKS.iter().any(|p| p.id == name),
                _ => speech::ENGINES.contains(&engine) && speech::models(engine)[0].id == name,
            };
            assert!(known, "{id}");
        }
    }
}
