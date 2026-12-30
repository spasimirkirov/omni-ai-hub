//! "Sign in with Civitai" and "Sign in with Hugging Face": OAuth with PKCE for a program without a secret of its own.
//! https://developer.civitai.com/site/oauth/ — the tokens of Civitai live an hour and are renewed with a second one,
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

/// A site the user signs in to in the browser.
pub struct Place {
    name: &'static str,
    /// The number of Omni AI Hub there. No secret: it is in every copy of the program.
    client: &'static str,
    site: &'static str,
    path: &'static str,
    /// They come back only to addresses they were told before; Civitai knows these three ports, Hugging Face takes any.
    ports: [u16; 3],
    scope: &'static str,
    /// In the store for keys.
    entry: &'static str,
    pub again: &'static str,
}

/// 4 is "ModelsRead": to look at models and download them, nothing else. Without "offline_access" the
/// sign-in ends after an hour.
pub const CIVITAI: Place = Place {
    name: "Civitai", client: "98ca1b67-c9d6-4c51-983d-3e4991828165", site: "https://auth.civitai.com/api/auth/oauth", path: "/civitai", ports: [17665, 27665, 37665],
    scope: "offline_access 4", entry: "site/civitai-login", again: "Your sign-in to Civitai has ended. Sign in again under Providers › LoRAs.",
};
/// Who it is, and to read public models whose makers ask for something first. Nothing private.
/// https://huggingface.co/docs/hub/oauth
pub const HUGGING_FACE: Place = Place {
    name: "Hugging Face", client: "89b077a5-a8c0-4fe7-abf6-6a236ba8d64b", site: "https://huggingface.co/oauth", path: "/huggingface", ports: [17665, 27665, 37665],
    scope: "openid profile gated-repos", entry: "site/huggingface-login", again: "Your sign-in to Hugging Face has ended. Sign in again under Providers › LoRAs.",
};
/// Renewed a little before it ends.
const EARLY: i64 = 120;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Tokens {
    access: String,
    /// None: the user did not let the Hub stay connected, so the sign-in ends with this token.
    #[serde(default)]
    refresh: Option<String>,
    /// In seconds since 1970.
    until: i64,
    #[serde(default)]
    name: String,
}

pub struct Login {
    place: &'static Place,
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

impl Place {
    fn read(&self, vault: &dyn Vault) -> Option<Tokens> {
        serde_json::from_str(&vault.get(self.entry)?).ok()
    }

    fn keep(&self, vault: &dyn Vault, tokens: &Tokens) -> Result<(), String> {
        vault.set(self.entry, &serde_json::to_string(tokens).map_err(|e| e.to_string())?)
    }

    /// Who is signed in; "" when the name is not known.
    pub fn who(&self, vault: &dyn Vault) -> Option<String> {
        self.read(vault).filter(|t| !t.access.is_empty()).map(|t| t.name)
    }

    /// Nobody signed out, but the site does not know the sign-in any more. An entry without tokens stays to tell it.
    pub fn end(&self, vault: &dyn Vault) {
        let _ = self.keep(vault, &Tokens { access: String::new(), refresh: None, until: 0, name: String::new() });
    }

    pub fn has_ended(&self, vault: &dyn Vault) -> bool {
        self.read(vault).is_some_and(|t| t.access.is_empty())
    }

    pub fn forget(&self, vault: &dyn Vault) {
        vault.delete(self.entry);
    }

    /// The token for now, renewed when it must be. None: nobody is signed in.
    pub async fn token(&self, client: &Client, vault: &dyn Vault) -> Result<Option<String>, String> {
        self.token_at(client, vault, self.site).await
    }

