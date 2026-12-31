//! Room on the graphics card: one model for each thing. When a program or the user goes on with
//! another chat model, the one before it leaves; those for decisions, pictures and voices stay. When something big needs the
//! card (a picture, a video, a model that does not fit), what nobody uses now leaves, voices and hearing too (speech.rs).

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::config::{Config, Provider};
use crate::info;

use crate::graphics::{self, Loaded};
use crate::machine::MB;
use crate::server::{AppState, Shared};
use crate::routing::Target;
use crate::turns::{Turn, Turns};
use crate::upstream::UpstreamError;

/// An engine lets go of a model by itself after about five minutes: after that it may have to be loaded again.
const SURE: Duration = Duration::from_secs(4 * 60);
/// Until the card says that what was unloaded is gone.
const SETTLE: Duration = Duration::from_millis(1200);
/// Who has spoken or listened so lately is still in a conversation.
const TALKING: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct Model {
    engine: &'static str,
    /// As the setup names it: "ollama-local/gemma4:e4b".
    full: String,
    id: String,
}

#[derive(Default)]
pub struct Room {
    /// Which models the Hub used for each thing and has not unloaded; the newest last.
    used: Mutex<BTreeMap<String, Vec<Model>>>,
    asked: Mutex<HashMap<Model, Instant>>,
    busy: Arc<Mutex<HashMap<Model, u32>>>,
    /// The newest choice for each thing; one that is no longer the newest is not loaded any more.
    chosen: Mutex<BTreeMap<String, String>>,
    loading: tokio::sync::Mutex<()>,
    widening: tokio::sync::Mutex<()>,
    /// Models that only help for a moment now (`borrow`): no other chat model leaves for good because of them.
    helping: Mutex<HashSet<String>>,
    borrowing: Arc<tokio::sync::Mutex<()>>,
    /// The card is ComfyUI's while it makes something (`lend`).
    lent: Mutex<Lending>,
    /// Held while those that left for ComfyUI come back: a question waits for that instead of loading one twice.
    coming: Arc<tokio::sync::Mutex<()>>,
    /// The chat models, one after another.
    turns: Arc<Turns>,
}

/// How many pictures and videos are being made, who left for them, and who did what when the first began.
#[derive(Default)]
struct Lending {
    making: u32,
    moved: Vec<Moved>,
    /// The voices and the hearing that left.
    voices: Vec<&'static str>,
    used: BTreeMap<String, Vec<Model>>,
}

/// While it lives its model is answering and is not unloaded.
pub struct Busy(Arc<Mutex<HashMap<Model, u32>>>, Model, #[allow(dead_code)] Option<Turn>);

impl Busy {
    /// The next words wait for the program to read them.
    pub fn unread(&self, yes: bool) {
        if let Some(turn) = &self.2 {
            turn.unread(yes);
        }
    }
}

impl Drop for Busy {
    fn drop(&mut self) {
        if let Some(n) = self.0.lock().unwrap().get_mut(&self.1) {
            *n = n.saturating_sub(1);
        }
    }
}

pub fn engine_of(preset: &str) -> Option<&'static str> {
    match preset {
        "ollama-local" => Some("ollama"),
        "lmstudio-local" => Some("lmstudio"),
        _ => None,
    }
}

/// The one whose memory the Hub looks after: the first of its kind on this computer. Another computer has its
/// own card and does that by itself.
fn managed<'a>(config: &'a Config, engine: &str) -> Option<&'a Provider> {
    config.providers.iter().find(|p| engine_of(&p.preset) == Some(engine) && p.is_here())
}

pub fn engine_here(config: &Config, provider: &Provider) -> Option<&'static str> {
    engine_of(&provider.preset).filter(|engine| managed(config, engine).is_some_and(|p| p.id == provider.id))
}

fn place(state: &AppState, provider: &Provider) -> (String, String) {
    (crate::control::root_of(provider).to_string(), state.store.key(&provider.id))
}

/// What this one has in memory, wherever it runs.
pub async fn loaded_in(state: &AppState, provider: &Provider) -> Vec<Loaded> {
    let (root, key) = place(state, provider);
    match engine_of(&provider.preset) {
        Some("ollama") => graphics::in_ollama(&state.client, &root).await,
        Some(_) => graphics::in_lmstudio(&state.client, &root, &key).await,
        None => vec![],
    }
}

