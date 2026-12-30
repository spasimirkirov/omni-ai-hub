//! What the Hub does right now and did just before, step by step, for the window. Only which program
//! and which model: never a word of what was asked or answered. Kept in memory only.
//! A task is work for somebody: a person can stop it, and it can wait for its turn.

use std::collections::VecDeque;
use std::future::Future;
use std::sync::{Arc, Mutex};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use serde::Serialize;
use tokio::sync::watch;

const KEPT: usize = 60;

#[derive(Debug, Clone, Serialize)]
pub struct Doing {
    pub id: u64,
    pub at: i64,
    pub text: String,
    /// The program that asked; "" when it is the Hub's own work.
    pub app: String,
    /// "now", "done", "failed", "stopped" (by who asked)
    pub state: &'static str,
    pub took_ms: u64,
    /// What a task is for, such as "chat" or "video"; "" for the Hub's own work.
    pub kind: String,
    /// "provider/model" of a task
    pub model: String,
    /// Another one is before it.
    pub waits: bool,
    /// How far a picture or a video is, where the engine says it.
    pub progress: Option<Progress>,
    #[serde(skip)]
    began: Option<Instant>,
    #[serde(skip)]
    stop: watch::Sender<bool>,
}

/// How far something is. A model may work in parts, one after another.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Progress {
    /// "loading" the model, "making" it, "finishing": the pictures are taken out and put together
    pub stage: &'static str,
    /// Of the whole work, 0 to 100
    pub percent: u32,
    pub step: u32,
    pub steps: u32,
    pub part: u32,
    pub parts: u32,
    /// About so long until it is made; None while nobody can say.
    pub left_ms: Option<u64>,
    #[serde(skip)]
    pub said: Instant,
}

impl Progress {
    /// As it is now: the time goes on between two steps.
    pub fn now(&self) -> Progress {
        Progress { left_ms: self.left_ms.map(|l| l.saturating_sub(self.said.elapsed().as_millis() as u64)), ..self.clone() }
    }
}

#[derive(Default)]
struct Kept {
    last: u64,
    list: VecDeque<Doing>,
}

#[derive(Default, Clone)]
pub struct Doings(Arc<Mutex<Kept>>);

/// Goes on until it is told how it ended; dropped without a word, it was given up.
pub struct Step {
    at: Here,
    given_up: &'static str,
    over: bool,
}

/// The work that goes on here, for what is deep inside it.
#[derive(Clone)]
pub struct Here {
    doings: Doings,
    id: u64,
    stop: watch::Receiver<bool>,
}

tokio::task_local! { static HERE: Here }

pub fn here() -> Option<Here> {
    HERE.try_with(Clone::clone).ok()
}

/// The program this work is for; "" for the Hub's own.
pub fn who() -> String {
    here().and_then(|h| h.doings.0.lock().unwrap().list.iter().find(|d| d.id == h.id).map(|d| d.app.clone())).unwrap_or_default()
}

/// It stands in a queue, or its turn has come.
pub fn waits(yes: bool) {
    if let Some(here) = here() {
        here.doings.change(here.id, |d| d.waits = yes);
    }
}

/// How far the work here is.
pub fn progress(now: Progress) {
    if let Some(here) = here() {
        here.doings.change(here.id, |d| d.progress = Some(now));
    }
}

impl Here {
    /// How far this work is, as far as it is known.
    pub fn progress(&self) -> Option<Progress> {
        self.doings.0.lock().unwrap().list.iter().find(|d| d.id == self.id && d.state == "now").and_then(|d| d.progress.as_ref()).map(Progress::now)
    }

    /// Ready once a person has pressed Stop; otherwise never.
    pub async fn stopped(mut self) {
        if self.stop.wait_for(|s| *s).await.is_err() {
            std::future::pending::<()>().await;
        }
    }

    /// Does the work, unless it is stopped before: then it is dropped, and None.
    pub async fn run<T>(self, work: impl Future<Output = T>) -> Option<T> {
        let stop = self.clone().stopped();
        tokio::select! {
            biased;
            done = HERE.scope(self, work) => Some(done),
            () = stop => None,
        }
    }

    /// The same task for work that lives longer than the request.
    pub fn longer(self) -> Step {
        Step { at: self, given_up: "stopped", over: false }
    }
}

impl Doings {
    pub fn begin(&self, app: &str, text: String) -> Step {
        self.add(app, "", "", text)
    }

    pub fn task(&self, app: &str, kind: &str, model: &str, text: String) -> Step {
        let mut step = self.add(app, kind, model, text);
        step.given_up = "stopped";
        step
    }

