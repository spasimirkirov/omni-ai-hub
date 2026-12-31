//! Everything the Hub downloads: how far it is now, and what was downloaded when. Kept in
//! downloads.json, so it is there after a restart too. The files themselves are not touched here.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

const KEPT: usize = 300;
/// How the downloader says that the user stopped it.
pub const STOPPED: &str = "Stopped.";

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Entry {
    pub id: u64,
    /// Milliseconds since 1970.
    pub at: i64,
    pub ended: Option<i64>,
    pub name: String,
    /// What it is for, so that a page finds its own: "speech/parakeet", "comfy/z-image-turbo".
    pub key: String,
    /// "model", "voice", "hearing", "tool" or "update"
    pub kind: String,
    /// The site it comes from.
    pub from: String,
    /// Where it is put; "" when there is nothing to look at.
    pub folder: String,
    pub done: u64,
    /// 0 = not known.
    pub size: u64,
    /// "now", "done", "failed" or "stopped"
    pub state: String,
    pub problem: String,
    /// What it does now, when that is not the download itself.
    pub note: String,
    /// Others are before it.
    pub waiting: bool,
    pub can_stop: bool,
    #[serde(skip)]
    cancel: Option<Arc<AtomicBool>>,
}

#[derive(Default)]
struct Kept {
    path: Option<PathBuf>,
    last: u64,
    list: VecDeque<Entry>,
}

impl Kept {
    fn save(&self) {
        let Some(path) = &self.path else { return };
        let tmp = path.with_extension("tmp");
        let written = serde_json::to_vec(&self.list).map_err(std::io::Error::other).and_then(|text| std::fs::write(&tmp, text)).and_then(|_| std::fs::rename(&tmp, path));
        if let Err(problem) = written {
            crate::warn!("The history of downloads could not be saved: {problem}");
        }
    }
}

#[derive(Default, Clone)]
pub struct History(Arc<Mutex<Kept>>);

/// What is about to be downloaded.
#[derive(Default)]
pub struct What<'a> {
    pub name: String,
    pub key: String,
    pub kind: &'a str,
    /// An address: only its site is kept.
    pub from: &'a str,
    pub folder: Option<&'a Path>,
    pub size: u64,
    /// Set by the Stop button.
    pub cancel: Option<Arc<AtomicBool>>,
}

/// One that goes on. Dropped without a word, it was given up.
pub struct Get(History, u64, bool);

/// So soon after the model its libraries belong to the same line.
const SAME: i64 = 60_000;
pub const LIBRARIES: &str = "Getting the libraries it runs on…";

fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

fn site(address: &str) -> String {
    reqwest::Url::parse(address).ok().and_then(|u| u.host_str().map(String::from)).unwrap_or_else(|| address.into())
}

impl History {
    /// One that was going on when the Hub ended did not finish.
    pub fn open(path: PathBuf) -> History {
        let mut list: VecDeque<Entry> = std::fs::read(&path).ok().and_then(|text| serde_json::from_slice(&text).ok()).unwrap_or_default();
        for entry in list.iter_mut().filter(|e| e.state == "now") {
            (entry.state, entry.problem) = ("stopped".into(), "The Hub was closed before it was ready.".into());
        }
        let last = list.iter().map(|e| e.id).max().unwrap_or(0);
        History(Arc::new(Mutex::new(Kept { path: Some(path), last, list })))
    }

    pub fn begin(&self, what: What) -> Get {
        let mut kept = self.0.lock().unwrap();
        kept.last += 1;
        let id = kept.last;
        kept.list.push_back(Entry {
            id, at: now(), name: what.name, key: what.key, kind: what.kind.into(), from: site(what.from), folder: what.folder.map(|f| f.display().to_string()).unwrap_or_default(),
            size: what.size, state: "now".into(), can_stop: what.cancel.is_some(), cancel: what.cancel, ..Default::default()
        });
        while kept.list.len() > KEPT {
            let Some(old) = kept.list.iter().position(|e| e.state != "now") else { break };
            kept.list.remove(old);
        }
        kept.save();
        Get(self.clone(), id, false)
    }

    /// The libraries of what `title` names: a part of its download, when it was downloaded just now.
    pub fn libraries(&self, title: &str, kind: &str) -> Get {
        let again = {
            let mut kept = self.0.lock().unwrap();
            let model = kept.list.iter_mut().rev().find(|e| e.name.starts_with(title) && e.state == "done" && e.ended.is_some_and(|t| now() - t < SAME));
            model.map(|e| {
                (e.state, e.note, e.ended) = ("now".into(), LIBRARIES.into(), None);
                e.id
            })
        };
        match again {
            Some(id) => Get(self.clone(), id, true),
            None => {
                let get = self.begin(What { name: format!("Libraries for {title}"), kind, ..Default::default() });
                self.change(get.1, |e| e.note = LIBRARIES.into());
                get
            }
        }
    }

    /// The newest first.
    pub fn list(&self) -> Vec<Entry> {
        self.0.lock().unwrap().list.iter().rev().cloned().collect()
    }

    pub fn stop(&self, id: u64) {
        if let Some(cancel) = self.0.lock().unwrap().list.iter().find(|e| e.id == id).and_then(|e| e.cancel.as_ref()) {
            cancel.store(true, Ordering::Relaxed);
        }
    }

