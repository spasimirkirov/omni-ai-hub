//! "Connect with OpenRouter": the user signs in in their own browser and OpenRouter makes a key for
//! this app (OAuth with PKCE, S256). The browser comes back with a one-time code to a page that only
//! this sign-in knows, on this computer; the code and our secret are then exchanged for the key.
//! https://openrouter.ai/docs/guides/overview/auth/oauth

use std::collections::HashMap;
use std::time::Duration;

use axum::extract::Query;
use axum::http::{header, StatusCode, Uri};
use axum::response::{Html, IntoResponse, Response};
use axum::Router;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use tokio::sync::{mpsc, oneshot};

pub const KEYS_URL: &str = "https://openrouter.ai/api/v1/auth/keys";
/// Long enough to make an account. The code itself lives 10 minutes from the moment it is given.
pub const WAIT: Duration = Duration::from_secs(20 * 60);

pub struct SignIn {
    /// The page to open in the browser.
    pub url: String,
    verifier: String,
    /// The code, or None when the user said no.
    answers: mpsc::Receiver<Option<String>>,
    /// Dropped with the sign-in: the page on this computer closes.
    _open: oneshot::Sender<()>,
}

fn secret() -> String {
    URL_SAFE_NO_PAD.encode(rand::random::<[u8; 32]>())
}

fn page(status: StatusCode, title: &str, text: &str) -> Response {
    let html = format!(
        "<!doctype html><html lang=\"en\"><meta charset=\"utf-8\"><title>Omni AI Hub</title>\
         <style>body{{margin:0;min-height:100vh;display:grid;place-items:center;font:18px/1.6 system-ui,sans-serif;color-scheme:light dark}}</style>\
         <main><h1>{title}</h1><p>{text}</p></main></html>"
    );
    (status, [(header::CACHE_CONTROL, "no-store"), (header::REFERRER_POLICY, "no-referrer")], Html(html)).into_response()
}

impl SignIn {
    pub async fn begin() -> Result<Self, String> {
        let problem = |e: std::io::Error| format!("The sign-in could not start: {e}");
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.map_err(problem)?;
        let port = listener.local_addr().map_err(problem)?.port();
        let (verifier, state) = (secret(), secret());
        let path = format!("/back/{}", secret());
        let url = url::Url::parse_with_params(
            "https://openrouter.ai/auth",
            [
                ("callback_url", format!("http://localhost:{port}{path}").as_str()),
                ("code_challenge", &URL_SAFE_NO_PAD.encode(Sha256::digest(&verifier))),
                ("code_challenge_method", "S256"),
                ("key_label", "Omni AI Hub"),
                ("state", &state),
            ],
        )
        .expect("a fixed address");
        let (answer, answers) = mpsc::channel(1);
        let back = move |uri: Uri, Query(query): Query<HashMap<String, String>>| async move {
            if uri.path() != path || query.get("state").is_some_and(|s| *s != state) {
                return page(StatusCode::NOT_FOUND, "Nothing here", "This address belongs to Omni AI Hub on this computer.");
            }
            let code = query.get("code").filter(|c| !c.is_empty()).cloned();
            let said = code.is_some();
            let _ = answer.try_send(code);
            if said {
                page(StatusCode::OK, "Done", "You can close this page and go back to Omni AI Hub.")
            } else {
                page(StatusCode::OK, "Not connected", "Nothing was changed. You can close this page.")
            }
        };
        let (open, closed) = oneshot::channel::<()>();
        tokio::spawn(async move {
            let ended = async { drop(closed.await) };
            let _ = axum::serve(listener, Router::new().fallback(back)).with_graceful_shutdown(ended).await;
        });
        Ok(Self { url: url.into(), verifier, answers, _open: open })
    }

