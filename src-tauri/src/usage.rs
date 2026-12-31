//! Statistics: one line a request in usage.db (SQLite), without a word of what was asked or
//! answered. Written by its own thread; when the database is slow or broken, requests go on.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{sync_channel, Receiver, SyncSender};
use std::sync::Mutex;
use std::time::Duration;

use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::warn;

/// Single requests are kept this long; the daily sums stay.
const KEEP_DAYS: i64 = 90;

/// Tokens as the provider reports them, in any of the usual shapes.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Tokens {
    pub input: Option<u64>,
    pub output: Option<u64>,
    pub cached: Option<u64>,
    pub reasoning: Option<u64>,
    /// What the provider says it cost, in dollars.
    pub cost: Option<f64>,
}

impl Tokens {
    /// Takes over what an answer (or one event of a stream) says. Later events win.
    pub fn observe(&mut self, data: &Value) {
        for place in ["/usage", "/message/usage", "/response/usage"] {
            let Some(usage) = data.pointer(place).filter(|u| u.is_object()) else { continue };
            let read = |paths: &[&str]| paths.iter().find_map(|p| usage.pointer(p).and_then(Value::as_u64));
            // Anthropic counts what came from its cache apart; everyone else includes it.
            let apart = read(&["/cache_read_input_tokens"]);
            let written = read(&["/cache_creation_input_tokens"]).unwrap_or(0);
            if let Some(input) = read(&["/prompt_tokens", "/input_tokens"]) {
                self.input = Some(input + apart.unwrap_or(0) + written);
            } else if let Some(units) = read(&["/total_tokens"]) {
                self.input = Some(units);
            }
            // xAI (and Gemini's OpenAI format) leave the thinking out of completion_tokens, but not of the total.
            let beside_input = read(&["/total_tokens"]).zip(read(&["/prompt_tokens"])).map_or(0, |(all, input)| all.saturating_sub(input));
            self.output = read(&["/completion_tokens"]).map(|n| n.max(beside_input)).or(read(&["/output_tokens"])).or(self.output);
            self.cached = apart
                .or(read(&["/prompt_tokens_details/cached_tokens", "/input_tokens_details/cached_tokens"]))
                .or(self.cached);
            self.reasoning = read(&[
                "/completion_tokens_details/reasoning_tokens",
                "/output_tokens_details/reasoning_tokens",
            ])
            .or(self.reasoning);
            self.cost = usage.get("cost").and_then(Value::as_f64).or(self.cost);
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Row {
    /// Unix milliseconds
    pub at: i64,
    pub app: String,
    pub provider: String,
    pub model: String,
    pub alias: Option<String>,
    pub kind: String,
    pub status: u16,
    /// Empty when it went well
    pub error: String,
    pub attempts: u32,
    pub first_ms: Option<u64>,
    pub total_ms: u64,
    pub input: Option<u64>,
    pub output: Option<u64>,
    pub cached: Option<u64>,
    pub reasoning: Option<u64>,
    pub units: Option<u64>,
    pub unit: Option<String>,
    /// Billionths of a dollar; None = unknown, never shown as 0.
    pub cost_nano: Option<i64>,
    /// "provider", "yours", "catalog", "free" or empty
    pub cost_from: String,
    /// A video job, whose price comes later.
    pub job: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Job {
    pub id: String,
    pub app: String,
    pub provider: String,
    pub upstream_id: String,
    pub poll_url: String,
    pub model: String,
}

enum Message {
    Add(Box<Row>),
    Settle(String, i64),
    Flush(SyncSender<()>),
}

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS requests(
  id INTEGER PRIMARY KEY, at INTEGER NOT NULL, day TEXT NOT NULL, app TEXT NOT NULL, provider TEXT NOT NULL,
  model TEXT NOT NULL, alias TEXT, kind TEXT NOT NULL, status INTEGER NOT NULL, error TEXT NOT NULL,
  attempts INTEGER NOT NULL, first_ms INTEGER, total_ms INTEGER NOT NULL, input INTEGER, output INTEGER,
  cached INTEGER, reasoning INTEGER, units INTEGER, unit TEXT, cost_nano INTEGER, cost_from TEXT NOT NULL, job TEXT);
CREATE INDEX IF NOT EXISTS requests_at ON requests(at);
CREATE TABLE IF NOT EXISTS daily(
  day TEXT NOT NULL, app TEXT NOT NULL, provider TEXT NOT NULL, model TEXT NOT NULL, kind TEXT NOT NULL,
  requests INTEGER NOT NULL DEFAULT 0, errors INTEGER NOT NULL DEFAULT 0, input INTEGER NOT NULL DEFAULT 0,
  output INTEGER NOT NULL DEFAULT 0, cost_nano INTEGER NOT NULL DEFAULT 0, unknown INTEGER NOT NULL DEFAULT 0,
  PRIMARY KEY(day, app, provider, model, kind)) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS jobs(
  id TEXT PRIMARY KEY, app TEXT NOT NULL, provider TEXT NOT NULL, upstream_id TEXT NOT NULL,
  poll_url TEXT NOT NULL, model TEXT NOT NULL, at INTEGER NOT NULL, settled INTEGER NOT NULL DEFAULT 0);
";

fn connect(path: &Path) -> rusqlite::Result<Connection> {
    let db = Connection::open(path)?;
    db.busy_timeout(Duration::from_secs(2))?;
    db.pragma_update(None, "journal_mode", "WAL")?;
    db.pragma_update(None, "synchronous", "NORMAL")?;
    db.execute_batch(SCHEMA)?;
    Ok(db)
}

/// A database that cannot be read is set aside and a new one is started.
fn open(path: &Path) -> rusqlite::Result<Connection> {
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    match connect(path) {
        Err(rusqlite::Error::SqliteFailure(e, _))
            if matches!(e.code, rusqlite::ErrorCode::NotADatabase | rusqlite::ErrorCode::DatabaseCorrupt) =>
        {
            let kept = path.with_file_name(format!("usage.broken-{}.db", rand::random::<u32>()));
            warn!("The statistics could not be read; kept as {}", kept.display());
            for end in ["-wal", "-shm"] {
                let _ = std::fs::remove_file(format!("{}{end}", path.display()));
            }
            std::fs::rename(path, kept).map_err(|_| rusqlite::Error::InvalidPath(path.into()))?;
            connect(path)
        }
        other => other,
    }
}

fn add(db: &mut Connection, r: &Row) -> rusqlite::Result<()> {
    let tx = db.transaction()?;
    let day: String = tx.query_row("SELECT date(?1 / 1000, 'unixepoch', 'localtime')", [r.at], |row| row.get(0))?;
    tx.prepare_cached(
        "INSERT INTO requests(at, day, app, provider, model, alias, kind, status, error, attempts, first_ms, total_ms, input,
         output, cached, reasoning, units, unit, cost_nano, cost_from, job)
         VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20,?21)",
    )?
    .execute(params![
        r.at, day, r.app, r.provider, r.model, r.alias, r.kind, r.status, r.error, r.attempts,
        r.first_ms.map(|n| n as i64), r.total_ms as i64, r.input.map(|n| n as i64), r.output.map(|n| n as i64),
        r.cached.map(|n| n as i64), r.reasoning.map(|n| n as i64), r.units.map(|n| n as i64), r.unit, r.cost_nano,
        r.cost_from, r.job
    ])?;
    tx.prepare_cached(
        "INSERT INTO daily(day, app, provider, model, kind, requests, errors, input, output, cost_nano, unknown)
         VALUES(?1,?2,?3,?4,?5,1,?6,?7,?8,?9,?10)
         ON CONFLICT DO UPDATE SET requests = requests + 1, errors = errors + excluded.errors, input = input + excluded.input,
         output = output + excluded.output, cost_nano = cost_nano + excluded.cost_nano, unknown = unknown + excluded.unknown",
    )?
    .execute(params![
        day, r.app, r.provider, r.model, r.kind, !r.error.is_empty(), r.input.unwrap_or(0) as i64,
        r.output.unwrap_or(0) as i64, r.cost_nano.unwrap_or(0), r.cost_nano.is_none()
    ])?;
    tx.commit()
}

/// A finished video says what it cost: once.
fn settle(db: &mut Connection, job: &str, cost: i64) -> rusqlite::Result<()> {
    let tx = db.transaction()?;
    if tx.execute("UPDATE jobs SET settled = 1 WHERE id = ?1 AND settled = 0", [job])? == 1 {
        tx.execute(
            "UPDATE daily SET cost_nano = cost_nano + ?2, unknown = unknown - 1 WHERE (day, app, provider, model, kind) IN
             (SELECT day, app, provider, model, kind FROM requests WHERE job = ?1 AND cost_nano IS NULL)",
            params![job, cost],
        )?;
        tx.execute("UPDATE requests SET cost_nano = ?2, cost_from = 'provider' WHERE job = ?1", params![job, cost])?;
    }
    tx.commit()
}

fn write(path: PathBuf, messages: Receiver<Message>) {
    let mut db: Option<Connection> = None;
    let mut warned = false;
    for message in messages {
        if db.is_none() {
            db = open(&path).map_err(|e| if !warned { warn!("Statistics are off for now: {e}") }).ok();
            warned = db.is_none();
            if let Some(db) = &db {
                let _ = db.execute("DELETE FROM requests WHERE at < (unixepoch() - ?1 * 86400) * 1000", [KEEP_DAYS]);
            }
        }
        let result = match (&mut db, message) {
            (Some(db), Message::Add(row)) => add(db, &row),
            (Some(db), Message::Settle(job, cost)) => settle(db, &job, cost),
            (_, Message::Flush(done)) => {
                let _ = done.send(());
                Ok(())
            }
            (None, _) => Ok(()),
        };
        if let Err(error) = result {
            warn!("A request was not counted: {error}");
            db = None;
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct Filter {
    /// How many days back, today included.
    pub days: u32,
    pub app: Option<String>,
    pub provider: Option<String>,
    /// What the columns of the chart are split by: "app", "provider", else the model.
    pub split: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Sum {
    pub name: String,
    pub requests: i64,
    pub errors: i64,
    pub input: i64,
    pub output: i64,
    pub cost_nano: i64,
    /// Requests whose price is not known: not in the cost.
    pub unknown: i64,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Report {
    pub total: Sum,
    pub by_day: Vec<Sum>,
    pub by_app: Vec<Sum>,
    pub by_provider: Vec<Sum>,
    pub by_model: Vec<Sum>,
    pub by_kind: Vec<Sum>,
    pub over_time: Vec<Part>,
}

/// What one of them used in a day, or in an hour when only today is asked for.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Part {
    /// "2026-12-30", or "00" to "23"
    pub at: String,
    #[serde(flatten)]
    pub sum: Sum,
}

pub struct Usage {
    path: PathBuf,
    sender: SyncSender<Message>,
    reader: Mutex<Option<Connection>>,
}

impl Usage {
    pub fn new(path: PathBuf) -> Self {
        let (sender, receiver) = sync_channel(4096);
        let file = path.clone();
        std::thread::spawn(move || write(file, receiver));
        Usage { path, sender, reader: Mutex::new(None) }
    }

    /// Never waits: when the writer is far behind, the line is dropped.
    pub fn add(&self, row: Row) {
        let _ = self.sender.try_send(Message::Add(Box::new(row)));
    }
    pub fn settle(&self, job: &str, cost_nano: i64) {
        let _ = self.sender.try_send(Message::Settle(job.into(), cost_nano));
    }

    /// Waits until everything so far is written, but never long: a program that ends must end.
    pub fn flush(&self) {
        let (done, wait) = sync_channel(1);
        if self.sender.try_send(Message::Flush(done)).is_ok() {
            let _ = wait.recv_timeout(Duration::from_secs(2));
        }
    }

    fn read<T>(&self, query: impl FnOnce(&Connection) -> rusqlite::Result<T>) -> Result<T, String> {
        let mut reader = self.reader.lock().unwrap();
        if reader.is_none() {
            *reader = Some(open(&self.path).map_err(|e| e.to_string())?);
        }
        query(reader.as_ref().unwrap()).map_err(|e| {
            *reader = None;
            e.to_string()
        })
    }

    pub fn save_job(&self, job: &Job) -> Result<(), String> {
        self.read(|db| {
            db.execute(
                "INSERT INTO jobs(id, app, provider, upstream_id, poll_url, model, at) VALUES(?1,?2,?3,?4,?5,?6,unixepoch())",
                params![job.id, job.app, job.provider, job.upstream_id, job.poll_url, job.model],
            )
            .map(|_| ())
        })
    }

    /// A job of this app only.
    pub fn job(&self, id: &str, app: &str) -> Result<Option<Job>, String> {
        self.read(|db| {
            db.query_row(
                "SELECT id, app, provider, upstream_id, poll_url, model FROM jobs WHERE id = ?1 AND app = ?2",
                [id, app],
                |r| Ok(Job { id: r.get(0)?, app: r.get(1)?, provider: r.get(2)?, upstream_id: r.get(3)?, poll_url: r.get(4)?, model: r.get(5)? }),
            )
            .optional()
        })
    }

    /// What an app is known to have spent this calendar month.
    pub fn month_cost_nano(&self, app: &str) -> Result<i64, String> {
        self.read(|db| {
            db.query_row(
                "SELECT coalesce(sum(cost_nano), 0) FROM daily WHERE app = ?1 AND day >= date('now', 'localtime', 'start of month')",
                [app],
                |r| r.get(0),
            )
        })
    }

    pub fn report(&self, filter: &Filter) -> Result<Report, String> {
        let since = format!("-{} days", filter.days.clamp(1, 3660) - 1);
        self.read(|db| {
            let sums = |column: &str, order: &str| -> rusqlite::Result<Vec<Sum>> {
                // `column` and `order` are the constants below, never input.
                let mut query = db.prepare(&format!(
                    "SELECT {column}, sum(requests), sum(errors), sum(input), sum(output), sum(cost_nano), sum(unknown) FROM daily
                     WHERE day >= date('now', 'localtime', ?1) AND (?2 IS NULL OR app = ?2) AND (?3 IS NULL OR provider = ?3)
                     GROUP BY 1 ORDER BY {order}"
                ))?;
                let rows = query.query_map(params![since, filter.app, filter.provider], |r| {
                    Ok(Sum { name: r.get(0)?, requests: r.get(1)?, errors: r.get(2)?, input: r.get(3)?, output: r.get(4)?, cost_nano: r.get(5)?, unknown: r.get(6)? })
                })?;
                rows.collect()
            };
            let split = match filter.split.as_deref() {
                Some("app") => "app",
                Some("provider") => "provider",
                _ => "provider || '/' || model",
            };
            let from = if filter.days <= 1 {
                "SELECT strftime('%H', at / 1000, 'unixepoch', 'localtime') AS time, day, app, provider, model, 1 AS requests, error != '' AS errors,
                 ifnull(input, 0) AS input, ifnull(output, 0) AS output, ifnull(cost_nano, 0) AS cost_nano, cost_nano IS NULL AS unknown FROM requests"
            } else {
                "SELECT day AS time, * FROM daily"
            };
            let mut query = db.prepare(&format!(
                "SELECT time, {split}, sum(requests), sum(errors), sum(input), sum(output), sum(cost_nano), sum(unknown) FROM ({from})
                 WHERE day >= date('now', 'localtime', ?1) AND (?2 IS NULL OR app = ?2) AND (?3 IS NULL OR provider = ?3) GROUP BY 1, 2 ORDER BY 1, 2"
            ))?;
            let over_time = query.query_map(params![since, filter.app, filter.provider], |r| {
                let sum = Sum { name: r.get(1)?, requests: r.get(2)?, errors: r.get(3)?, input: r.get(4)?, output: r.get(5)?, cost_nano: r.get(6)?, unknown: r.get(7)? };
                Ok(Part { at: r.get(0)?, sum })
            })?;
            let over_time = over_time.collect::<rusqlite::Result<_>>()?;
            const MOST: &str = "sum(cost_nano) DESC, sum(requests) DESC LIMIT 100";
            Ok(Report {
                total: sums("''", "1")?.pop().unwrap_or_default(),
                by_day: sums("day", "1")?,
                by_app: sums("app", MOST)?,
                by_provider: sums("provider", MOST)?,
                by_model: sums("provider || '/' || model", MOST)?,
                by_kind: sums("kind", MOST)?,
                over_time,
            })
        })
    }

    /// The newest first. An empty `app` or `provider`: of all of them.
    pub fn recent(&self, limit: u32, app: &str, provider: &str) -> Result<Vec<Row>, String> {
        self.read(|db| {
            let mut query = db.prepare(
                "SELECT at, app, provider, model, alias, kind, status, error, attempts, first_ms, total_ms, input, output, cached,
                 reasoning, units, unit, cost_nano, cost_from, job FROM requests
                 WHERE (?2 = '' OR app = ?2) AND (?3 = '' OR provider = ?3) ORDER BY id DESC LIMIT ?1",
            )?;
            let big = |r: &rusqlite::Row, i: usize| r.get::<_, Option<i64>>(i).map(|n| n.map(|n| n as u64));
            let rows = query.query_map(rusqlite::params![limit, app, provider], |r| {
                Ok(Row {
                    at: r.get(0)?, app: r.get(1)?, provider: r.get(2)?, model: r.get(3)?, alias: r.get(4)?, kind: r.get(5)?,
                    status: r.get(6)?, error: r.get(7)?, attempts: r.get(8)?, first_ms: big(r, 9)?,
                    total_ms: r.get::<_, i64>(10)? as u64, input: big(r, 11)?, output: big(r, 12)?, cached: big(r, 13)?,
                    reasoning: big(r, 14)?, units: big(r, 15)?, unit: r.get(16)?, cost_nano: r.get(17)?, cost_from: r.get(18)?,
                    job: r.get(19)?,
                })
            })?;
            rows.collect()
        })
    }

    /// Every kept request, oldest first. A cell can never start a formula in a spreadsheet.
    pub fn csv(&self) -> Result<String, String> {
        let mut rows = self.recent(u32::MAX, "", "")?;
        rows.reverse();
        let text = |s: &str| {
            let safe = if s.starts_with(['=', '+', '-', '@', '\t', '\r']) { format!("'{s}") } else { s.to_string() };
            format!("\"{}\"", safe.replace('"', "\"\""))
        };
        let number = |n: Option<u64>| n.map(|n| n.to_string()).unwrap_or_default();
        let mut out = String::from(
            "time_utc_ms,app,provider,model,alias,kind,status,error,attempts,first_ms,total_ms,input_tokens,output_tokens,cached_tokens,reasoning_tokens,units,unit,cost_usd,cost_from\r\n",
        );
        for r in rows {
            let cost = r.cost_nano.map(|n| format!("{:.9}", n as f64 / 1e9)).unwrap_or_default();
            let cells = [
                r.at.to_string(), text(&r.app), text(&r.provider), text(&r.model), text(r.alias.as_deref().unwrap_or("")),
                text(&r.kind), r.status.to_string(), text(&r.error), r.attempts.to_string(), number(r.first_ms),
                r.total_ms.to_string(), number(r.input), number(r.output), number(r.cached), number(r.reasoning),
                number(r.units), text(r.unit.as_deref().unwrap_or("")), cost, text(&r.cost_from),
            ];
            out.push_str(&cells.join(","));
            out.push_str("\r\n");
        }
        Ok(out)
    }

    /// Deletes the statistics. Running video jobs stay reachable.
    pub fn clear(&self) -> Result<(), String> {
        self.read(|db| db.execute_batch("DELETE FROM requests; DELETE FROM daily; VACUUM;"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn row(app: &str, cost: Option<i64>) -> Row {
        let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as i64;
        Row { at, app: app.into(), provider: "p".into(), model: "m".into(), kind: "chat".into(), status: 200, attempts: 1, input: Some(10), output: Some(5), cost_nano: cost, ..Default::default() }
    }
    fn file() -> PathBuf {
        std::env::temp_dir().join(format!("omni-usage-{}", rand::random::<u64>())).join("usage.db")
    }

    #[test]
    fn every_shape_of_usage_is_understood() {
        let read = |value: Value| {
            let mut tokens = Tokens::default();
            tokens.observe(&value);
            tokens
        };
        let openai = read(json!({"usage": {"prompt_tokens": 10, "completion_tokens": 4, "cost": 0.5,
            "prompt_tokens_details": {"cached_tokens": 3}, "completion_tokens_details": {"reasoning_tokens": 2}}}));
        assert_eq!(openai, Tokens { input: Some(10), output: Some(4), cached: Some(3), reasoning: Some(2), cost: Some(0.5) });
        let responses = read(json!({"type": "response.completed", "response": {"usage": {"input_tokens": 7, "output_tokens": 2}}}));
        assert_eq!((responses.input, responses.output), (Some(7), Some(2)));
        let mut claude = Tokens::default();
        claude.observe(&json!({"message": {"usage": {"input_tokens": 5, "cache_read_input_tokens": 100, "output_tokens": 1}}}));
        claude.observe(&json!({"type": "message_delta", "usage": {"output_tokens": 42}}));
        assert_eq!((claude.input, claude.output, claude.cached), (Some(105), Some(42), Some(100)));
        assert_eq!(read(json!({"usage": null})), Tokens::default());
    }

    #[test]
    fn sums_add_up_and_an_unknown_price_is_not_zero() {
        let usage = Usage::new(file());
        for r in [row("a", Some(100)), row("a", None), row("b", Some(7)), Row { error: "x".into(), status: 502, ..row("b", Some(0)) }] {
            usage.add(r);
        }
        usage.flush();
        let report = usage.report(&Filter { days: 1, ..Default::default() }).unwrap();
        assert_eq!((report.total.requests, report.total.errors, report.total.cost_nano, report.total.unknown), (4, 1, 107, 1));
        assert_eq!((report.total.input, report.total.output, report.by_day.len()), (40, 20, 1));
        let only = usage.report(&Filter { days: 30, app: Some("b".into()), ..Default::default() }).unwrap();
        assert_eq!((only.total.requests, only.total.cost_nano), (2, 7));
        // By the hour for today, by the day for longer; split by what was asked.
        for (days, long) in [(1, 2), (30, 10)] {
            let parts = usage.report(&Filter { days, split: Some("app".into()), ..Default::default() }).unwrap().over_time;
            assert!(parts.iter().all(|p| p.at.len() == long), "{parts:?}");
            let of = |app: &str| parts.iter().filter(|p| p.sum.name == app).fold((0, 0, 0), |n, p| (n.0 + p.sum.requests, n.1 + p.sum.cost_nano, n.2 + p.sum.unknown));
            assert_eq!((of("a"), of("b")), ((2, 100, 1), (2, 7, 0)));
        }
        assert_eq!(report.over_time[0].sum.name, report.by_model[0].name);
        assert_eq!(usage.month_cost_nano("a").unwrap(), 100);
        assert_eq!(usage.recent(1, "", "").unwrap()[0].status, 502);
        assert_eq!([("a", ""), ("b", ""), ("a", "nobody"), ("", "")].map(|(app, provider)| usage.recent(9, app, provider).unwrap().len()), [2, 2, 0, 4]);
        usage.clear().unwrap();
        assert_eq!(usage.report(&Filter { days: 1, ..Default::default() }).unwrap().total, Sum::default());
        assert!(usage.recent(9, "", "").unwrap().is_empty());
    }

    #[test]
    fn a_video_gets_its_price_once_when_it_is_done_and_belongs_to_one_app() {
        let usage = Usage::new(file());
        let job = Job { id: "vid_1".into(), app: "a".into(), provider: "p".into(), upstream_id: "u".into(), poll_url: String::new(), model: "m".into() };
        usage.save_job(&job).unwrap();
        usage.add(Row { job: Some("vid_1".into()), ..row("a", None) });
        usage.settle("vid_1", 500);
        usage.settle("vid_1", 500);
        usage.flush();
        let total = usage.report(&Filter { days: 1, ..Default::default() }).unwrap().total;
        assert_eq!((total.cost_nano, total.unknown), (500, 0));
        assert_eq!(usage.job("vid_1", "a").unwrap(), Some(job));
        assert_eq!(usage.job("vid_1", "b").unwrap(), None);
    }

    #[test]
    fn a_broken_database_is_set_aside() {
        let path = file();
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "this is not a database, it is a text that is long enough to be read as a header....................").unwrap();
        let usage = Usage::new(path.clone());
        usage.add(row("a", Some(1)));
        usage.flush();
        assert_eq!(usage.recent(5, "", "").unwrap().len(), 1);
        assert!(std::fs::read_dir(path.parent().unwrap()).unwrap().any(|f| f.unwrap().file_name().to_string_lossy().contains("broken")));
    }

    #[test]
    fn csv_cells_cannot_become_formulas() {
        let usage = Usage::new(file());
        usage.add(Row { model: "=HYPERLINK(\"x\")".into(), ..row("a", Some(1_500_000_000)) });
        usage.flush();
        let csv = usage.csv().unwrap();
        assert!(csv.contains("\"'=HYPERLINK(\"\"x\"\")\"") && csv.contains(",1.500000000,"), "{csv}");
    }

    #[test]
    fn thinking_that_is_only_in_the_total_is_counted() {
        let mut xai = Tokens::default();
        xai.observe(&serde_json::json!({"usage": {"prompt_tokens": 663, "completion_tokens": 50, "total_tokens": 837}}));
        assert_eq!((xai.input, xai.output), (Some(663), Some(174)));
        let mut usual = Tokens::default();
        usual.observe(&serde_json::json!({"usage": {"prompt_tokens": 10, "completion_tokens": 5, "total_tokens": 15}}));
        assert_eq!(usual.output, Some(5));
        let mut embeddings = Tokens::default();
        embeddings.observe(&serde_json::json!({"usage": {"prompt_tokens": 8, "total_tokens": 8}}));
        assert_eq!((embeddings.input, embeddings.output), (Some(8), None));
    }
}
