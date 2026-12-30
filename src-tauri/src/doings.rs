//! What the Hub does right now and did just before, step by step, for the window. Only which program
//! and which model: never a word of what was asked or answered. Kept in memory only.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use serde::Serialize;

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
    #[serde(skip)]
    began: Option<Instant>,
}

#[derive(Default)]
struct Kept {
    last: u64,
    list: VecDeque<Doing>,
}

#[derive(Default, Clone)]
pub struct Doings(Arc<Mutex<Kept>>);

/// Goes on until it is told how it ended; dropped without a word, it was given up.
pub struct Step(Doings, u64);

impl Doings {
    pub fn begin(&self, app: &str, text: String) -> Step {
        let at = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0);
        let mut kept = self.0.lock().unwrap();
        kept.last += 1;
        let id = kept.last;
        kept.list.push_back(Doing { id, at, text, app: app.into(), state: "now", took_ms: 0, began: Some(Instant::now()) });
        if kept.list.len() > KEPT {
            kept.list.pop_front();
        }
        Step(self.clone(), id)
    }

    fn end(&self, id: u64, state: &'static str) {
        if let Some(doing) = self.0.lock().unwrap().list.iter_mut().find(|d| d.id == id && d.state == "now") {
            (doing.state, doing.took_ms) = (state, doing.began.map_or(0, |b| b.elapsed().as_millis() as u64));
        }
    }

    /// The oldest first.
    pub fn list(&self) -> Vec<Doing> {
        let mut list: Vec<Doing> = self.0.lock().unwrap().list.iter().cloned().collect();
        for doing in list.iter_mut().filter(|d| d.state == "now") {
            doing.took_ms = doing.began.map_or(0, |b| b.elapsed().as_millis() as u64);
        }
        list
    }
}

impl Step {
    pub fn end(self, good: bool) {
        self.0.end(self.1, if good { "done" } else { "failed" });
    }
}

impl Step {
    pub fn stopped(self) {
        self.0.end(self.1, "stopped");
    }
}

impl Drop for Step {
    fn drop(&mut self) {
        self.0.end(self.1, "failed");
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
}