    /// Waits for the browser, then gets the key.
    pub async fn key(mut self, client: &reqwest::Client, keys_url: &str, wait: Duration) -> Result<String, String> {
        let code = match tokio::time::timeout(wait, self.answers.recv()).await {
            Ok(Some(Some(code))) => code,
            Ok(_) => return Err("You did not allow it in the browser, so nothing was changed.".into()),
            Err(_) => return Err("Nothing came back from the browser. Try again when you are ready.".into()),
        };
        let body = json!({ "code": code, "code_verifier": self.verifier, "code_challenge_method": "S256" });
        let response = client.post(keys_url).json(&body).timeout(Duration::from_secs(30)).send().await;
        let response = response.map_err(|_| "OpenRouter could not be reached. Check your internet and try again.")?;
        let status = response.status();
        let answer: Value = response.json().await.unwrap_or_default();
        match answer["key"].as_str() {
            Some(key) if status.is_success() && !key.is_empty() => Ok(key.into()),
            // Not its text: it could quote the code.
            _ => Err(format!("OpenRouter gave no key (HTTP {}). Try again.", status.as_u16())),
        }
    }
}

/// A page on this computer a browser comes back to once, with whatever the other side says.
pub struct Back {
    /// The address to give the other side.
    pub address: String,
    answers: mpsc::Receiver<String>,
    _open: oneshot::Sender<()>,
}

impl Back {
    pub async fn open() -> Result<Self, String> {
        let problem = |e: std::io::Error| format!("The sign-in could not start: {e}");
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.map_err(problem)?;
        // Google takes any port of 127.0.0.1 for a desktop program, but only this path by default.
        let address = format!("http://127.0.0.1:{}/back", listener.local_addr().map_err(problem)?.port());
        Ok(Self::with(listener, address, "/back"))
    }

    /// For those who come back only to an address they know: the first of these ports that is free.
    pub async fn open_at(ports: &[u16], path: &'static str) -> Result<Self, String> {
        for port in ports {
            if let Ok(listener) = tokio::net::TcpListener::bind(("127.0.0.1", *port)).await {
                return Ok(Self::with(listener, format!("http://localhost:{port}{path}"), path));
            }
        }
        Err("The sign-in could not start: other programs hold the ports it needs. Use a key instead.".into())
    }

    fn with(listener: tokio::net::TcpListener, address: String, path: &'static str) -> Self {
        let (answer, answers) = mpsc::channel(1);
        let own = address.clone();
        let back = move |uri: Uri| async move {
            let query = uri.query().unwrap_or("");
            if uri.path() != path || !(query.contains("code=") || query.contains("error=")) {
                return page(StatusCode::NOT_FOUND, "Nothing here", "This address belongs to Omni AI Hub on this computer.");
            }
            // The one who waits checks that it belongs to this sign-in.
            let _ = answer.try_send(format!("{own}?{query}"));
            page(StatusCode::OK, "Done", "You can close this page and go back to Omni AI Hub.")
        };
        let (open, closed) = oneshot::channel::<()>();
        tokio::spawn(async move {
            let ended = async { drop(closed.await) };
            let _ = axum::serve(listener, Router::new().fallback(back)).with_graceful_shutdown(ended).await;
        });
        Self { address, answers, _open: open }
    }