    /// Forgets what is over. The files stay.
    pub fn clear(&self) {
        let mut kept = self.0.lock().unwrap();
        kept.list.retain(|e| e.state == "now");
        kept.save();
    }

    fn change(&self, id: u64, how: impl FnOnce(&mut Entry)) {
        if let Some(entry) = self.0.lock().unwrap().list.iter_mut().rev().find(|e| e.id == id && e.state == "now") {
            how(entry);
        }
    }

    fn end(&self, id: u64, state: &str, problem: &str) {
        self.change(id, |e| {
            (e.state, e.problem, e.ended, e.can_stop, e.cancel) = (state.into(), problem.into(), Some(now()), false, None);
            e.note.clear();
            e.waiting = false;
            if state == "done" {
                e.done = e.done.max(e.size);
            }
        });
        self.0.lock().unwrap().save();
    }
}

impl Get {
    pub fn seen(&self, done: u64) {
        self.0.change(self.1, |e| e.done = done);
    }

    pub fn waiting(&self, waiting: bool) {
        self.0.change(self.1, |e| e.waiting = waiting);
    }

    pub fn size(&self, size: u64) {
        self.0.change(self.1, |e| e.size = size);
    }

    pub fn end<T>(self, result: &Result<T, String>) {
        match result {
            Ok(_) => self.0.end(self.1, "done", ""),
            Err(problem) if problem == STOPPED => self.0.end(self.1, "stopped", ""),
            Err(problem) => self.0.end(self.1, "failed", problem),
        }
    }

    /// Nothing was downloaded after all.
    pub fn forget(self) {
        if self.2 {
            return self.end(&Ok(()));
        }
        let mut kept = self.0 .0.lock().unwrap();
        kept.list.retain(|e| e.id != self.1);
        kept.save();
    }
}

impl Drop for Get {
    /// Does nothing when it has ended.
    fn drop(&mut self) {
        let mut going = false;
        self.0.change(self.1, |_| going = true);
        if going {
            self.0.end(self.1, "failed", "It did not finish.");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_model_and_its_libraries_are_one_line() {
        let history = History::default();
        let what = || What { name: "Piper, voice x".into(), kind: "voice", size: 10, ..Default::default() };
        for end in [|get: Get| get.end(&Ok(())), Get::forget] {
            history.begin(what()).end(&Ok(()));
            let libraries = history.libraries("Piper", "voice");
            let seen = &history.list()[0];
            assert_eq!((seen.name.as_str(), seen.state.as_str(), seen.note.as_str()), ("Piper, voice x", "now", LIBRARIES));
            end(libraries);
            let seen = &history.list()[0];
            assert_eq!((history.list().len(), seen.state.as_str(), seen.note.as_str(), seen.done), (1, "done", "", 10));
            history.clear();
        }
        history.libraries("Piper", "voice").end(&Ok(()));
        assert_eq!(history.list()[0].name, "Libraries for Piper");
        history.libraries("Edge", "voice").forget();
        assert_eq!(history.list().len(), 1);
    }

    #[test]
    fn it_remembers_what_was_downloaded_and_how_it_ended() {
        let path = std::env::temp_dir().join(format!("omni-downloads-{}.json", rand::random::<u64>()));
        let history = History::open(path.clone());
        let cancel = Arc::new(AtomicBool::new(false));
        let what = |name: &str| What { name: name.into(), kind: "model", from: "https://huggingface.co/a/b", size: 10, ..Default::default() };
        let a = history.begin(What { cancel: Some(cancel.clone()), ..what("a") });
        a.seen(4);
        let seen = &history.list()[0];
        assert_eq!((seen.done, seen.state.as_str(), seen.from.as_str(), seen.can_stop), (4, "now", "huggingface.co", true));
        history.stop(seen.id);
        assert!(cancel.load(Ordering::Relaxed));
        a.end(&Err::<(), _>(STOPPED.into()));
        history.begin(what("b")).end(&Ok(()));
        history.begin(what("c")).end(&Err::<(), _>("No room".into()));
        drop(history.begin(what("d")));
        history.begin(what("nothing")).forget();
        let going = history.begin(what("e"));

        // The Hub is started again while the last one goes on.
        let later = History::open(path.clone());
        let seen: Vec<_> = later.list().into_iter().map(|e| (e.name, e.state, e.done, e.problem)).collect();
        let line = |name: &str, state: &str, done, problem: &str| (name.to_string(), state.to_string(), done, problem.to_string());
        assert_eq!(seen, [
            line("e", "stopped", 0, "The Hub was closed before it was ready."), line("d", "failed", 0, "It did not finish."),
            line("c", "failed", 0, "No room"), line("b", "done", 10, ""), line("a", "stopped", 4, ""),
        ]);

        history.clear();
        assert_eq!(history.list().iter().map(|e| e.name.as_str()).collect::<Vec<_>>(), ["e"], "what goes on stays");
        for n in 0..KEPT + 5 {
            history.begin(what(&n.to_string())).end(&Ok(()));
        }
        let list = history.list();
        assert!(list.len() == KEPT && list.last().unwrap().name == "e");
        drop(going);
        std::fs::remove_file(path).unwrap();
    }
}