/// A model chosen only for seeing or shortening is not a second chat model.
fn role(service: &str, model: &str, uses: &BTreeMap<String, Vec<String>>) -> String {
    let chosen = |what: &str| uses.get(what).is_some_and(|list| list.iter().any(|m| m == model));
    if service != "chat" || chosen("chat") { return service.into(); }
    ["vision", "compact"].into_iter().find(|what| chosen(what)).unwrap_or("chat").into()
}

impl Room {
    /// Is it answering somebody? By its name in the setup.
    pub fn answers(&self, full: &str) -> bool {
        self.busy.lock().unwrap().iter().any(|(m, n)| m.full == full && *n > 0)
    }

    fn busy(&self, model: &Model) -> bool {
        self.busy.lock().unwrap().get(model).is_some_and(|n| *n > 0)
    }

    /// `me` does this now. Gives back who did it before and does nothing else.
    fn enter(&self, role: &str, me: &Model, uses: &BTreeMap<String, Vec<String>>) -> Vec<Model> {
        let mut used = self.used.lock().unwrap();
        let mine = used.entry(role.to_string()).or_default();
        mine.retain(|m| m != me);
        let before = mine.clone();
        mine.push(me.clone());
        // The same one with another size of context would take the room twice.
        before.into_iter().filter(|m| m.full == me.full || !kept(m, role, &used, uses)).collect()
    }

    fn forget(&self, model: &Model) {
        self.used.lock().unwrap().values_mut().for_each(|list| list.retain(|m| m != model));
        self.asked.lock().unwrap().remove(model);
    }
}

/// It is there for something else than `role`: used for it last, or chosen for it.
fn kept(model: &Model, role: &str, used: &BTreeMap<String, Vec<Model>>, uses: &BTreeMap<String, Vec<String>>) -> bool {
    used.iter().any(|(other, list)| other != role && list.last() == Some(model)) || uses.iter().any(|(other, list)| other != role && list.first() == Some(&model.full))
}

/// How many questions an engine answers at the same time with one model: more only wait inside it, where nobody sees them.
fn at_once(engine: &str) -> usize {
    match engine {
        // Its own default, unless the user has set another for the whole computer.
        "ollama" => std::env::var("OLLAMA_NUM_PARALLEL").ok().and_then(|n| n.trim().parse().ok()).filter(|n| *n > 0).unwrap_or(1),
        _ => 4,
    }
}

/// Called before a question goes to `target`: waits for its turn, then makes room. Only a line that is too long fails
/// the question. `id`: what the engine is asked for.
pub async fn make(state: &Shared, target: &Target, service: &str, id: &str, context: Option<u64>) -> Result<Option<Busy>, UpstreamError> {
    let Some(engine) = engine_of(&target.provider.preset) else { return Ok(None) };
    if state.pal() {
        return Ok(None);
    }
    if engine_here(&state.store.config(), &target.provider).is_none() {
        widen(state, &target.provider, id, context, None).await;
        return Ok(None);
    }
    drop(state.room.coming.lock().await);
    // The small ones for decisions and search stay loaded beside the chat model, and wait for nobody.
    let turn = if service == "chat" { Some(state.room.turns.take(&crate::doings::who(), &format!("{engine}/{id}"), at_once(engine)).await?) } else { None };
    // It may have waited long.
    let config = state.store.config();
    let room = &state.room;
    let me = Model { engine, full: target.id(), id: id.into() };
    *room.busy.lock().unwrap().entry(me.clone()).or_default() += 1;
    let busy = Busy(room.busy.clone(), me.clone(), turn);
    if !config.settings.make_room {
        widen(state, &target.provider, id, context, Some(&me)).await;
        return Ok(Some(busy));
    }
    let role = if service == "chat" && room.helping.lock().unwrap().contains(&me.full) { "compact".into() } else { role(service, &me.full, &config.uses) };
    let before = room.enter(&role, &me, &config.uses);
    let sure = room.asked.lock().unwrap().insert(me.clone(), Instant::now()).is_some_and(|at| at.elapsed() < SURE);
    let mut left = false;
    for old in before {
        // It is asked to go at the next question.
        if room.busy(&old) {
            continue;
        }
        left |= unload(state, &old).await;
    }
    if !sure {
        if left {
            tokio::time::sleep(SETTLE).await;
        }
        fit(state, &me, &role).await;
    }
    widen(state, &target.provider, id, context, Some(&me)).await;
    Ok(Some(busy))
}

