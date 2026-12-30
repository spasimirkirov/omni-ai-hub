//! "Sign in with Civitai": OAuth with PKCE for a program without a secret of its own.
//! https://developer.civitai.com/site/oauth/ — the tokens live an hour and are renewed with a second one,
//! which is good for one use only.

use std::time::Duration;

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::signin::Back;
use crate::vault::Vault;

/// The number of Omni AI Hub at Civitai. No secret: it is in every copy of the program.
const CLIENT: &str = "3296cbc2-5d50-461c-b932-af046dbc58b1";
const SITE: &str = "https://auth.civitai.com/api/auth/oauth";
/// Civitai comes back only to addresses it was told before, to the letter.
const PORTS: [u16; 3] = [17665, 27665, 37665];
/// "ModelsRead": to look at models and download them, nothing else.
const SCOPE: &str = "4";
const KEY: &str = "site/civitai-login";
/// Renewed a little before it ends.
const EARLY: i64 = 120;
pub const AGAIN: &str = "Your sign-in to Civitai has ended. Sign in again under Providers › LoRAs.";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Tokens {
    access: String,
    refresh: String,
    /// In seconds since 1970.
    until: i64,
    #[serde(default)]
    name: String,
}

pub struct Login {
    pub url: String,
    back: Back,
    verifier: String,
    state: String,
}

fn secret() -> String {
    URL_SAFE_NO_PAD.encode(rand::random::<[u8; 32]>())
}

fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

fn read(vault: &dyn Vault) -> Option<Tokens> {
    serde_json::from_str(&vault.get(KEY)?).ok()
}

fn keep(vault: &dyn Vault, tokens: &Tokens) -> Result<(), String> {
    vault.set(KEY, &serde_json::to_string(tokens).map_err(|e| e.to_string())?)
}

/// Who is signed in; "" when the name is not known.
pub fn who(vault: &dyn Vault) -> Option<String> {
    read(vault).map(|t| t.name)
}

pub fn forget(vault: &dyn Vault) {
    vault.delete(KEY);
}

fn tokens_from(answer: &Value, name: String) -> Option<Tokens> {
    let text = |n: &str| answer[n].as_str().filter(|t| !t.is_empty()).map(String::from);
    Some(Tokens { access: text("access_token")?, refresh: text("refresh_token")?, until: now() + answer["expires_in"].as_i64().unwrap_or(3600), name })
}

/// Err(true): it was refused for good; Err(false): try later.
async fn ask(client: &Client, site: &str, form: &[(&str, &str)]) -> Result<Value, bool> {
    let body = url::form_urlencoded::Serializer::new(String::new()).extend_pairs(form).finish();
    let answer = client.post(format!("{site}/token")).header("content-type", "application/x-www-form-urlencoded").body(body).timeout(Duration::from_secs(30)).send().await.map_err(|_| false)?;
    let good = answer.status().is_success();
    let refused = matches!(answer.status().as_u16(), 400 | 401);
    let said: Value = answer.json().await.map_err(|_| false)?;
    if good { Ok(said) } else { Err(refused) }
}

impl Login {
    pub async fn begin() -> Result<Login, String> {
        let back = Back::open_at(&PORTS, "/civitai").await?;
        let (verifier, state) = (secret(), secret());
        let url = url::Url::parse_with_params(&format!("{SITE}/authorize"), [
            ("response_type", "code"), ("client_id", CLIENT), ("redirect_uri", &back.address), ("scope", SCOPE), ("state", &state),
            ("code_challenge", &URL_SAFE_NO_PAD.encode(Sha256::digest(&verifier))), ("code_challenge_method", "S256"),
        ]).expect("a fixed address");
        Ok(Login { url: url.into(), back, verifier, state })
    }

    /// Waits for the browser and keeps what Civitai gives.
    pub async fn finish(self, client: &Client, vault: &dyn Vault, wait: Duration) -> Result<(), String> {
        self.finish_at(client, vault, wait, SITE).await
    }

    async fn finish_at(mut self, client: &Client, vault: &dyn Vault, wait: Duration, site: &str) -> Result<(), String> {
        let came = url::Url::parse(&self.back.wait(wait).await?).map_err(|e| e.to_string())?;
        let said = |name: &str| came.query_pairs().find(|(k, _)| k == name).map(|(_, v)| v.into_owned()).unwrap_or_default();
        if said("state") != self.state {
            return Err("What came back does not belong to this sign-in. Try again.".into());
        }
        let form = [("grant_type", "authorization_code"), ("code", &said("code")), ("code_verifier", &self.verifier), ("client_id", CLIENT), ("redirect_uri", &self.back.address)];
        let answer = ask(client, site, &form).await.map_err(|_| "Civitai did not finish the sign-in. Try again, or use a key.")?;
        let mut tokens = tokens_from(&answer, String::new()).ok_or("Civitai did not finish the sign-in. Try again, or use a key.")?;
        // Only to show who it is: without it the sign-in is good too.
        if let Ok(answer) = client.get(format!("{site}/userinfo")).bearer_auth(&tokens.access).timeout(Duration::from_secs(15)).send().await {
            let me: Value = answer.json().await.unwrap_or_default();
            tokens.name = ["preferred_username", "username", "name"].iter().find_map(|n| me[n].as_str()).unwrap_or_default().into();
        }
        keep(vault, &tokens)
    }
}

