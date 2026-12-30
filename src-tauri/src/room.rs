//! Room on the graphics card: one model for each thing. When a program or the user goes on with
//! another chat model, the one before it leaves; those for decisions, pictures and voices stay.

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::info;

use crate::graphics::{self, Loaded};
use crate::machine::MB;
use crate::server::Shared;
use crate::routing::Target;

/// An engine lets go of a model by itself after about five minutes: after that it may have to be loaded again.
const SURE: Duration = Duration::from_secs(4 * 60);
/// Until the card says that what was unloaded is gone.
const SETTLE: Duration = Duration::from_millis(1200);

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
}

/// While it lives its model is answering and is not unloaded.
pub struct Busy(Arc<Mutex<HashMap<Model, u32>>>, Model);

impl Drop for Busy {
    fn drop(&mut self) {
        if let Some(n) = self.0.lock().unwrap().get_mut(&self.1) {
            *n = n.saturating_sub(1);
        }
    }
}

fn engine_of(preset: &str) -> Option<&'static str> {
    match preset {
        "ollama-local" => Some("ollama"),
        "lmstudio-local" => Some("lmstudio"),
        _ => None,
    }
}

/// A model chosen only for seeing is not a second chat model.
fn role(service: &str, model: &str, uses: &BTreeMap<String, Vec<String>>) -> String {
    let chosen = |what: &str| uses.get(what).is_some_and(|list| list.iter().any(|m| m == model));
    if service == "chat" && !chosen("chat") && chosen("vision") { "vision".into() } else { service.into() }
}

impl Room {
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
        before.into_iter().filter(|m| !kept(m, role, &used, uses)).collect()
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

/// Called before a question goes to `target`. Nothing in it can fail the question.
pub async fn make(state: &Shared, target: &Target, service: &str) -> Option<Busy> {
    let engine = engine_of(&target.provider.preset)?;
    let config = state.store.config();
    if state.pal() || !config.settings.make_room {
        return None;
    }
    let room = &state.room;
    let me = Model { engine, full: target.id(), id: target.model.clone() };
    *room.busy.lock().unwrap().entry(me.clone()).or_default() += 1;
    let busy = Busy(room.busy.clone(), me.clone());
    let role = role(service, &me.full, &config.uses);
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
    Some(busy)
}

fn address(state: &Shared, engine: &str) -> Option<(String, String)> {
    let provider = state.store.config().providers.iter().find(|p| engine_of(&p.preset) == Some(engine)).cloned()?;
    Some((provider.base_url.trim_end_matches('/').trim_end_matches("/v1").to_string(), state.store.key(&provider.id)))
}

async fn unload(state: &Shared, old: &Model) -> bool {
    let Some((root, key)) = address(state, old.engine) else { return false };
    let done = match old.engine {
        "ollama" => graphics::unload_ollama(&state.client, &root, &old.id).await,
        _ => graphics::unload_lmstudio(&state.client, &root, &key, &old.id).await,
    };
    // One that is gone already is refused too: either way it is not looked after any more.
    state.room.forget(old);
    if done.is_ok() {
        info!("{} leaves the graphics card: another model does its work now", old.full);
    }
    done.is_ok()
}

/// What a model of this size on the disk takes on the card, about.
fn need(size: u64) -> u64 {
    size + size / 5 + 512 * MB
}

/// Still too little room: models nobody chose for anything leave, then what ComfyUI keeps ready.
async fn fit(state: &Shared, me: &Model, role: &str) {
    let Some((root, key)) = address(state, me.engine) else { return };
    let (loaded, size) = match me.engine {
        "ollama" => (graphics::in_ollama(&state.client, &root).await, graphics::size_in_ollama(&state.client, &root, &me.id).await),
        _ => (graphics::in_lmstudio(&state.client, &root, &key).await, graphics::size_in_lmstudio(&state.client, &root, &key, &me.id).await),
    };
    let Some(size) = size else { return };
    if loaded.iter().any(|m| m.id == me.id) || enough(size).await {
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
    let Some(comfy) = state.comfy.get().filter(|c| !c.is_working()) else { return };
    if let Some(provider) = config.providers.iter().find(|p| p.preset == crate::comfy::PRESET) {
        comfy.free(provider).await;
        tokio::time::sleep(SETTLE).await;
    }
}

/// True also when the card does not tell: then nothing is thrown out on a guess.
async fn enough(size: u64) -> bool {
    let free = tokio::task::spawn_blocking(|| crate::machine::look().cards.into_iter().find_map(|c| c.free)).await.ok().flatten();
    free.is_none_or(|free| free >= need(size))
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
    fn a_model_that_answers_is_busy_until_the_end() {
        let room = Room::default();
        *room.busy.lock().unwrap().entry(model("a")).or_default() += 1;
        let busy = Busy(room.busy.clone(), model("a"));
        assert!(room.busy(&model("a")));
        drop(busy);
        assert!(!room.busy(&model("a")));
    }
}