/// LM Studio takes the size of the context when it loads a model: one that reads too little is loaded again.
async fn widen(state: &Shared, provider: &Provider, id: &str, context: Option<u64>, me: Option<&Model>) {
    let (Some(tokens), Some("lmstudio")) = (context, engine_of(&provider.preset)) else { return };
    let (root, key) = place(state, provider);
    let _one = state.room.widening.lock().await;
    let sizes = graphics::sizes_in_lmstudio(&state.client, &root, &key, id).await;
    // Somebody else's answer is not cut for it.
    let others = me.is_some_and(|me| state.room.busy.lock().unwrap().get(me).is_some_and(|n| *n > 1));
    if sizes.iter().any(|(_, size)| *size >= tokens) || (others && !sizes.is_empty()) {
        return;
    }
    let step = state.doings.begin("", format!("Loading {id} into LM Studio, to read {tokens} tokens"));
    for (instance, _) in &sizes {
        let _ = graphics::unload_lmstudio(&state.client, &root, &key, instance).await;
    }
    step.end(graphics::load_lmstudio(&state.client, &root, &key, id, Some(tokens)).await);
}

/// Unloads one by the name its engine has for it.
pub async fn let_go(state: &AppState, provider: &Provider, engine: &str, id: &str) -> Result<(), String> {
    let (root, key) = place(state, provider);
    match engine {
        "ollama" => graphics::unload_ollama(&state.client, &root, id).await?,
        _ => graphics::unload_lmstudio(&state.client, &root, &key, id).await?,
    }
    if engine_here(&state.store.config(), provider).is_none() {
        return Ok(());
    }
    // The next question looks again whether there is room.
    state.room.used.lock().unwrap().values_mut().for_each(|list| list.retain(|m| m.engine != engine || m.id != id));
    state.room.asked.lock().unwrap().retain(|m, _| m.engine != engine || m.id != id);
    Ok(())
}

pub fn address(state: &AppState, engine: &str) -> Option<(String, String)> {
    let provider = managed(&state.store.config(), engine).cloned()?;
    Some(place(state, &provider))
}

fn provider_of<'a>(config: &'a Config, full: &str) -> Option<&'a Provider> {
    config.provider(full.split_once('/')?.0).filter(|p| p.is_here())
}

/// Is it answering, or making something?
pub fn at_work(state: &Shared, full: &str) -> bool {
    let config = state.store.config();
    let draws = provider_of(&config, full).is_some_and(|p| p.preset == crate::comfy::PRESET);
    state.room.answers(full) || draws && state.comfy.get().is_some_and(|c| c.is_working())
}

/// No program needs it any more: it leaves the memory of this computer, but never while it is at work.
/// `beside`: another model of the same provider is needed.
pub async fn release(state: &Shared, full: &str, beside: bool) {
    drop(state.room.coming.lock().await);
    let config = state.store.config();
    let Some(provider) = provider_of(&config, full) else { return };
    if engine_here(&config, provider).is_some() {
        // Who turned this off looks after the models alone.
        if !config.settings.make_room {
            return;
        }
        // It may have left for a picture: then it does not come back after it.
        state.room.lent.lock().unwrap().moved.retain(|m| m.0.full != full);
        let known: HashSet<Model> = state.room.used.lock().unwrap().values().flatten().filter(|m| m.full == full).cloned().collect();
        for old in known {
            if !state.room.busy(&old) {
                unload(state, &old).await;
            }
        }
    } else if beside {
        // ComfyUI and a voice are one program for all their models.
    } else if provider.preset == crate::comfy::PRESET {
        if let Some(comfy) = state.comfy.get() {
            comfy.not_needed().await;
        }
    } else if let Some(speech) = state.speech.get() {
        state.room.lent.lock().unwrap().voices.retain(|v| *v != provider.preset);
        speech.leave(&provider.preset);
    }
}

