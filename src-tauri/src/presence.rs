//! Which programs are open now, and what each needs. A program holds one connection while it runs, so the Hub also
//! knows when it crashed, and says when a conversation begins and ends. What no program needs leaves the memory.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use axum::body::{Body, Bytes};
use axum::extract::{Extension, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::Router;
use serde::Serialize;
use serde_json::Value;

use crate::config::{abilities, Config};
use crate::server::{bad_request, error_answer, parse_object, Caller, Shared};
use crate::upstream::UpstreamError;

/// A program that only starts again, or a conversation that goes on at once, finds its models as they were.
const GRACE: Duration = if cfg!(test) { Duration::from_millis(150) } else { Duration::from_secs(20) };
/// A word now and then, so that both sides notice a connection that is dead.
const WORD: Duration = Duration::from_secs(15);
/// Ollama lets go after five quiet minutes, also in the middle of a conversation.
const KEEP: Duration = Duration::from_secs(4 * 60);

/// A single request, outside of what the program said it needs, keeps its model so long.
fn linger(kind: &str) -> Duration {
    Duration::from_secs(if kind == "chat" { 300 } else { 120 })
}

/// Seeing and shortening are done by chat models, and are counted as chat.
fn kind_of(ability: &str) -> &str {
    if matches!(ability, "vision" | "reasoning" | "compact") { "chat" } else { ability }
}

/// These are small and are needed at any moment: they stay while the program is open.
fn is_small(kind: &str) -> bool {
    matches!(kind, "decision" | "embeddings" | "rerank")
}

#[derive(Default)]
struct Program {
    /// How many connections it holds.
    open: u32,
    gone: Option<Instant>,
    /// None: it does not say, so it needs what it uses as long as it is open.
    needs: Option<BTreeSet<String>>,
    /// When it stopped needing each kind.
    ended: HashMap<String, Instant>,
}

impl Program {
    fn says(&self, kind: &str) -> bool {
        self.open > 0 && self.needs.as_ref().is_some_and(|n| n.contains(kind))
    }

    fn needs(&self, kind: &str, at: Instant, lately: Duration) -> bool {
        if self.open == 0 {
            return match self.gone {
                Some(gone) if at <= gone => gone.elapsed() < GRACE,
                _ => at.elapsed() < lately,
            };
        }
        if self.needs.is_none() || is_small(kind) || self.says(kind) {
            return true;
        }
        match self.ended.get(kind) {
            Some(ended) if at <= *ended => ended.elapsed() < GRACE,
            _ => at.elapsed() < linger(kind),
        }
    }
}

#[derive(Default)]
struct Kept {
    programs: HashMap<String, Program>,
    /// "provider/model": who has asked for it and for what, and when last.
    used: HashMap<String, HashMap<(String, String), Instant>>,
    /// When a model of a quiet conversation was last kept in memory.
    held: HashMap<String, Instant>,
}

impl Kept {
    fn wants(&self, by: &HashMap<(String, String), Instant>, lately: Duration) -> bool {
        by.iter().any(|((app, kind), at)| self.programs.get(app).map_or(at.elapsed() < lately, |p| p.needs(kind, *at, lately)))
    }
}

/// A program that is open, as the window shows it.
#[derive(Debug, PartialEq, Serialize)]
pub struct Open {
    pub app: String,
    /// None: it does not say.
    pub needs: Option<Vec<String>>,
}

#[derive(Default)]
pub struct Presence(Mutex<Kept>);

impl Presence {
    pub fn uses(&self, app: &str, model: &str, kind: &str) {
        self.0.lock().unwrap().used.entry(model.into()).or_default().insert((app.into(), kind_of(kind).into()), Instant::now());
    }

    fn comes(&self, app: &str) {
        let mut kept = self.0.lock().unwrap();
        let program = kept.programs.entry(app.into()).or_default();
        program.open += 1;
        program.gone = None;
    }

    fn goes(&self, app: &str) {
        if let Some(program) = self.0.lock().unwrap().programs.get_mut(app) {
            program.open = program.open.saturating_sub(1);
            if program.open == 0 {
                *program = Program { gone: Some(Instant::now()), ..Default::default() };
            }
        }
    }

    /// What it needs from now on. Gives back what is new; None: it holds no connection.
    fn says(&self, app: &str, needs: BTreeSet<String>) -> Option<Vec<String>> {
        let mut kept = self.0.lock().unwrap();
        let program = kept.programs.get_mut(app).filter(|p| p.open > 0)?;
        let before = program.needs.replace(needs.clone()).unwrap_or_default();
        for kind in before.difference(&needs) {
            program.ended.insert(kind.clone(), Instant::now());
        }
        Some(needs.difference(&before).cloned().collect())
    }

    pub fn open(&self) -> Vec<Open> {
        let kept = self.0.lock().unwrap();
        let mut list: Vec<Open> = kept.programs.iter().filter(|(_, p)| p.open > 0).map(|(app, p)| Open { app: app.clone(), needs: p.needs.as_ref().map(|n| n.iter().cloned().collect()) }).collect();
        list.sort_by(|a, b| a.app.cmp(&b.app));
        list
    }

    /// Models of what a program says it needs now: they stay, however quiet it is.
    pub fn held(&self) -> HashSet<String> {
        let kept = self.0.lock().unwrap();
        let by_word = |by: &HashMap<(String, String), Instant>| by.keys().any(|(app, kind)| kept.programs.get(app).is_some_and(|p| p.says(kind)));
        kept.used.iter().filter(|(_, by)| by_word(by)).map(|(model, _)| model.clone()).collect()
    }

    /// Those of a preset, such as "kokoro" or ComfyUI.
    pub fn holds(&self, config: &Config, preset: &str) -> bool {
        self.held().iter().any(|m| m.split_once('/').and_then(|(id, _)| config.provider(id)).is_some_and(|p| p.preset == preset))
    }

    /// What nobody needs. Who never held a connection (a script, the Playground) needs what it has used within `lately`, and a
    /// model only such have used is left to the idle minutes.
    fn free(&self, lately: Duration) -> Vec<String> {
        let kept = self.0.lock().unwrap();
        let mut free: Vec<String> = kept.used.iter()
            .filter(|(_, by)| by.keys().any(|(app, _)| kept.programs.contains_key(app)) && !kept.wants(by, lately))
            .map(|(model, _)| model.clone()).collect();
        free.sort();
        free
    }

    /// Does somebody need another model of the same provider? Those of ComfyUI, and of a voice, leave only together.
    fn beside(&self, model: &str, lately: Duration) -> bool {
        let kept = self.0.lock().unwrap();
        let provider = |m: &str| m.split_once('/').map(|(p, _)| p.to_string());
        kept.used.iter().any(|(other, by)| other != model && provider(other) == provider(model) && kept.wants(by, lately))
    }

    fn forget(&self, model: &str) {
        self.0.lock().unwrap().used.remove(model);
    }

    /// It is still at work: its time counts from now.
    fn works(&self, model: &str) {
        if let Some(by) = self.0.lock().unwrap().used.get_mut(model) {
            by.values_mut().for_each(|at| *at = Instant::now());
        }
    }

    /// Needed, but quiet for so long that Ollama would let go of it.
    fn quiet(&self) -> Vec<String> {
        let needed = self.held();
        let mut kept = self.0.lock().unwrap();
        kept.held.retain(|m, _| needed.contains(m));
        let Kept { used, held, .. } = &mut *kept;
        let quiet = |m: &String| used.get(m).is_some_and(|by| by.values().all(|at| at.elapsed() > KEEP)) && held.get(m).is_none_or(|at| at.elapsed() > KEEP);
        let list: Vec<String> = needed.iter().filter(|m| quiet(m)).cloned().collect();
        held.extend(list.iter().map(|m| (m.clone(), Instant::now())));
        list
    }
}

/// Every few seconds: what nobody needs leaves, and what a quiet conversation needs stays.
pub async fn sweep(state: &Shared) {
    let lately = Duration::from_secs(state.store.config().settings.rest_minutes.max(1) * 60);
    for model in state.presence.free(lately) {
        if crate::room::at_work(state, &model) {
            state.presence.works(&model);
        } else {
            state.presence.forget(&model);
            crate::room::release(state, &model, state.presence.beside(&model, lately)).await;
        }
    }
    for model in state.presence.quiet() {
        crate::room::stay(state, &model).await;
    }
}

pub async fn watch(state: Shared) {
    loop {
        tokio::time::sleep(Duration::from_secs(5)).await;
        sweep(&state).await;
    }
}

/// While it lives the program is here.
struct Held(Shared, String);

impl Drop for Held {
    fn drop(&mut self) {
        self.0.presence.goes(&self.1);
    }
}

fn program(caller: &Caller) -> Result<String, UpstreamError> {
    caller.app().filter(|a| a.program.is_some()).map(|a| a.id.clone())
        .ok_or_else(|| UpstreamError::new(403, "Only a program that connected by itself can say that it is open.", "not_a_program", "permission_error"))
}

async fn hold(State(state): State<Shared>, Extension(caller): Extension<Caller>) -> Response {
    let app = match program(&caller) {
        Ok(app) => app,
        Err(error) => return error_answer(&error),
    };
    state.presence.comes(&app);
    let words = futures_util::stream::unfold((Held(state, app), false), |(held, began)| async move {
        if began {
            tokio::time::sleep(WORD).await;
        }
        Some((Ok::<_, std::convert::Infallible>(Bytes::from_static(b": here\n\n")), (held, true)))
    });
    ([("content-type", "text/event-stream"), ("cache-control", "no-store")], Body::from_stream(words)).into_response()
}

/// The kinds and the certain models a program names.
fn read(raw: &[u8]) -> Result<(BTreeSet<String>, Vec<String>), UpstreamError> {
    let wrong = || bad_request("Say {\"needs\": [\"chat\", \"tts\", \"stt\"]}, with the ids of GET /v1/hub; [] when nothing is needed now.", "invalid_request");
    let body = parse_object(raw)?;
    let words = |v: &Value| v.as_array().and_then(|l| l.iter().map(|w| w.as_str().map(String::from)).collect::<Option<Vec<_>>>());
    let needs = body.get("needs").and_then(words).ok_or_else(wrong)?;
    let known = |word: &String| abilities().find(|(id, name)| word == id || word == name).map(|(id, _)| kind_of(id).to_string());
    let needs = needs.iter().map(known).collect::<Option<_>>().ok_or_else(wrong)?;
    let models = body.get("models").filter(|m| !m.is_null()).map_or(Some(vec![]), words).ok_or_else(wrong)?;
    Ok((needs, models))
}

async fn say(State(state): State<Shared>, Extension(caller): Extension<Caller>, raw: Bytes) -> Response {
    let said = program(&caller).and_then(|app| Ok((app, read(&raw)?)));
    let (app, (needs, models)) = match said {
        Ok(said) => said,
        Err(error) => return error_answer(&error),
    };
    let Some(new) = state.presence.says(&app, needs) else {
        return error_answer(&UpstreamError::new(409, "Open GET /v1/hub/presence first, and hold it.", "not_open", "invalid_request_error"));
    };
    let config = state.store.config();
    for kind in new.iter().filter(|k| matches!(k.as_str(), "chat" | "tts" | "stt") && caller.allows_service(k)) {
        let does = |m: &&String| m.split_once('/').and_then(|(p, m)| config.provider(p)?.model_services(m)).is_some_and(|s| s.iter().any(|s| s == kind));
        let named: Vec<&String> = models.iter().filter(does).collect();
        let first = if named.is_empty() { caller.chosen(&config, kind).first().into_iter().collect() } else { named };
        let context = crate::remembered::shown(caller.app(), kind).get("context_length").and_then(Value::as_u64);
        for model in first.into_iter().filter(|m| caller.allows_model(m)) {
            state.presence.uses(&app, model, kind);
            tokio::spawn(crate::room::warm(state.clone(), kind.clone(), model.clone(), context));
        }
    }
    StatusCode::NO_CONTENT.into_response()
}

pub fn routes() -> Router<Shared> {
    Router::new().route("/v1/hub/presence", get(hold).put(say))
}

#[cfg(test)]
mod tests {
    use super::*;

    const LONG: Duration = Duration::from_secs(600);

    fn needs(list: &[&str]) -> BTreeSet<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    fn after_grace() {
        std::thread::sleep(GRACE + Duration::from_millis(30));
    }

    #[test]
    fn only_what_no_open_program_needs_leaves() {
        let p = Presence::default();
        for app in ["pal", "nixri"] {
            p.comes(app);
            p.uses(app, "ollama/chat", "chat");
        }
        p.uses("pal", "comfyui/klein", "images");
        after_grace();
        assert!(p.free(LONG).is_empty(), "both are open and do not say what they need");
        p.goes("pal");
        assert!(p.free(LONG).is_empty(), "it may only start again");
        after_grace();
        assert_eq!(p.free(LONG), ["comfyui/klein"]);
        p.goes("nixri");
        after_grace();
        assert_eq!(p.free(LONG), ["comfyui/klein", "ollama/chat"], "with the last one everything leaves");
    }

    #[test]
    fn a_conversation_holds_its_models_and_its_end_frees_them() {
        let p = Presence::default();
        assert_eq!(p.says("pal", needs(&["chat"])), None, "it holds no connection");
        p.comes("pal");
        assert_eq!(p.says("pal", needs(&["stt", "tts"])).unwrap(), ["stt", "tts"]);
        p.uses("pal", "whisper/w", "stt");
        p.uses("pal", "kokoro/k", "tts");
        p.uses("pal", "ollama/tev", "decision");
        assert_eq!(p.held(), HashSet::from(["whisper/w".to_string(), "kokoro/k".to_string()]));
        assert!(p.says("pal", needs(&["tts"])).unwrap().is_empty());
        assert!(p.free(LONG).is_empty());
        after_grace();
        assert_eq!(p.free(LONG), ["whisper/w"], "the voice is still needed, and the small one stays while it is open");
        // One word outside of a conversation keeps its model for a while.
        p.says("pal", needs(&[]));
        after_grace();
        p.uses("pal", "kokoro/k", "tts");
        assert_eq!(p.free(LONG), ["whisper/w"]);
    }

    #[test]
    fn one_that_holds_no_connection_keeps_what_it_used_lately() {
        let p = Presence::default();
        p.uses("script", "ollama/chat", "chat");
        p.uses("script", "ollama/own", "chat");
        p.comes("pal");
        p.uses("pal", "ollama/chat", "chat");
        p.goes("pal");
        after_grace();
        assert!(p.free(LONG).is_empty());
        assert_eq!(p.free(Duration::ZERO), ["ollama/chat"], "what only a script used is left to the idle minutes");
    }

    #[test]
    fn another_model_of_the_same_comfyui_keeps_it() {
        let p = Presence::default();
        p.comes("pal");
        p.says("pal", needs(&["images"]));
        p.uses("pal", "comfyui/klein", "images");
        p.says("pal", needs(&[]));
        after_grace();
        p.uses("pal", "comfyui/wan", "video");
        assert_eq!(p.free(LONG), ["comfyui/klein"]);
        assert!(p.beside("comfyui/klein", LONG) && !p.beside("comfyui/wan", LONG));
    }

    #[test]
    fn a_second_connection_of_the_same_program_counts() {
        let p = Presence::default();
        p.comes("pal");
        p.comes("pal");
        p.uses("pal", "a/b", "chat");
        p.goes("pal");
        after_grace();
        assert!(p.free(LONG).is_empty());
        assert_eq!(p.open(), [Open { app: "pal".into(), needs: None }]);
    }
}
