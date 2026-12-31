//! Which provider and model answer a request: one named directly, or those behind a name of the
//! user's own (an alias) or the models chosen for an ability, one after another until one works.
//!
//! A model asked for as "<provider>/<model>" is never swapped for another, but a voice that cannot speak leaves the
//! text to Pocket TTS or Piper: better another voice than none.

use std::collections::HashMap;
use std::future::Future;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use rand::Rng;
use serde::Serialize;

use crate::calls::Call;
use crate::config::{ability_named, Provider};
use crate::server::{AppState, Caller};
use crate::upstream::{Failover, UpstreamError};
use crate::warn;

/// How long a failing model behind an alias is left alone: doubled each time, up to the longest.
const REST: Duration = Duration::from_secs(30);
const LONGEST_REST: Duration = Duration::from_secs(300);

#[derive(Debug, Clone)]
pub struct Target {
    pub provider: Provider,
    pub model: String,
    pub key: String,
}

impl Target {
    pub fn id(&self) -> String {
        format!("{}/{}", self.provider.id, self.model)
    }
}

pub struct Route {
    pub targets: Vec<Target>,
    pub alias: Option<String>,
    /// Asked after all the others, whatever went wrong with them.
    pub last: Option<Target>,
    /// The coding agent's format it was asked in, if any.
    agent: Option<&'static str>,
}

/// What a request needs from a model.
#[derive(Clone, Copy, Default)]
pub struct Need {
    pub service: &'static str,
    /// It carries pictures.
    pub vision: bool,
    /// A coding agent's own format: "responses" or "messages".
    pub agent: Option<&'static str>,
}

/// "deepseek/deepseek-chat" -> ("deepseek", "deepseek-chat"). Only the first slash splits:
/// OpenRouter models have their own ("openrouter/openai/gpt-4o").
pub fn split_model(model: &str) -> Option<(&str, &str)> {
    let (provider, model) = model.split_once('/')?;
    (!provider.is_empty() && !model.is_empty()).then_some((provider, model))
}

fn refuse(status: u16, message: String, code: &'static str) -> UpstreamError {
    let err_type = if status == 403 { "permission_error" } else { "invalid_request_error" };
    UpstreamError::new(status, message, code, err_type)
}

fn answers_agent(provider: &Provider, agent: &str) -> bool {
    provider.preset().is_none_or(|p| p.category != "cloud" || p.agents.contains(&agent))
}

/// A target ready to be asked, or why it cannot be.
fn target(state: &AppState, id: &str, need: Need) -> Result<Target, UpstreamError> {
    let Some((provider_id, model)) = split_model(id) else {
        let message = if id.is_empty() {
            "The request does not say which model to use.".into()
        } else {
            format!("There is no model \"{id}\". Ask for \"<provider>/<model>\", or choose in Omni AI Hub which model answers to this name.")
        };
        return Err(refuse(400, message, "invalid_model"));
    };
    let Some(provider) = state.store.provider(provider_id) else {
        return Err(refuse(404, format!("No provider \"{provider_id}\" is set up."), "provider_not_found"));
    };
    let name = &provider.name;
    match provider.model_services(model) {
        // Saved before 0.3.1 and not migrated yet: every model chats.
        None if provider.models.is_empty() && need.service == "chat" && provider.legacy_all_chat => {}
        None => return Err(refuse(404, format!("{name} has no model \"{model}\" in its list."), "model_not_found")),
        Some(services) if !services.iter().any(|s| s == need.service) => {
            return Err(refuse(404, format!("\"{model}\" is not set up for {} in {name}.", need.service), "model_not_found"))
        }
        Some(_) => {}
    }
    if let Some(agent) = need.agent.filter(|a| !answers_agent(&provider, a)) {
        return Err(refuse(400, format!("{name} does not answer /v1/{agent}. Choose a model of a provider that does."), "unsupported_format"));
    }
    let key = state.store.key(&provider.id);
    if key.is_empty() && !provider.key_optional() {
        return Err(UpstreamError::missing_key(&provider));
    }
    if !key.is_empty() && provider.is_http_remote() && !provider.allow_key_over_http {
        let message = format!("{name} uses plain http to another computer, so its key is not sent. Use https, or allow it in Omni AI Hub.");
        return Err(refuse(403, message, "insecure_key"));
    }
    Ok(Target { model: model.to_string(), key, provider })
}