/// A quiet conversation goes on: Ollama counts its minutes again.
pub async fn stay(state: &Shared, full: &str) {
    let known: HashSet<Model> = state.room.used.lock().unwrap().values().flatten().filter(|m| m.full == full && m.engine == "ollama").cloned().collect();
    // While the card is lent to ComfyUI it is not loaded, and comes back by itself.
    if !state.store.config().settings.make_room || state.room.lent.lock().unwrap().making > 0 {
        return;
    }
    for model in known {
        if let Some((root, _)) = address(state, "ollama") {
            graphics::load_ollama(&state.client, &root, &model.id).await;
        }
    }
}

/// A conversation begins: what it needs is loaded before the first word.
pub async fn warm(state: Shared, kind: String, full: String, context: Option<u64>) {
    let config = state.store.config();
    let Some(provider) = provider_of(&config, &full) else { return };
    // The first question comes in its turn, after the picture.
    if state.pal() || state.comfy.get().is_some_and(|c| c.is_working()) {
        return;
    }
    if kind == "chat" {
        if engine_here(&config, provider).is_some() {
            choose_sized(state.clone(), kind, full, context).await;
        }
    } else if let Some(speech) = state.speech.get() {
        speech.warm(&provider.preset).await;
    }
}

async fn unload(state: &Shared, old: &Model) -> bool {
    let Some((root, key)) = address(state, old.engine) else { return false };
    let step = state.doings.begin("", format!("Unloading {} from {}", old.id, graphics::title(old.engine)));
    let done = match old.engine {
        "ollama" => graphics::unload_ollama(&state.client, &root, &old.id).await,
        _ => graphics::unload_lmstudio(&state.client, &root, &key, &old.id).await,
    };
    // One that is gone already is refused too: either way it is not looked after any more.
    state.room.forget(old);
    if done.is_ok() {
        info!("{} leaves the memory", old.full);
    }
    let good = done.is_ok();
    step.end(good);
    good
}

/// What a model of this size on the disk takes on the card, about.
fn need(size: u64) -> u64 {
    size + size / 5 + 512 * MB
}

/// It is in memory when this ends, if it can be.
async fn load(state: &Shared, me: &Model, root: &str, key: &str) -> bool {
    let step = state.doings.begin("", format!("Loading {} into {}", me.id, graphics::title(me.engine)));
    let good = match me.engine {
        "ollama" => graphics::load_ollama(&state.client, root, &me.id).await,
        _ => graphics::load_lmstudio(&state.client, root, key, &me.id, None).await,
    };
    step.end(good);
    good
}

/// Still too little room: models nobody chose for anything leave, then what ComfyUI keeps ready.
async fn fit(state: &Shared, me: &Model, role: &str) {
    let Some((root, key)) = address(state, me.engine) else { return };
    let (loaded, size) = match me.engine {
        "ollama" => (graphics::in_ollama(&state.client, &root).await, graphics::size_in_ollama(&state.client, &root, &me.id).await),
        _ => (graphics::in_lmstudio(&state.client, &root, &key).await, graphics::size_in_lmstudio(&state.client, &root, &key, &me.id).await),
    };
    if loaded.iter().any(|m| m.id == me.id) {
        return;
    }
    if let Some(size) = size {
        clear(state, me, role, &loaded, size).await;
    }
    // LM Studio loads at the question by itself, and then also lets go of it by itself.
    if me.engine != "lmstudio" {
        load(state, me, &root, &key).await;
    }
}

async fn clear(state: &Shared, me: &Model, role: &str, loaded: &[Loaded], size: u64) {
    if enough(size).await {
        return;
    }
    let config = state.store.config();
    let prefix = me.full.trim_end_matches(me.id.as_str()).to_string();
    let model = |m: &Loaded| Model { engine: m.engine, full: format!("{prefix}{}", m.id), id: m.id.clone() };
    let used = state.room.used.lock().unwrap().clone();
    for old in loaded.iter().map(model).filter(|m| !kept(m, role, &used, &config.uses) && !state.room.busy(m)) {
        if unload(state, &old).await {
            tokio::time::sleep(SETTLE).await;
            if enough(size).await {
                return;
            }
        }
    }
    if let (Some(comfy), Some(provider)) = (state.comfy.get().filter(|c| !c.is_working()), crate::comfy::mine(&config)) {
        let step = state.doings.begin("", "Unloading the models of ComfyUI".into());
        comfy.free(provider).await;
        tokio::time::sleep(SETTLE).await;
        step.end(true);
    }
    // They are small and start in some seconds, so they are the last to go.
    if !enough(size).await && !voices_leave(state, TALKING).is_empty() {
        tokio::time::sleep(SETTLE).await;
    }
}