    async fn token_at(&self, client: &Client, vault: &dyn Vault, site: &str) -> Result<Option<String>, String> {
        // Two at once would use up the same token, and the second would end the sign-in.
        static ONE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
        let _one = ONE.lock().await;
        let Some(old) = self.read(vault) else { return Ok(None) };
        if old.access.is_empty() {
            return Err(self.again.into());
        }
        if old.until - EARLY > now() {
            return Ok(Some(old.access));
        }
        let Some(refresh) = &old.refresh else {
            if old.until > now() {
                return Ok(Some(old.access));
            }
            self.end(vault);
            return Err(self.again.into());
        };
        match ask(client, site, &[("grant_type", "refresh_token"), ("refresh_token", refresh), ("client_id", self.client)]).await {
            Ok(answer) => {
                let new = tokens_from(&answer, old.name).ok_or_else(|| format!("{} gave an answer the Hub does not understand.", self.name))?;
                self.keep(vault, &new)?;
                Ok(Some(new.access))
            }
            Err(No { refused: true, .. }) => {
                self.end(vault);
                Err(self.again.into())
            }
            Err(_) => Err(format!("{} does not answer. Look at your internet connection.", self.name)),
        }
    }
}

fn tokens_from(answer: &Value, name: String) -> Option<Tokens> {
    let text = |n: &str| answer[n].as_str().filter(|t| !t.is_empty()).map(String::from);
    Some(Tokens { access: text("access_token")?, refresh: text("refresh_token"), until: now() + answer["expires_in"].as_i64().unwrap_or(3600), name })
}

struct No {
    /// Refused for good; else try later.
    refused: bool,
    /// The reason in the words of the site; never a token.
    said: String,
}

impl From<reqwest::Error> for No {
    fn from(_: reqwest::Error) -> No {
        No { refused: false, said: "no answer".into() }
    }
}

async fn ask(client: &Client, site: &str, form: &[(&str, &str)]) -> Result<Value, No> {
    let body = url::form_urlencoded::Serializer::new(String::new()).extend_pairs(form).finish();
    let answer = client.post(format!("{site}/token")).header("content-type", "application/x-www-form-urlencoded").body(body).timeout(Duration::from_secs(30)).send().await?;
    let status = answer.status();
    let said: Value = answer.json().await.unwrap_or_default();
    if status.is_success() {
        return Ok(said);
    }
    let why = said["error_description"].as_str().or(said["error"].as_str()).unwrap_or("no reason given");
    Err(No { refused: matches!(status.as_u16(), 400 | 401), said: format!("{}: {}", status.as_u16(), why.chars().take(200).collect::<String>()) })
}

impl Login {
    pub async fn begin(place: &'static Place) -> Result<Login, String> {
        let back = Back::open_at(&place.ports, place.path).await?;
        let (verifier, state) = (secret(), secret());
        let url = url::Url::parse_with_params(&format!("{}/authorize", place.site), [
            ("response_type", "code"), ("client_id", place.client), ("redirect_uri", &back.address), ("scope", place.scope), ("state", &state),
            ("code_challenge", &URL_SAFE_NO_PAD.encode(Sha256::digest(&verifier))), ("code_challenge_method", "S256"),
        ]).expect("a fixed address");
        Ok(Login { place, url: url.into(), back, verifier, state })
    }

    /// Waits for the browser and keeps what the site gives.
    pub async fn finish(self, client: &Client, vault: &dyn Vault, wait: Duration) -> Result<(), String> {
        let site = self.place.site;
        self.finish_at(client, vault, wait, site).await
    }

