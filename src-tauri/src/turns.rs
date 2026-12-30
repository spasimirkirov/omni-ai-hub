//! Who comes when: the chat models of this computer share one graphics card, so programs take turns. Those that
//! want the same model go on together, as many as its engine answers at once; another model waits until they
//! are done. Of those that wait, the program that had its turn longest ago comes first, so one with many
//! questions does not stand before the others.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use tokio::sync::Notify;

use crate::doings;
use crate::upstream::UpstreamError;

const MOST_WAITING: usize = 100;
const LONGEST: Duration = Duration::from_secs(10 * 60);
/// A program that does not read on its answer holds nobody up after this.
const ASLEEP: Duration = Duration::from_secs(30);
const LOOK: Duration = Duration::from_secs(5);

struct Entry {
    id: u64,
    app: String,
    model: String,
    /// How many questions its engine answers at the same time.
    room: usize,
    runs: bool,
    /// Since when the next words wait for the program to read them.
    unread: Option<Instant>,
}

#[derive(Default)]
struct Line {
    list: Vec<Entry>,
    last: u64,
    /// When each program had its last turn, as a number that grows.
    had: HashMap<String, u64>,
    turns: u64,
}

impl Line {
    /// Who may begin now, if anybody.
    fn next(&self) -> Option<usize> {
        let first = self.list.iter().enumerate().filter(|(_, e)| !e.runs).min_by_key(|(_, e)| (self.had.get(&e.app).copied().unwrap_or(0), e.id))?;
        let running: Vec<&Entry> = self.list.iter().filter(|e| e.runs && e.unread.is_none_or(|at| at.elapsed() < ASLEEP)).collect();
        let (at, me) = first;
        (running.iter().all(|r| r.model == me.model) && running.len() < me.room.max(1)).then_some(at)
    }

    /// Everybody whose turn has come begins.
    fn go(&mut self) {
        while let Some(at) = self.next() {
            self.turns += 1;
            self.list[at].runs = true;
            self.had.insert(self.list[at].app.clone(), self.turns);
        }
    }
}

#[derive(Default)]
pub struct Turns {
    line: Mutex<Line>,
    changed: Notify,
}

/// Its turn lasts while this lives.
pub struct Turn(Arc<Turns>, u64);

impl Drop for Turn {
    fn drop(&mut self) {
        let mut line = self.0.line.lock().unwrap();
        line.list.retain(|e| e.id != self.1);
        line.go();
        drop(line);
        self.0.changed.notify_waiters();
    }
}

impl Turn {
    /// The words wait for the program, or go on.
    pub fn unread(&self, yes: bool) {
        if let Some(me) = self.0.line.lock().unwrap().list.iter_mut().find(|e| e.id == self.1) {
            me.unread = yes.then(Instant::now);
        }
    }
}

impl Turns {
    /// Waits for its turn. A program that hangs up or a person who presses Stop drops this, and it leaves the line.
    pub async fn take(self: &Arc<Self>, app: &str, model: &str, room: usize) -> Result<Turn, UpstreamError> {
        let turn = {
            let mut line = self.line.lock().unwrap();
            if line.list.iter().filter(|e| !e.runs).count() >= MOST_WAITING {
                return Err(full());
            }
            line.last += 1;
            let id = line.last;
            line.list.push(Entry { id, app: app.into(), model: model.into(), room, runs: false, unread: None });
            line.go();
            Turn(self.clone(), id)
        };
        let began = Instant::now();
        let mut said = false;
        loop {
            let news = self.changed.notified();
            tokio::pin!(news);
            news.as_mut().enable();
            {
                let mut line = self.line.lock().unwrap();
                line.go();
                if line.list.iter().any(|e| e.id == turn.1 && e.runs) {
                    break;
                }
            }
            if !std::mem::replace(&mut said, true) {
                doings::waits(true);
            }
            if began.elapsed() > LONGEST {
                return Err(full());
            }
            // Somebody may have fallen asleep: nobody rings for that.
            let _ = tokio::time::timeout(LOOK, news).await;
        }
        if said {
            doings::waits(false);
        }
        Ok(turn)
    }
}

fn full() -> UpstreamError {
    UpstreamError::new(503, "The model is busy with other questions and too many wait. Try again in a while.", "server_busy", "api_error")
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn soon(work: impl std::future::Future<Output = Result<Turn, UpstreamError>>) -> Option<Turn> {
        tokio::time::timeout(Duration::from_millis(40), work).await.ok().map(|t| t.ok().unwrap())
    }

    #[tokio::test]
    async fn the_same_model_goes_on_together_and_another_waits() {
        let turns = Arc::new(Turns::default());
        let a = soon(turns.take("nixri", "a", 2)).await.unwrap();
        let b = soon(turns.take("pal", "a", 2)).await.unwrap();
        assert!(soon(turns.take("pal", "a", 2)).await.is_none(), "its engine answers two at once");
        drop(a);
        assert!(soon(turns.take("pal", "b", 2)).await.is_none(), "b would push a out");
        let waits = tokio::spawn({ let turns = turns.clone(); async move { turns.take("pal", "b", 2).await.ok() } });
        tokio::time::sleep(Duration::from_millis(20)).await;
        assert!(soon(turns.take("other", "a", 2)).await.is_some(), "one that never had a turn");
        drop(b);
        assert!(waits.await.unwrap().is_some());
        assert!(turns.line.lock().unwrap().list.is_empty(), "who gave up left the line");
    }

    #[tokio::test]
    async fn a_program_with_many_questions_does_not_stand_before_the_others() {
        let turns = Arc::new(Turns::default());
        let first = turns.take("pal", "a", 1).await.ok().unwrap();
        let order: Arc<Mutex<Vec<String>>> = Arc::default();
        let mut all = vec![];
        for (n, app) in ["pal", "pal", "pal", "nixri"].into_iter().enumerate() {
            let (turns, order) = (turns.clone(), order.clone());
            all.push(tokio::spawn(async move {
                let _turn = turns.take(app, "a", 1).await.ok().unwrap();
                order.lock().unwrap().push(format!("{app}{n}"));
            }));
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        drop(first);
        futures_util::future::join_all(all).await;
        assert_eq!(*order.lock().unwrap(), ["nixri3", "pal0", "pal1", "pal2"]);
    }

    #[tokio::test]
    async fn who_does_not_read_holds_nobody_up() {
        let turns = Arc::new(Turns::default());
        let asleep = turns.take("pal", "a", 1).await.ok().unwrap();
        asleep.unread(true);
        assert!(soon(turns.take("nixri", "b", 1)).await.is_none(), "only for a moment");
        turns.line.lock().unwrap().list[0].unread = Instant::now().checked_sub(ASLEEP);
        assert!(soon(turns.take("nixri", "b", 1)).await.is_some());
    }

    #[tokio::test]
    async fn a_line_that_is_too_long_says_so() {
        let turns = Arc::new(Turns::default());
        let _first = turns.take("pal", "a", 1).await.ok().unwrap();
        for n in 0..MOST_WAITING as u64 {
            turns.line.lock().unwrap().list.push(Entry { id: 1000 + n, app: "pal".into(), model: "a".into(), room: 1, runs: false, unread: None });
        }
        assert_eq!(turns.take("nixri", "a", 1).await.err().map(|e| (e.status, e.code)), Some((503, "server_busy")));
    }
}