/// Voices and hearing nobody has asked for so long leave the card.
fn voices_leave(state: &Shared, idle: Duration) -> Vec<&'static str> {
    let left = state.speech.get().map(|s| s.leave_card(idle)).unwrap_or_default();
    for engine in &left {
        state.doings.begin("", format!("Unloading {}", crate::presets::preset_for(engine).map_or(*engine, |p| p.name))).end(true);
    }
    left
}

/// One that left for a moment, how much it read, and what it was used for.
struct Moved(Model, Option<u64>, Vec<String>);

/// While it lives a model helps with something short. After that those that had to leave for it come back, also
/// when the work failed or nobody waits for it any more.
pub struct Borrowed {
    state: Shared,
    me: Model,
    moved: Vec<Moved>,
    /// Who did what when it began.
    used: BTreeMap<String, Vec<Model>>,
    one: Option<tokio::sync::OwnedMutexGuard<()>>,
}

impl Drop for Borrowed {
    fn drop(&mut self) {
        self.state.room.helping.lock().unwrap().remove(&self.me.full);
        let moved = std::mem::take(&mut self.moved);
        if moved.is_empty() {
            return;
        }
        let (state, me, used, one) = (self.state.clone(), self.me.clone(), std::mem::take(&mut self.used), self.one.take());
        tokio::spawn(async move {
            let _one = one;
            // Somebody has gone on with another model meanwhile: the room is theirs.
            if others_came(&state.room.used.lock().unwrap(), &used) {
                return;
            }
            if !state.room.busy(&me) && unload(&state, &me).await {
                tokio::time::sleep(SETTLE).await;
            }
            bring_back(&state, moved).await;
        });
    }
}

/// Loads again what left for a moment, unless a question has loaded it meanwhile. What nobody needs makes room for it.
async fn bring_back(state: &Shared, moved: Vec<Moved>) {
    for Moved(model, context, roles) in moved {
        let Some((root, key)) = address(state, model.engine) else { continue };
        let (loaded, size) = match model.engine {
            "ollama" => (graphics::in_ollama(&state.client, &root).await, graphics::size_in_ollama(&state.client, &root, &model.id).await),
            _ => (graphics::in_lmstudio(&state.client, &root, &key).await, graphics::size_in_lmstudio(&state.client, &root, &key, &model.id).await),
        };
        let good = loaded.iter().any(|l| l.id == model.id) || {
            if let Some(size) = size {
                clear(state, &model, roles.first().map_or("chat", String::as_str), &loaded, size).await;
            }
            if model.engine == "lmstudio" {
                let step = state.doings.begin("", format!("Loading {} into LM Studio again", model.id));
                let good = graphics::load_lmstudio(&state.client, &root, &key, &model.id, context).await;
                step.end(good);
                good
            } else {
                load(state, &model, &root, &key).await
            }
        };
        if good {
            let mut now = state.room.used.lock().unwrap();
            for role in roles {
                let list = now.entry(role).or_default();
                if !list.contains(&model) {
                    list.push(model.clone());
                }
            }
        }
    }
}

/// What the engines here have on the card now, and the provider of each.
async fn on_the_card(state: &Shared, config: &Config) -> Vec<(Loaded, String)> {
    let mut loaded = vec![];
    for p in config.providers.iter().filter(|p| engine_here(config, p).is_some()) {
        loaded.extend(loaded_in(state, p).await.into_iter().map(|l| (l, p.id.clone())));
    }
    loaded
}