/// The token for now, renewed when it must be. None: nobody is signed in.
pub async fn token(client: &Client, vault: &dyn Vault) -> Result<Option<String>, String> {
    token_at(client, vault, SITE).await
}

async fn token_at(client: &Client, vault: &dyn Vault, site: &str) -> Result<Option<String>, String> {
    // Two at once would use up the same token, and the second would end the sign-in.
    static ONE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    let _one = ONE.lock().await;
    let Some(old) = read(vault) else { return Ok(None) };
    if old.until - EARLY > now() {
        return Ok(Some(old.access));
    }
    match ask(client, site, &[("grant_type", "refresh_token"), ("refresh_token", &old.refresh), ("client_id", CLIENT)]).await {
        Ok(answer) => {
            let new = tokens_from(&answer, old.name).ok_or("Civitai gave an answer the Hub does not understand.")?;
            keep(vault, &new)?;
            Ok(Some(new.access))
        }
        Err(true) => {
            forget(vault);
            Err(AGAIN.into())
        }
        Err(false) => Err("Civitai does not answer. Look at your internet connection.".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vault::MemoryVault;
    use axum::{http::StatusCode, routing::{get, post}, Json, Router};
    use serde_json::json;
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex};

    type Seen = Arc<Mutex<Vec<HashMap<String, String>>>>;

    async fn civitai(status: u16) -> (String, Seen) {
        let seen = Seen::default();
        let sent = seen.clone();
        let app = Router::new().route("/token", post(move |body: String| async move {
            let form: HashMap<String, String> = url::form_urlencoded::parse(body.as_bytes()).into_owned().collect();
            let n = { let mut s = sent.lock().unwrap(); s.push(form); s.len() };
            (StatusCode::from_u16(status).unwrap(), Json(json!({"access_token": format!("a{n}"), "refresh_token": format!("r{n}"), "expires_in": 3600})))
        })).route("/userinfo", get(|| async { Json(json!({"preferred_username": "ann"})) }));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, app).await });
        (url, seen)
    }

    #[tokio::test]
    async fn the_browser_comes_back_and_the_tokens_are_kept_and_renewed() {
        let ((site, seen), vault, client) = (civitai(200).await, MemoryVault::with(&[]), Client::new());
        let login = Login::begin().await.unwrap();
        let asked: HashMap<String, String> = url::Url::parse(&login.url).unwrap().query_pairs().into_owned().collect();
        assert_eq!((asked["scope"].as_str(), asked["code_challenge_method"].as_str()), ("4", "S256"));
        assert!(PORTS.iter().any(|p| asked["redirect_uri"] == format!("http://localhost:{p}/civitai")));
        let browser = client.get(format!("{}?code=once&state={}", asked["redirect_uri"].replace("localhost", "127.0.0.1"), asked["state"])).send();
        let (done, _) = tokio::join!(login.finish_at(&client, &vault, Duration::from_secs(5), &site), browser);
        done.unwrap();
        assert_eq!(who(&vault).as_deref(), Some("ann"));
        assert_eq!(URL_SAFE_NO_PAD.encode(Sha256::digest(&seen.lock().unwrap()[0]["code_verifier"])), asked["code_challenge"]);
        assert_eq!(token_at(&client, &vault, &site).await.unwrap().as_deref(), Some("a1"));
        keep(&vault, &Tokens { until: now() + 5, ..read(&vault).unwrap() }).unwrap();
        // Two at once renew it one time.
        let (one, two) = tokio::join!(token_at(&client, &vault, &site), token_at(&client, &vault, &site));
        assert_eq!((one.unwrap().as_deref(), two.unwrap().as_deref()), (Some("a2"), Some("a2")));
        assert_eq!((seen.lock().unwrap().len(), read(&vault).unwrap().refresh.as_str(), who(&vault).as_deref()), (2, "r2", Some("ann")));
    }

    #[tokio::test]
    async fn only_a_refusal_ends_the_sign_in() {
        let old = Tokens { access: "a".into(), refresh: "r".into(), until: 0, name: String::new() };
        for (status, stays) in [(503, true), (400, false)] {
            let ((site, _), vault) = (civitai(status).await, MemoryVault::with(&[]));
            keep(&vault, &old).unwrap();
            assert!(token_at(&Client::new(), &vault, &site).await.is_err());
            assert_eq!(who(&vault).is_some(), stays, "{status}");
        }
        assert_eq!(token(&Client::new(), &MemoryVault::with(&[])).await, Ok(None));
    }
}