/// A model asked for without its provider ("gpt-4o"): the one enabled model of exactly this name.
fn only_match(state: &AppState, model: &str) -> Option<String> {
    let config = state.store.config();
    let mut found = config.providers.iter().filter(|p| p.model_services(model).is_some());
    match (found.next(), found.next()) {
        (Some(provider), None) => Some(format!("{}/{model}", provider.id)),
        _ => None,
    }
}

/// The models behind a name that can answer this request, in the order to try them.
fn behind<'a>(state: &AppState, name: &str, models: impl Iterator<Item = (&'a str, u32)>, spread: bool, need: Need) -> Result<Route, UpstreamError> {
    let mut problem = None;
    let mut usable = Vec::new();
    for (model, weight) in models {
        match target(state, model, need) {
            Ok(t) if need.vision && !t.provider.model_services(&t.model).is_some_and(|s| s.iter().any(|s| s == "vision")) => {
                problem = problem.or(Some(refuse(400, format!("No model behind \"{name}\" sees pictures."), "unsupported_input")));
            }
            Ok(t) => usable.push((t, weight)),
            Err(error) => problem = problem.or(Some(error)),
        }
    }
    if usable.is_empty() {
        return Err(problem.unwrap_or_else(|| refuse(404, format!("Nothing is behind \"{name}\"."), "model_not_found")));
    }
    let targets = order(usable, spread, |t| state.health.resting(&t.id()));
    Ok(Route { targets, alias: Some(name.to_string()), last: None, agent: need.agent })
}

pub fn find(state: &AppState, caller: &Caller, model: Option<&str>, need: Need) -> Result<Route, UpstreamError> {
    let asked = model.unwrap_or("").trim();
    let denied = |what: String| Err(refuse(403, format!("{} may not use {what}. Change it in Omni AI Hub, Connections.", caller.name), "not_allowed"));
    if !caller.allows_service(need.service) {
        return denied(format!("{} models", need.service));
    }
    if need.vision && !caller.allows_service("vision") {
        return denied("models with pictures".into());
    }
    let config = state.store.config();
    if let Some(alias) = config.alias(asked) {
        if !caller.allows_model(asked) {
            return denied(format!("\"{asked}\""));
        }
        let models = alias.targets.iter().map(|t| (t.model.as_str(), t.weight));
        return behind(state, asked, models, alias.spread, need);
    }
    let ability = if asked.is_empty() { Some(need.service) } else { ability_named(asked) };
    if let Some(ability) = ability.filter(|_| !state.pal()) {
        let ability = if ability == "chat" && need.vision { "vision" } else { ability };
        let chosen = caller.chosen(&config, ability);
        if chosen.is_empty() {
            let message = format!("No model is chosen for {ability}. Choose one in Omni AI Hub, or name a model in the request.");
            return Err(refuse(404, message, "model_not_found"));
        }
        let allowed: Vec<_> = chosen.iter().filter(|m| caller.allows_model(m)).map(|m| (m.as_str(), 1)).collect();
        if allowed.is_empty() {
            return denied(format!("\"{}\", the model in use for {ability}", chosen[0]));
        }
        return behind(state, ability, allowed.into_iter(), false, need);
    }
    let known = split_model(asked).is_some_and(|(provider, _)| config.provider(provider).is_some());
    let id = if known { asked.to_string() } else { only_match(state, asked).unwrap_or_else(|| asked.to_string()) };
    match target(state, &id, need) {
        Ok(target) if caller.allows_model(&id) => Ok(Route { targets: vec![target], alias: None, last: None, agent: need.agent }),
        Ok(_) => denied(format!("\"{id}\"")),
        Err(error) => {
            if !asked.is_empty() && matches!(error.code, "invalid_model" | "provider_not_found" | "model_not_found") {
                state.asked_unknown(asked, &caller.id);
                // One choice for all: a program that still remembers a model that is gone gets the one in use and its
                // backups. Not for voices, vectors and videos: another model there gives something else.
                let connected = caller.app().is_some_and(|a| a.program.is_some());
                if connected && config.settings.one_choice && matches!(need.service, "chat" | "images" | "stt") {
                    if let Ok(route) = find(state, caller, None, need) {
                        return Ok(route);
                    }
                }
            }
            Err(error)
        }
    }
}