/// How one that is loaded comes back later: its name, how much it read, and what it was used for.
fn to_move(old: Loaded, provider: &str, used: &BTreeMap<String, Vec<Model>>) -> Moved {
    // A second instance in LM Studio is called "name:2".
    let id = if old.engine == "lmstudio" { old.id.split_once(':').map_or(old.id.as_str(), |(name, _)| name).to_string() } else { old.id };
    let same = |m: &&Model| m.engine == old.engine && m.id == id;
    let roles = used.iter().filter(|(_, list)| list.iter().any(|m| same(&m))).map(|(role, _)| role.clone()).collect();
    // The entry with another size of context is known by the plain name.
    let model = used.values().flatten().find(same).cloned().unwrap_or_else(|| Model { engine: old.engine, full: format!("{provider}/{id}"), id: id.clone() });
    Moved(model, old.about.split(' ').find_map(|word| word.parse().ok()), roles)
}

/// While it lives ComfyUI has the graphics card for itself. When the last one ends, those that left come back at once,
/// also when nothing was made or nobody waits for it any more.
pub struct Lent(Shared);

impl Drop for Lent {
    fn drop(&mut self) {
        let (moved, voices, used) = {
            let mut lent = self.0.room.lent.lock().unwrap();
            lent.making -= 1;
            if lent.making > 0 {
                return;
            }
            if let Some(speech) = self.0.speech.get() {
                speech.making(false);
            }
            (std::mem::take(&mut lent.moved), std::mem::take(&mut lent.voices), std::mem::take(&mut lent.used))
        };
        if moved.is_empty() && voices.is_empty() {
            return;
        }
        // Taken here, so that the next question already finds it taken.
        let (state, coming) = (self.0.clone(), self.0.room.coming.clone().try_lock_owned().ok());
        tokio::spawn(async move {
            let _coming = match coming {
                Some(lock) => lock,
                None => state.room.coming.clone().lock_owned().await,
            };
            let taken = others_came(&state.room.used.lock().unwrap(), &used);
            let again = state.room.lent.lock().unwrap().making > 0;
            if again {
                // Another picture has begun already: they come back after it.
                let mut lent = state.room.lent.lock().unwrap();
                lent.moved.extend(moved);
                lent.voices.extend(voices);
                return;
            }
            if !taken {
                bring_back(&state, moved).await;
            }
            // Only where there is still room for them; else they come when somebody asks.
            if let Some(speech) = state.speech.get() {
                for engine in voices {
                    speech.wake(engine).await;
                }
            }
        });
    }
}

/// `provider` (ComfyUI) is about to make something: what Ollama and LM Studio have on the card leaves, except one that is
/// answering, and so do the voices and the hearing that are silent now. None: it draws on another computer, or the user does not want it.
pub async fn lend(state: &Shared, provider: &Provider) -> Option<Lent> {
    let config = state.store.config();
    if state.pal() || !config.settings.make_room || !provider.is_here() {
        return None;
    }
    // What is still coming back from something else has to be there first, or it would come in the middle.
    let _one = state.room.borrowing.lock().await;
    let _coming = state.room.coming.lock().await;
    let used = state.room.used.lock().unwrap().clone();
    {
        let mut lent = state.room.lent.lock().unwrap();
        lent.making += 1;
        if lent.making == 1 {
            lent.used = used.clone();
        }
        if let Some(speech) = state.speech.get() {
            speech.making(true);
        }
    }
    let mine = Lent(state.clone());
    let voices = voices_leave(state, Duration::ZERO);
    let mut left = !voices.is_empty();
    state.room.lent.lock().unwrap().voices.extend(voices);
    for (old, provider) in on_the_card(state, &config).await.into_iter().filter(|(l, _)| l.held > 0) {
        let moved = to_move(old, &provider, &used);
        let model = moved.0.clone();
        if state.room.busy(&model) {
            continue;
        }
        {
            let mut lent = state.room.lent.lock().unwrap();
            if !lent.moved.iter().any(|m| m.0 == model) {
                lent.moved.push(moved);
            }
        }
        left |= unload(state, &model).await;
    }
    if left {
        tokio::time::sleep(SETTLE).await;
    }
    Some(mine)
}

fn others_came(now: &BTreeMap<String, Vec<Model>>, before: &BTreeMap<String, Vec<Model>>) -> bool {
    now.iter().any(|(role, list)| role != "compact" && list.iter().any(|m| !before.get(role).is_some_and(|b| b.contains(m))))
}