    fn add(&self, app: &str, kind: &str, model: &str, text: String) -> Step {
        let at = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0);
        let mut kept = self.0.lock().unwrap();
        kept.last += 1;
        let (stop, asked) = watch::channel(false);
        let id = kept.last;
        kept.list.push_back(Doing { id, at, text, app: app.into(), state: "now", took_ms: 0, kind: kind.into(), model: model.into(), waits: false, progress: None, began: Some(Instant::now()), stop });
        // What still goes on is never forgotten, however long it takes.
        if kept.list.len() > KEPT {
            if let Some(old) = kept.list.iter().position(|d| d.state != "now") {
                kept.list.remove(old);
            }
        }
        Step { at: Here { doings: self.clone(), id, stop: asked }, given_up: "failed", over: false }
    }

    fn change(&self, id: u64, how: impl FnOnce(&mut Doing)) {
        if let Some(doing) = self.0.lock().unwrap().list.iter_mut().find(|d| d.id == id && d.state == "now") {
            how(doing);
        }
    }

    /// Only a task can be stopped; with `app`, only one of this program. False when there is no such one.
    pub fn stop(&self, id: u64, app: Option<&str>) -> bool {
        let kept = self.0.lock().unwrap();
        let found = kept.list.iter().find(|d| d.id == id && d.state == "now" && !d.kind.is_empty() && app.is_none_or(|a| a == d.app));
        found.is_some_and(|d| d.stop.send(true).is_ok())
    }

    fn end(&self, id: u64, state: &'static str) {
        self.change(id, |doing| {
            (doing.state, doing.took_ms) = (state, doing.began.map_or(0, |b| b.elapsed().as_millis() as u64));
            (doing.waits, doing.progress) = (false, None);
        });
    }

    /// The oldest first.
    pub fn list(&self) -> Vec<Doing> {
        let mut list: Vec<Doing> = self.0.lock().unwrap().list.iter().cloned().collect();
        for doing in list.iter_mut().filter(|d| d.state == "now") {
            doing.took_ms = doing.began.map_or(0, |b| b.elapsed().as_millis() as u64);
            doing.progress = doing.progress.as_ref().map(Progress::now);
        }
        list
    }
}

impl Step {
    fn finish(&mut self, state: &'static str) {
        if !std::mem::replace(&mut self.over, true) {
            self.at.doings.end(self.at.id, state);
        }
    }
    pub fn end(mut self, good: bool) {
        self.finish(if good { "done" } else { "failed" });
    }
    pub fn stopped(mut self) {
        self.finish("stopped");
    }
    /// Somebody else says how it ends.
    pub fn leave(mut self) {
        self.over = true;
    }
    pub fn here(&self) -> Here {
        self.at.clone()
    }
}

impl Drop for Step {
    fn drop(&mut self) {
        self.finish(self.given_up);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_step_is_seen_while_it_goes_on_and_how_it_ended() {
        let doings = Doings::default();
        let (a, b, c) = (doings.begin("", "Loading a".into()), doings.begin("nixri", "Calling b".into()), doings.begin("", "c".into()));
        a.end(true);
        drop(b);
        let seen: Vec<_> = doings.list().iter().map(|d| (d.id, d.state, d.app.clone())).collect();
        assert_eq!(seen, [(1, "done", "".into()), (2, "failed", "nixri".to_string()), (3, "now", "".into())]);
        c.end(false);
        doings.begin("", "d".into()).stopped();
        assert_eq!(doings.list()[3].state, "stopped");
        for n in 0..100 {
            doings.begin("", n.to_string()).end(true);
        }
        assert_eq!((doings.list().len(), doings.list()[0].id), (KEPT, 45));
    }

    #[tokio::test]
    async fn a_task_waits_is_stopped_only_by_its_own_program_and_is_never_forgotten() {
        let doings = Doings::default();
        let own = doings.begin("", "Loading".into());
        let task = doings.task("nixri", "video", "comfyui/wan", "Making".into());
        for n in 0..100 {
            doings.begin("", n.to_string()).end(true);
        }
        let seen = |id: u64| doings.list().into_iter().find(|d| d.id == id).unwrap();
        assert_eq!((seen(2).state, seen(2).kind.as_str(), seen(2).waits), ("now", "video", false));
        assert_eq!(task.here().run(async { waits(true); seen(2).waits }).await, Some(true));
        assert!(!doings.stop(1, None) && !doings.stop(2, Some("pal-engine")) && !doings.stop(99, None));
        assert!(doings.stop(2, Some("nixri")));
        assert_eq!(task.here().run(std::future::pending::<()>()).await, None);
        // The request is over, its work goes on.
        let longer = task.here().longer();
        task.leave();
        assert_eq!(seen(2).state, "now");
        drop(longer);
        assert_eq!((seen(2).state, seen(2).waits, doings.stop(2, None)), ("stopped", false, false));
        own.end(true);
    }
}