/// Voices: Pocket TTS speaks when the chosen one cannot, and Piper what that does not speak. Only one that is on and
/// has a voice for this language here already: nothing is downloaded for it.
pub fn or_spare(state: &AppState, caller: &Caller, found: Result<Route, UpstreamError>, language: Option<&str>, text: &str) -> Result<Route, UpstreamError> {
    let need = Need { service: "tts", ..Default::default() };
    let Some(speech) = state.speech.get().filter(|_| !state.pal() && caller.allows_service("tts")) else { return found };
    let config = state.store.config();
    let there = |preset: &'static str| {
        let ids = config.providers.iter().filter(|p| p.preset == preset).flat_map(|p| p.models.iter().map(move |m| format!("{}/{}", p.id, m.id)));
        let target = ids.filter(|id| caller.allows_model(id)).find_map(|id| target(state, &id, need).ok())?;
        Some((target, crate::media::spoken_in(&speech.here(preset, None))))
    };
    let spares: Vec<_> = crate::speech::SPARES.into_iter().filter_map(there).collect();
    // Of all they speak together, so that one language is not taken for another.
    let all: Vec<String> = spares.iter().flat_map(|(_, spoken)| spoken.clone()).collect::<std::collections::BTreeSet<_>>().into_iter().collect();
    let Some(spoken) = language.map(crate::language::short).or_else(|| crate::language::one_of(text, &all)) else { return found };
    let Some((spare, _)) = spares.into_iter().find(|(_, speaks)| speaks.contains(&spoken)) else { return found };
    match found {
        Ok(mut route) => {
            if !route.targets.iter().any(|t| t.id() == spare.id()) {
                // The others failed a moment ago: a program is not kept waiting for them with every sentence.
                if caller.app().is_some() && route.targets.iter().all(|t| state.health.resting(&t.id())) {
                    route.targets.insert(0, spare);
                } else {
                    route.last = Some(spare);
                }
            }
            Ok(route)
        }
        Err(error) if matches!(error.code, "invalid_model" | "provider_not_found" | "model_not_found" | "missing_api_key") => {
            Ok(Route { targets: vec![spare], alias: Some("tts".into()), last: None, agent: None })
        }
        Err(error) => Err(error),
    }
}

/// The order to try: as listed, or drawn by weight. Resting ones go last instead of away, so a
/// name still works when all of them failed a moment ago.
fn order(mut targets: Vec<(Target, u32)>, spread: bool, resting: impl Fn(&Target) -> bool) -> Vec<Target> {
    let mut out = Vec::new();
    if spread {
        let mut random = rand::thread_rng();
        while !targets.is_empty() {
            let mut at = random.gen_range(0..targets.iter().map(|(_, w)| (*w).max(1)).sum::<u32>());
            let chosen = targets.iter().position(|(_, w)| {
                let hit = at < (*w).max(1);
                at = at.saturating_sub((*w).max(1));
                hit
            });
            out.push(targets.remove(chosen.unwrap_or(0)).0);
        }
    } else {
        out.extend(targets.into_iter().map(|(t, _)| t));
    }
    out.sort_by_key(|t| resting(t));
    out
}

/// May a request of this kind go on to the next model after this error? What makes one cheap
/// answer may run twice; a picture, a voice or a video is not paid for twice.
pub fn goes_on(failover: Failover, service: &str) -> bool {
    match failover {
        Failover::No => false,
        Failover::Safe => true,
        Failover::MayHaveRun => matches!(service, "chat" | "embeddings" | "rerank" | "decision"),
    }
}

/// Asks one target after another until one answers.
pub async fn try_targets<T, Fut>(state: &AppState, route: &Route, call: &mut Call, ask: impl Fn(Target) -> Fut) -> Result<T, UpstreamError>
where
    Fut: Future<Output = Result<T, UpstreamError>>,
{
    let mut last: Option<UpstreamError> = None;
    let mut over = false;
    for (target, spare) in route.targets.iter().map(|t| (t, false)).chain(route.last.iter().map(|t| (t, true))) {
        if over && !spare {
            continue;
        }
        call.asks(target);
        state.presence.uses(&call.row.app, &target.id(), &call.row.kind);
        let work = ask(target.clone());
        let answer = match call.here() {
            Some(here) => here.run(work).await.unwrap_or_else(|| Err(UpstreamError::stopped())),
            None => work.await,
        };
        match answer {
            Ok(answer) => {
                call.row.error.clear();
                if !call.silent {
                    state.health.worked(&target.id());
                }
                return Ok(answer);
            }
            Err(error) => {
                warn!("{} via {} failed: {}", call.row.kind, target.provider.id, error.code);
                // A server without /v1/messages, or one that cannot count tokens, may chat well.
                let only_the_format = call.silent || (route.agent.is_some() && error.status == 404);
                if error.failover != Failover::No && !only_the_format {
                    state.health.failed(&target.id(), &error);
                }
                let stopped = error.code == crate::upstream::STOPPED;
                over = over || !goes_on(error.failover, &call.row.kind);
                // What is wrong with the chosen one is worth reading, not what is wrong with the spare.
                if stopped || !spare || last.is_none() {
                    last = Some(error);
                }
                if stopped {
                    break;
                }
            }
        }
    }
    let error = last.unwrap_or_else(|| refuse(404, "No model can answer.".into(), "model_not_found"));
    call.failed(&error);
    Err(error)
}