/// Makes room for a model that helps for a moment. Nothing leaves when it is loaded already or fits beside the
/// others, and never one that is answering. None: it is not on this computer.
pub async fn borrow(state: &Shared, full: &str) -> Option<Borrowed> {
    let config = state.store.config();
    let provider = config.providers.iter().find(|p| full.starts_with(&format!("{}/", p.id)))?;
    let engine = engine_here(&config, provider)?;
    let me = Model { engine, full: full.into(), id: full[provider.id.len() + 1..].into() };
    let mut mine = Borrowed { state: state.clone(), me: me.clone(), moved: vec![], used: BTreeMap::new(), one: None };
    state.room.helping.lock().unwrap().insert(full.into());
    if !config.settings.make_room {
        return Some(mine);
    }
    // One after another: what comes back must not meet the next one.
    mine.one = Some(state.room.borrowing.clone().lock_owned().await);
    // Not while another model answers somebody. Its own questions take their turns after this.
    let _turn = state.room.turns.take(&crate::doings::who(), &format!("{engine}/{}", me.id), at_once(engine)).await.ok()?;
    mine.used = state.room.used.lock().unwrap().clone();
    let mut loaded = on_the_card(state, &config).await;
    if loaded.iter().any(|(l, _)| l.engine == engine && l.id == me.id) {
        return Some(mine);
    }
    let (root, key) = address(state, engine)?;
    let size = match engine {
        "ollama" => graphics::size_in_ollama(&state.client, &root, &me.id).await,
        _ => graphics::size_in_lmstudio(&state.client, &root, &key, &me.id).await,
    };
    let Some(size) = size else { return Some(mine) };
    // The biggest first, so that as few as possible leave.
    loaded.sort_by_key(|(l, _)| std::cmp::Reverse(l.held));
    for (old, provider) in loaded.into_iter().filter(|(l, _)| l.held > 0) {
        if enough(size).await {
            break;
        }
        let moved = to_move(old, &provider, &mine.used);
        if state.room.busy(&moved.0) {
            continue;
        }
        if unload(state, &moved.0).await {
            mine.moved.push(moved);
            tokio::time::sleep(SETTLE).await;
        }
    }
    Some(mine)
}

/// Somebody chose this model for `ability`: it is loaded now, not at the first question.
pub async fn choose(state: Shared, ability: String, full: String) {
    choose_sized(state, ability, full, None).await
}

pub async fn choose_sized(state: Shared, ability: String, full: String, context: Option<u64>) {
    let config = state.store.config();
    let Some(provider) = config.providers.iter().find(|p| full.starts_with(&format!("{}/", p.id))).cloned() else { return };
    if state.pal() {
        return;
    }
    let model = full[provider.id.len() + 1..].to_string();
    state.room.chosen.lock().unwrap().insert(ability.clone(), full.clone());
    let _one = state.room.loading.lock().await;
    if state.room.chosen.lock().unwrap().get(&ability) != Some(&full) {
        return;
    }
    let step = |state: &Shared| state.doings.begin("", format!("Loading {model} into {}", provider.name));
    match provider.preset.as_str() {
        "ollama-local" | "lmstudio-local" => {
            let service = if ability == "vision" { "chat" } else { ability.as_str() };
            let target = Target { key: state.store.key(&provider.id), model: model.clone(), provider: provider.clone() };
            let model = crate::control::sized(&state, &target, context).await;
            let Ok(_busy) = make(&state, &target, service, &model, context).await else { return };
            let (Some(engine), (root, key)) = (engine_of(&provider.preset), place(&state, &provider)) else { return };
            // Ollama has it already, unless room is not made here.
            if !loaded_in(&state, &provider).await.iter().any(|m| m.id == model) {
                load(&state, &Model { engine, full, id: model }, &root, &key).await;
            }
        }
        crate::comfy::PRESET if ability == "images" => {
            let Some(comfy) = state.comfy.get().filter(|c| !c.is_working() && !model.starts_with(crate::comfy::OWN) && !model.contains("edit")) else { return };
            let step = step(&state);
            // One that only changes pictures needs one, so it is loaded at the first question.
            // ComfyUI loads a model only to make something: one step of a small picture nobody keeps.
            let wish = crate::comfy_recipes::Wish { prompt: "grey".into(), width: 256, height: 256, steps: Some(1), ..Default::default() };
            step.end(comfy.make(&provider, &model, wish, &[]).await.is_ok());
        }
        // Piper is there in a second, and another voice of it may not be downloaded yet.
        engine @ ("pocket" | "kokoro" | "supertonic" | "moss" | "kitten" | "whisper" | "parakeet" | "cohere-nano") => {
            let Some(speech) = state.speech.get() else { return };
            if config.settings.make_room {
                let hearing = crate::speech::HEARING;
                for old in speech.up().into_iter().filter(|(id, ..)| *id != engine && hearing.contains(id) == hearing.contains(&engine)) {
                    let step = state.doings.begin("", format!("Unloading {}", old.1));
                    speech.unload(old.0).await;
                    step.end(true);
                }
            }
            let step = step(&state);
            step.end(speech.check(engine).await.is_ok());
        }
        _ => {}
    }
}