    async fn finish_at(mut self, client: &Client, vault: &dyn Vault, wait: Duration, site: &str) -> Result<(), String> {
        let came = url::Url::parse(&self.back.wait(wait).await?).map_err(|e| e.to_string())?;
        let said = |name: &str| came.query_pairs().find(|(k, _)| k == name).map(|(_, v)| v.into_owned()).unwrap_or_default();
        if said("state") != self.state {
            return Err("What came back does not belong to this sign-in. Try again.".into());
        }
        if said("code").is_empty() {
            return Err(format!("{} did not let the Hub in ({}).", self.place.name, if said("error").is_empty() { "no reason given".into() } else { said("error") }));
        }
        let form = [("grant_type", "authorization_code"), ("code", &said("code")), ("code_verifier", &self.verifier), ("client_id", self.place.client), ("redirect_uri", &self.back.address)];
        let answer = ask(client, site, &form).await.map_err(|no| format!("{} did not finish the sign-in ({}). Try again, or use a key.", self.place.name, no.said))?;
        let mut tokens = tokens_from(&answer, String::new()).ok_or_else(|| format!("{} finished the sign-in but gave no token. Try again, or use a key.", self.place.name))?;
        // Only to show who it is: without it the sign-in is good too.
        if let Ok(answer) = client.get(format!("{site}/userinfo")).bearer_auth(&tokens.access).timeout(Duration::from_secs(15)).send().await {
            let me: Value = answer.json().await.unwrap_or_default();
            tokens.name = ["preferred_username", "username", "name"].iter().find_map(|n| me[n].as_str()).unwrap_or_default().into();
        }
        self.place.keep(vault, &tokens)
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
        let login = Login::begin(&CIVITAI).await.unwrap();
        let asked: HashMap<String, String> = url::Url::parse(&login.url).unwrap().query_pairs().into_owned().collect();
        assert_eq!((asked["scope"].as_str(), asked["code_challenge_method"].as_str()), ("offline_access 4", "S256"));
        assert!(CIVITAI.ports.iter().any(|p| asked["redirect_uri"] == format!("http://localhost:{p}/civitai")));
        let browser = client.get(format!("{}?code=once&state={}", asked["redirect_uri"].replace("localhost", "127.0.0.1"), asked["state"])).send();
        let (done, _) = tokio::join!(login.finish_at(&client, &vault, Duration::from_secs(5), &site), browser);
        done.unwrap();
        assert_eq!(CIVITAI.who(&vault).as_deref(), Some("ann"));
        assert_eq!(URL_SAFE_NO_PAD.encode(Sha256::digest(&seen.lock().unwrap()[0]["code_verifier"])), asked["code_challenge"]);
        assert_eq!(CIVITAI.token_at(&client, &vault, &site).await.unwrap().as_deref(), Some("a1"));
        CIVITAI.keep(&vault, &Tokens { until: now() + 5, ..CIVITAI.read(&vault).unwrap() }).unwrap();
        // Two at once renew it one time.
        let (one, two) = tokio::join!(CIVITAI.token_at(&client, &vault, &site), CIVITAI.token_at(&client, &vault, &site));
        assert_eq!((one.unwrap().as_deref(), two.unwrap().as_deref()), (Some("a2"), Some("a2")));
        assert_eq!((seen.lock().unwrap().len(), CIVITAI.read(&vault).unwrap().refresh.as_deref(), CIVITAI.who(&vault).as_deref()), (2, Some("r2"), Some("ann")));
    }

    #[tokio::test]
    async fn hugging_face_is_asked_only_to_read_and_kept_apart() {
        let login = Login::begin(&HUGGING_FACE).await.unwrap();
        let asked: HashMap<String, String> = url::Url::parse(&login.url).unwrap().query_pairs().into_owned().collect();
        assert!(login.url.starts_with("https://huggingface.co/oauth/authorize?") && asked["redirect_uri"].ends_with("/huggingface"));
        assert_eq!(asked["scope"], "openid profile gated-repos");
        let vault = MemoryVault::with(&[]);
        HUGGING_FACE.end(&vault);
        assert_eq!((HUGGING_FACE.has_ended(&vault), CIVITAI.has_ended(&vault)), (true, false));
    }

    #[tokio::test]
    async fn without_leave_to_stay_it_is_good_until_it_ends() {
        let mut tokens = tokens_from(&json!({"access_token": "a", "expires_in": 60}), String::new()).unwrap();
        let (vault, client) = (MemoryVault::with(&[]), Client::new());
        CIVITAI.keep(&vault, &tokens).unwrap();
        assert_eq!(CIVITAI.token(&client, &vault).await.unwrap().as_deref(), Some("a"));
        tokens.until = now() - 1;
        CIVITAI.keep(&vault, &tokens).unwrap();
        assert_eq!((CIVITAI.token(&client, &vault).await, CIVITAI.who(&vault), CIVITAI.has_ended(&vault)), (Err(CIVITAI.again.into()), None, true));
        CIVITAI.forget(&vault);
        assert_eq!((CIVITAI.token(&client, &vault).await, CIVITAI.has_ended(&vault)), (Ok(None), false));
    }

    #[tokio::test]
    async fn only_a_refusal_ends_the_sign_in() {
        let old = Tokens { access: "a".into(), refresh: Some("r".into()), until: 0, name: String::new() };
        for (status, stays) in [(503, true), (400, false)] {
            let ((site, _), vault) = (civitai(status).await, MemoryVault::with(&[]));
            CIVITAI.keep(&vault, &old).unwrap();
            assert!(CIVITAI.token_at(&Client::new(), &vault, &site).await.is_err());
            assert_eq!((CIVITAI.who(&vault).is_some(), CIVITAI.has_ended(&vault)), (stays, !stays), "{status}");
        }
        assert_eq!(CIVITAI.token(&Client::new(), &MemoryVault::with(&[])).await, Ok(None));
    }
}
