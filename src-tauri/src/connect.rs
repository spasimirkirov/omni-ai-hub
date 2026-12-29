//! How a program gets a key of its own without the user copying one (docs/connect.md): it asks,
//! the window asks the user, and the program fetches the answer.
//!
//! These addresses need no key, so they give nothing away: who we are, and the state of a request
//! to whoever holds its secret. A web page cannot use them (server.rs refuses every Origin).

use std::sync::Mutex;
use std::time::{Duration, Instant};

use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use serde::Serialize;
use serde_json::{json, Value};
use subtle::ConstantTimeEq;
use tokio::sync::Notify;

use crate::config::new_app_key;
use crate::server::{bad_request, error_answer, parse_object, Shared};
use crate::upstream::UpstreamError;

/// Raised only when an older program could not connect any more.
pub const PROTOCOL: u32 = 1;
const PATIENCE: Duration = Duration::from_secs(5 * 60);
const MOST_WAITING: usize = 3;

enum Answer {
    Waiting,
    Allowed { app: String, key: String },
    Denied,
}

struct Request {
    /// What the window calls it. The secret stays between the program and the gateway.
    id: u64,
    secret: String,
    program: String,
    name: String,
    at: Instant,
    answer: Answer,
}

/// A program that waits for the user.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Asking {
    pub id: u64,
    pub program: String,
    pub name: String,
}

#[derive(Default)]
pub struct Requests {
    list: Mutex<Vec<Request>>,
    /// Rings when a program asks: the window comes up.
    pub bell: Notify,
}

impl Requests {
    /// The open ones; those nobody answered in time are gone.
    fn open(&self) -> std::sync::MutexGuard<'_, Vec<Request>> {
        let mut list = self.list.lock().unwrap();
        list.retain(|r| r.at.elapsed() < PATIENCE);
        list
    }

    fn ask(&self, program: String, name: String) -> Result<String, UpstreamError> {
        let mut list = self.open();
        // Pressed twice, or started again: the last one counts.
        list.retain(|r| r.program != program);
        if list.iter().filter(|r| matches!(r.answer, Answer::Waiting)).count() >= MOST_WAITING {
            return Err(UpstreamError::new(429, "Other programs are waiting for an answer in Omni AI Hub.", "too_many_requests", "rate_limit_error"));
        }
        let secret = new_app_key().replacen("omni-", "ask-", 1);
        list.push(Request { id: rand::random::<u32>().into(), secret: secret.clone(), program, name, at: Instant::now(), answer: Answer::Waiting });
        drop(list);
        self.bell.notify_one();
        Ok(secret)
    }

    pub fn waiting(&self) -> Vec<Asking> {
        let list = self.open();
        let waiting = list.iter().filter(|r| matches!(r.answer, Answer::Waiting));
        waiting.map(|r| Asking { id: r.id, program: r.program.clone(), name: r.name.clone() }).collect()
    }

    fn decide(&self, id: u64, answer: Answer) {
        if let Some(request) = self.open().iter_mut().find(|r| r.id == id) {
            request.answer = answer;
        }
    }
    pub fn allow(&self, id: u64, app: String, key: String) {
        self.decide(id, Answer::Allowed { app, key });
    }
    pub fn deny(&self, id: u64) {
        self.decide(id, Answer::Denied);
    }

    /// An answer is given once: after that nobody can fetch the key again.
    fn fetch(&self, secret: &str) -> Value {
        let mut list = self.open();
        let Some(at) = list.iter().position(|r| bool::from(r.secret.as_bytes().ct_eq(secret.as_bytes()))) else {
            return json!({"status": "expired"});
        };
        if matches!(list[at].answer, Answer::Waiting) {
            return json!({"status": "waiting"});
        }
        match list.remove(at).answer {
            Answer::Allowed { app, key } => json!({"status": "allowed", "app_id": app, "api_key": key}),
            _ => json!({"status": "denied"}),
        }
    }

    fn forget(&self, secret: &str) {
        self.open().retain(|r| !bool::from(r.secret.as_bytes().ct_eq(secret.as_bytes())));
    }
}

/// "pal-engine": lowercase letters, digits and dashes.
fn is_program_id(id: &str) -> bool {
    (2..=40).contains(&id.len()) && !id.starts_with('-') && id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

async fn about() -> Response {
    Json(json!({"app": "Omni AI Hub", "version": env!("CARGO_PKG_VERSION"), "connect": PROTOCOL})).into_response()
}

async fn ask(State(state): State<Shared>, raw: Bytes) -> Response {
    let made = parse_object(&raw).and_then(|body| {
        let text = |name: &str| body.get(name).and_then(Value::as_str).unwrap_or("").trim().to_string();
        let (program, name) = (text("id"), text("name"));
        if !is_program_id(&program) {
            return Err(bad_request("\"id\" must be 2 to 40 lowercase letters, digits or dashes.", "invalid_id"));
        }
        let name = crate::programs::known(&program).map(|p| p.name.to_string()).unwrap_or(name);
        if name.is_empty() || name.chars().count() > 60 || name.chars().any(char::is_control) {
            return Err(bad_request("\"name\" must be 1 to 60 characters.", "invalid_name"));
        }
        state.requests.ask(program, name)
    });
    match made {
        Ok(secret) => (StatusCode::ACCEPTED, Json(json!({"request": secret, "expires_in": PATIENCE.as_secs()}))).into_response(),
        Err(error) => error_answer(&error),
    }
}

async fn answer(State(state): State<Shared>, Path(secret): Path<String>) -> Response {
    ([("cache-control", "no-store")], Json(state.requests.fetch(&secret))).into_response()
}

async fn cancel(State(state): State<Shared>, Path(secret): Path<String>) -> StatusCode {
    state.requests.forget(&secret);
    StatusCode::NO_CONTENT
}

pub fn routes() -> Router<Shared> {
    Router::new()
        .route("/connect", get(about).post(ask))
        .route("/connect/{request}", get(answer).delete(cancel))
        .layer(DefaultBodyLimit::max(4096))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_answer_is_given_once_and_only_to_who_asked() {
        let requests = Requests::default();
        let secret = requests.ask("tool".into(), "Tool".into()).unwrap();
        assert_eq!(requests.fetch(&secret)["status"], "waiting");
        assert_eq!(requests.fetch("ask-other")["status"], "expired");
        requests.allow(requests.waiting()[0].id, "tool".into(), "omni-k".into());
        assert!(requests.waiting().is_empty());
        assert_eq!(requests.fetch(&secret), json!({"status": "allowed", "app_id": "tool", "api_key": "omni-k"}));
        assert_eq!(requests.fetch(&secret)["status"], "expired");
    }

    #[test]
    fn asking_again_replaces_the_old_request_and_too_many_programs_are_refused() {
        let requests = Requests::default();
        let first = requests.ask("tool".into(), "Tool".into()).unwrap();
        let second = requests.ask("tool".into(), "Tool".into()).unwrap();
        assert_eq!((requests.waiting().len(), &requests.fetch(&first)["status"]), (1, &json!("expired")));
        requests.ask("b1".into(), "B".into()).unwrap();
        requests.ask("c1".into(), "C".into()).unwrap();
        assert_eq!(requests.ask("d1".into(), "D".into()).unwrap_err().status, 429);
        requests.forget(&second);
        assert!(requests.ask("d1".into(), "D".into()).is_ok());
    }

    #[test]
    fn program_ids_are_plain_words() {
        assert!(is_program_id("pal-engine"));
        for bad in ["", "a", "-a", "Pal", "a b", "a/b", &"a".repeat(41)] {
            assert!(!is_program_id(bad), "{bad}");
        }
    }
}