#[derive(Debug, Clone, Serialize)]
pub struct Trouble {
    pub model: String,
    pub message: String,
    pub code: &'static str,
    pub seconds_ago: u64,
    #[serde(skip)]
    at: Instant,
    #[serde(skip)]
    times: u32,
}

/// The models whose last request failed.
#[derive(Default)]
pub struct Health(Mutex<HashMap<String, Trouble>>);

impl Health {
    fn rest(times: u32) -> Duration {
        REST.saturating_mul(1 << times.saturating_sub(1).min(5)).min(LONGEST_REST)
    }

    pub fn failed(&self, model: &str, error: &UpstreamError) {
        let mut all = self.0.lock().unwrap();
        let times = all.get(model).map_or(0, |t| t.times) + 1;
        let trouble = Trouble { model: model.into(), message: error.message.clone(), code: error.code, seconds_ago: 0, at: Instant::now(), times };
        all.insert(model.into(), trouble);
    }
    pub fn worked(&self, model: &str) {
        self.0.lock().unwrap().remove(model);
    }
    pub fn resting(&self, model: &str) -> bool {
        self.0.lock().unwrap().get(model).is_some_and(|t| t.at.elapsed() < Self::rest(t.times))
    }
    pub fn list(&self) -> Vec<Trouble> {
        let mut all: Vec<Trouble> = self.0.lock().unwrap().values().cloned().collect();
        all.iter_mut().for_each(|t| t.seconds_ago = t.at.elapsed().as_secs());
        all.sort_by_key(|t| t.seconds_ago);
        all
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(model: &str) -> Target {
        Target { provider: Provider { id: "p".into(), ..Default::default() }, model: model.into(), key: String::new() }
    }
    fn names(targets: Vec<Target>) -> Vec<String> {
        targets.into_iter().map(|t| t.model).collect()
    }

    #[test]
    fn resting_models_are_tried_last() {
        let list = || vec![(t("a"), 1), (t("b"), 1), (t("c"), 1)];
        assert_eq!(names(order(list(), false, |_| false)), ["a", "b", "c"]);
        assert_eq!(names(order(list(), false, |t| t.model == "a")), ["b", "c", "a"]);
        assert_eq!(names(order(list(), false, |_| true)), ["a", "b", "c"]);
    }

    #[test]
    fn spreading_follows_the_weights() {
        let first = (0..4000).filter(|_| names(order(vec![(t("a"), 3), (t("b"), 1)], true, |_| false))[0] == "a").count();
        assert!((2800..3200).contains(&first), "{first}");
        assert_eq!(order(vec![(t("a"), 3), (t("b"), 1)], true, |_| false).len(), 2);
    }

    #[test]
    fn only_cheap_kinds_may_run_twice() {
        for service in ["chat", "embeddings", "rerank", "decision"] {
            assert!(goes_on(Failover::MayHaveRun, service));
        }
        for service in ["images", "tts", "stt", "video"] {
            assert!(!goes_on(Failover::MayHaveRun, service) && goes_on(Failover::Safe, service));
        }
        assert!(!goes_on(Failover::No, "chat"));
    }

    #[test]
    fn the_rest_doubles_up_to_five_minutes() {
        let seconds: Vec<u64> = [1, 2, 3, 4, 5, 60].map(|n| Health::rest(n).as_secs()).to_vec();
        assert_eq!(seconds, [30, 60, 120, 240, 300, 300]);
        let health = Health::default();
        health.failed("p/a", &UpstreamError::new(503, "busy", "x", "y"));
        assert!(health.resting("p/a") && !health.resting("p/b"));
        health.worked("p/a");
        assert!(!health.resting("p/a") && health.list().is_empty());
    }
}