    pub async fn wait(&mut self, wait: Duration) -> Result<String, String> {
        match tokio::time::timeout(wait, self.answers.recv()).await {
            Ok(Some(url)) if url.contains("error=") && !url.contains("code=") => Err("You did not allow it in the browser, so nothing was changed.".into()),
            Ok(Some(url)) => Ok(url),
            _ => Err("Nothing came back from the browser. Try again when you are ready.".into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    use axum::{routing::post, Json};

    const SOON: Duration = Duration::from_secs(5);

    fn query(url: &str) -> HashMap<String, String> {
        url::Url::parse(url).unwrap().query_pairs().into_owned().collect()
    }
    fn callback(signin: &SignIn) -> String {
        query(&signin.url).remove("callback_url").expect("an address to come back to")
    }

    /// OpenRouter's side of the exchange: what it was sent, and the answer it gives.
    async fn openrouter(status: u16, answer: Value) -> (String, Arc<Mutex<Vec<Value>>>) {
        let seen: Arc<Mutex<Vec<Value>>> = Arc::default();
        let sent = seen.clone();
        let app = Router::new().route("/keys", post(move |Json(body): Json<Value>| async move {
            sent.lock().unwrap().push(body);
            (StatusCode::from_u16(status).unwrap(), Json(answer))
        }));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/keys", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, app).await });
        (url, seen)
    }

    #[tokio::test]
    async fn the_browser_is_sent_to_openrouter_and_back_to_this_computer() {
        let (one, two) = (SignIn::begin().await.unwrap(), SignIn::begin().await.unwrap());
        assert!(one.url.starts_with("https://openrouter.ai/auth?"));
        let asked = query(&one.url);
        assert_eq!((asked["code_challenge_method"].as_str(), asked["key_label"].as_str()), ("S256", "Omni AI Hub"));
        assert!(asked["callback_url"].starts_with("http://localhost:"));
        assert_ne!(asked["code_challenge"], query(&two.url)["code_challenge"]);
        assert_ne!(url::Url::parse(&callback(&one)).unwrap().path(), url::Url::parse(&callback(&two)).unwrap().path());
    }

    #[tokio::test]
    async fn the_code_and_our_secret_become_the_key() {
        let (keys, seen) = openrouter(200, json!({"key": "sk-or-v1-made-for-us"})).await;
        let signin = SignIn::begin().await.unwrap();
        let (back, asked) = (callback(&signin), query(&signin.url));
        let client = reqwest::Client::new();
        let browser = async { client.get(format!("{back}?code=one-time&state={}", asked["state"])).send().await.unwrap() };
        let (key, page) = tokio::join!(signin.key(&client, &keys, SOON), browser);
        assert_eq!(key.unwrap(), "sk-or-v1-made-for-us");
        assert_eq!(page.status(), 200);
        assert_eq!(page.headers()["cache-control"], "no-store");
        assert!(page.text().await.unwrap().contains("close this page"));
        let sent = seen.lock().unwrap()[0].clone();
        assert_eq!((sent["code"].as_str(), sent["code_challenge_method"].as_str()), (Some("one-time"), Some("S256")));
        let verifier = sent["code_verifier"].as_str().unwrap();
        assert!((43..=128).contains(&verifier.len()), "RFC 7636");
        assert_eq!(URL_SAFE_NO_PAD.encode(Sha256::digest(verifier)), asked["code_challenge"]);
    }

    #[tokio::test]
    async fn a_page_that_does_not_know_the_address_changes_nothing() {
        let (keys, seen) = openrouter(200, json!({"key": "k"})).await;
        let signin = SignIn::begin().await.unwrap();
        let (back, client) = (callback(&signin), reqwest::Client::new());
        let guess = url::Url::parse(&back).unwrap().join("/?code=evil").unwrap();
        let browser = async {
            let guessed = client.get(guess).send().await.unwrap().status();
            (guessed, client.get(format!("{back}?code=evil&state=other")).send().await.unwrap().status())
        };
        let (key, answers) = tokio::join!(signin.key(&client, &keys, Duration::from_millis(700)), browser);
        assert_eq!(answers, (StatusCode::NOT_FOUND, StatusCode::NOT_FOUND));
        assert!(key.unwrap_err().contains("Nothing came back"));
        assert!(seen.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn saying_no_in_the_browser_ends_it_at_once() {
        let (keys, seen) = openrouter(200, json!({"key": "k"})).await;
        let signin = SignIn::begin().await.unwrap();
        let (back, client) = (callback(&signin), reqwest::Client::new());
        let (key, page) = tokio::join!(signin.key(&client, &keys, SOON), client.get(format!("{back}?error=access_denied")).send());
        assert!(page.unwrap().text().await.unwrap().contains("Nothing was changed"));
        assert!(key.unwrap_err().contains("did not allow"));
        assert!(seen.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn a_refused_code_is_said_without_its_text() {
        for (status, answer) in [(403, json!({"error": "zebra"})), (200, json!({"zebra": 1})), (200, json!({"key": ""}))] {
            let (keys, _) = openrouter(status, answer).await;
            let signin = SignIn::begin().await.unwrap();
            let (back, client) = (callback(&signin), reqwest::Client::new());
            let (key, _) = tokio::join!(signin.key(&client, &keys, SOON), client.get(format!("{back}?code=c")).send());
            let problem = key.unwrap_err();
            assert!(problem.contains("OpenRouter gave no key") && !problem.contains("zebra"), "{problem}");
        }
    }
}