/// What is free on the card. None: it does not tell.
pub async fn free() -> Option<u64> {
    tokio::task::spawn_blocking(|| crate::machine::look().cards.into_iter().find_map(|c| c.free)).await.ok().flatten()
}

/// True also when the card does not tell: then nothing is thrown out on a guess.
async fn enough(size: u64) -> bool {
    free().await.is_none_or(|free| free >= need(size))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn model(id: &str) -> Model {
        Model { engine: "ollama", full: format!("ollama-local/{id}"), id: id.into() }
    }

    fn uses(list: &[(&str, &str)]) -> BTreeMap<String, Vec<String>> {
        list.iter().map(|(what, id)| (what.to_string(), vec![format!("ollama-local/{id}")])).collect()
    }

    #[test]
    fn the_chat_model_before_leaves_and_the_one_for_decisions_stays() {
        let (room, none) = (Room::default(), uses(&[]));
        assert!(room.enter("chat", &model("a"), &none).is_empty());
        assert!(room.enter("decision", &model("small"), &none).is_empty());
        assert!(room.enter("chat", &model("a"), &none).is_empty());
        assert_eq!(room.enter("chat", &model("b"), &none), [model("a")]);
        // It could not leave then (it was answering): it is named again.
        assert_eq!(room.enter("chat", &model("b"), &none), [model("a")]);
        room.forget(&model("a"));
        assert!(room.enter("chat", &model("b"), &none).is_empty());
    }

    #[test]
    fn a_model_that_is_needed_for_something_else_stays() {
        let room = Room::default();
        room.enter("chat", &model("a"), &uses(&[]));
        room.enter("decision", &model("a"), &uses(&[]));
        assert!(room.enter("chat", &model("b"), &uses(&[])).is_empty(), "it was used last for decisions");
        let room = Room::default();
        let chosen = uses(&[("chat", "a"), ("vision", "a")]);
        room.enter("chat", &model("a"), &chosen);
        assert!(room.enter("chat", &model("b"), &chosen).is_empty(), "it is chosen for seeing");
    }

    #[test]
    fn one_chosen_only_for_seeing_is_not_a_second_chat_model() {
        let chosen = uses(&[("chat", "a"), ("vision", "eyes")]);
        assert_eq!(role("chat", "ollama-local/eyes", &chosen), "vision");
        assert_eq!(role("chat", "ollama-local/a", &chosen), "chat");
        assert_eq!(role("chat", "ollama-local/other", &chosen), "chat");
        assert_eq!(role("decision", "ollama-local/eyes", &chosen), "decision");
    }

    #[test]
    fn those_that_left_for_a_moment_come_back_unless_somebody_went_on_with_another() {
        let list = |role: &str, id: &str| BTreeMap::from([(role.to_string(), vec![model(id)])]);
        assert!(!others_came(&BTreeMap::new(), &list("chat", "a")));
        assert!(!others_came(&list("compact", "small"), &list("chat", "a")));
        assert!(!others_came(&list("chat", "a"), &list("chat", "a")), "asked again meanwhile");
        assert!(others_came(&list("chat", "b"), &list("chat", "a")));
    }

    #[test]
    fn a_model_that_answers_is_busy_until_the_end() {
        let room = Room::default();
        *room.busy.lock().unwrap().entry(model("a")).or_default() += 1;
        let busy = Busy(room.busy.clone(), model("a"), None);
        assert!(room.busy(&model("a")));
        drop(busy);
        assert!(!room.busy(&model("a")));
    }
}
