//! What the user set up: providers, model names of their own (aliases), apps and settings.
//! Reading and checking only; the file itself and the keys are in store.rs. No key is ever here.

use std::net::IpAddr;

use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use url::{Host, Url};

use crate::presets::{preset_for, preset_services, Preset};

/// Every kind of model, in the order they are shown.
pub const SERVICES: [&str; 10] =
    ["chat", "vision", "reasoning", "tts", "images", "stt", "embeddings", "rerank", "decision", "video"];
/// What Pal Engine knows: with --serve only these are listed.
pub const PAL_SERVICES: [&str; 5] = ["chat", "vision", "tts", "images", "stt"];
/// Written by this version. A file with a higher number belongs to a newer one: never saved over.
pub const FILE_VERSION: u64 = 3;
pub const DEFAULT_PORT: u16 = 16664;
/// The longest key the Credential Manager holds (2560 bytes as UTF-16).
pub const MAX_KEY_CHARS: usize = 1200;

/// What a model costs, in micro-dollars per million tokens (whole numbers: sums stay exact).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Price {
    #[serde(rename = "in")]
    pub input: u64,
    #[serde(rename = "out", default)]
    pub output: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cached: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ModelEntry {
    pub id: String,
    pub services: Vec<String>,
    /// Typed by the user: wins over what the catalog says.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub price: Option<Price>,
    /// Added by hand: the provider does not list it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub manual: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Provider {
    pub id: String,
    pub name: String,
    pub base_url: String,
    #[serde(rename = "type", default = "default_type")]
    pub kind: String,
    #[serde(default = "default_preset")]
    pub preset: String,
    /// Ticked models. Only these are given to apps.
    #[serde(default)]
    pub models: Vec<ModelEntry>,
    /// A provider saved before 0.3.1 with no ticks (it meant "all models, as chat").
    #[serde(default)]
    pub legacy_all_chat: bool,
    /// The user agreed to send the key over plain http to a computer in the home network.
    #[serde(default)]
    pub allow_key_over_http: bool,
}

fn default_type() -> String {
    "llm".into()
}

fn default_preset() -> String {
    "custom".into()
}

impl Provider {
    pub fn preset(&self) -> Option<&'static Preset> {
        preset_for(&self.preset)
    }

    pub fn model_services(&self, model_id: &str) -> Option<&[String]> {
        self.models.iter().find(|m| m.id == model_id).map(|m| m.services.as_slice())
    }

    pub fn adapter(&self) -> &'static str {
        self.preset().map(|p| p.adapter).unwrap_or("")
    }

    pub fn key_optional(&self) -> bool {
        self.preset().map(|p| p.key_optional).unwrap_or(true)
    }

    /// Plain http to a computer other than this one: a key may cross the network in clear text.
    pub fn is_http_remote(&self) -> bool {
        Url::parse(&self.base_url)
            .map(|url| url.scheme() == "http" && host_kind(&url) != HostKind::Loopback)
            .unwrap_or(false)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HostKind {
    Loopback,
    /// A home or office network: private and link-local addresses, CGNAT (Tailscale), ".local".
    Private,
    Public,
}

fn ip_kind(ip: IpAddr) -> HostKind {
    match ip {
        IpAddr::V4(v4) => {
            let [a, b, ..] = v4.octets();
            if v4.is_loopback() {
                HostKind::Loopback
            } else if v4.is_private() || v4.is_link_local() || (a == 100 && (64..128).contains(&b)) {
                HostKind::Private
            } else {
                HostKind::Public
            }
        }
        IpAddr::V6(v6) => {
            if v6.is_loopback() {
                HostKind::Loopback
            } else if let Some(v4) = v6.to_ipv4_mapped() {
                ip_kind(IpAddr::V4(v4))
            } else {
                let first = v6.segments()[0];
                // fc00::/7 unique local, fe80::/10 link-local
                if (first & 0xfe00) == 0xfc00 || (first & 0xffc0) == 0xfe80 {
                    HostKind::Private
                } else {
                    HostKind::Public
                }
            }
        }
    }
}

pub fn host_kind(url: &Url) -> HostKind {
    match url.host() {
        Some(Host::Ipv4(ip)) => ip_kind(IpAddr::V4(ip)),
        Some(Host::Ipv6(ip)) => ip_kind(IpAddr::V6(ip)),
        Some(Host::Domain(name)) => {
            let name = name.trim_end_matches('.').to_ascii_lowercase();
            if name == "localhost" {
                HostKind::Loopback
            } else if !name.contains('.')
                || [".local", ".lan", ".home.arpa", ".internal"].iter().any(|s| name.ends_with(s))
            {
                // A computer name ("laptop") or a home-network name.
                HostKind::Private
            } else {
                HostKind::Public
            }
        }
        None => HostKind::Public,
    }
}

/// https everywhere; plain http only for this computer and the home network (a server there
/// rarely has a certificate). Never http to the internet.
pub fn normalize_base_url(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim().trim_end_matches('/').to_string();
    let url = Url::parse(&trimmed).map_err(|_| "The address must start with https:// or http://".to_string())?;
    if !matches!(url.scheme(), "https" | "http") || url.host().is_none() {
        return Err("The address must start with https:// or http://".into());
    }
    if url.scheme() == "http" && host_kind(&url) == HostKind::Public {
        return Err("Internet addresses must use https:// (http:// only for this computer or your home network)".into());
    }
    if url.query().is_some() || url.fragment().is_some() || !url.username().is_empty() || url.password().is_some() {
        return Err("The address must not contain a query, a fragment or a user name and password".into());
    }
    Ok(trimmed)
}

fn id_pattern() -> Regex {
    Regex::new(r"^[a-z0-9][a-z0-9-]{0,39}$").unwrap()
}

pub fn slugify(name: &str) -> String {
    let lower = name.to_lowercase();
    let slug = Regex::new(r"[^a-z0-9]+").unwrap().replace_all(&lower, "-");
    let slug = slug.trim_matches('-');
    let cut: String = slug.chars().take(40).collect();
    let cut = cut.trim_matches('-').to_string();
    if cut.is_empty() { "provider".into() } else { cut }
}

pub fn unique_id(name: &str, taken: &[String]) -> String {
    let base = slugify(name);
    let mut candidate = base.clone();
    let mut n = 2;
    while taken.iter().any(|t| t == &candidate) {
        let suffix = format!("-{n}");
        let keep: String = base.chars().take(40 - suffix.len()).collect();
        candidate = format!("{keep}{suffix}");
        n += 1;
    }
    candidate
}

/// Valid, ordered services; vision always comes with chat; nothing left means chat.
pub fn normalize_services(raw: &[String]) -> Vec<String> {
    let mut wanted: Vec<&str> = SERVICES.iter().copied().filter(|s| raw.iter().any(|r| r == s)).collect();
    // Seeing and thinking are things a chat model does.
    if (wanted.contains(&"vision") || wanted.contains(&"reasoning")) && !wanted.contains(&"chat") {
        wanted.push("chat");
    }
    let ordered: Vec<String> = SERVICES.iter().filter(|s| wanted.contains(s)).map(|s| s.to_string()).collect();
    if ordered.is_empty() { vec!["chat".into()] } else { ordered }
}

/// The registered models from the file. The old format was a plain list of ids: chat models.
pub fn normalize_models(raw: &Value) -> Vec<ModelEntry> {
    let mut models: Vec<ModelEntry> = Vec::new();
    for item in raw.as_array().map(|a| a.as_slice()).unwrap_or(&[]) {
        let (id, services) = match item {
            Value::String(id) => (id.clone(), vec!["chat".to_string()]),
            Value::Object(map) => match map.get("id").and_then(Value::as_str) {
                Some(id) => {
                    let services: Vec<String> = map
                        .get("services")
                        .and_then(Value::as_array)
                        .map(|a| a.iter().filter_map(|v| v.as_str().map(String::from)).collect())
                        .unwrap_or_default();
                    (id.to_string(), normalize_services(&services))
                }
                None => continue,
            },
            _ => continue,
        };
        let id = id.trim().to_string();
        if !id.is_empty() && !models.iter().any(|m| m.id == id) {
            let price = item.get("price").and_then(|p| serde_json::from_value(p.clone()).ok());
            let manual = item.get("manual").and_then(Value::as_bool).unwrap_or(false);
            models.push(ModelEntry { id, services, price, manual });
        }
    }
    models
}

pub fn validate_provider(mut provider: Provider) -> Result<Provider, String> {
    if !id_pattern().is_match(&provider.id) {
        return Err(format!("Invalid provider id: {:?}", provider.id));
    }
    provider.name = provider.name.trim().to_string();
    if provider.name.is_empty() {
        return Err("The provider needs a name".into());
    }
    if provider.kind != "llm" {
        return Err(format!("Unsupported provider type: {}", provider.kind));
    }
    if preset_for(&provider.preset).is_none() {
        provider.preset = "custom".into();
    }
    provider.base_url = normalize_base_url(&provider.base_url)?;
    let models = serde_json::to_value(&provider.models).unwrap_or(Value::Null);
    provider.models = normalize_models(&models);
    if !provider.is_http_remote() {
        provider.allow_key_over_http = false;
    }
    Ok(provider)
}

/// The providers of a config.json, or of a providers.json from before Omni AI Hub. Entries that
/// make no sense are left out.
pub fn parse_providers(data: &Value) -> Vec<Provider> {
    let old_file = data.get("version").and_then(Value::as_u64).unwrap_or(1) < 2;
    let mut providers: Vec<Provider> = Vec::new();
    for entry in data.get("providers").and_then(Value::as_array).map(|a| a.as_slice()).unwrap_or(&[]) {
        let text = |key: &str, default: &str| entry.get(key).and_then(Value::as_str).unwrap_or(default).to_string();
        let candidate = Provider {
            id: text("id", ""),
            name: text("name", ""),
            base_url: text("base_url", ""),
            kind: text("type", "llm"),
            preset: text("preset", "custom"),
            models: normalize_models(entry.get("models").unwrap_or(&Value::Null)),
            legacy_all_chat: false,
            allow_key_over_http: entry.get("allow_key_over_http").and_then(Value::as_bool).unwrap_or(false),
        };
        let Ok(mut provider) = validate_provider(candidate) else { continue };
        let legacy_flag = entry.get("legacy_all_chat").and_then(Value::as_bool).unwrap_or(false);
        if provider.models.is_empty() && preset_services(&provider.preset).contains(&"chat") && (legacy_flag || old_file) {
            provider.legacy_all_chat = true;
        }
        if providers.iter().any(|p| p.id == provider.id) {
            continue;
        }
        providers.push(provider);
    }
    providers
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AliasTarget {
    /// "<provider>/<model>"
    pub model: String,
    #[serde(default = "one")]
    pub weight: u32,
}

fn one() -> u32 {
    1
}

/// A model name of the user's own, with the models that answer to it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Alias {
    pub name: String,
    /// true: spread requests by weight; false: the first that works, in order.
    #[serde(default)]
    pub spread: bool,
    pub targets: Vec<AliasTarget>,
}

pub fn validate_alias(mut alias: Alias, providers: &[Provider]) -> Result<Alias, String> {
    alias.name = alias.name.trim().to_string();
    if !Regex::new(r"^[A-Za-z0-9][A-Za-z0-9._:/\[\]-]{0,99}$").unwrap().is_match(&alias.name) {
        return Err("A name uses letters, digits and . _ - : / only".into());
    }
    if alias.name.split_once('/').is_some_and(|(prefix, _)| providers.iter().any(|p| p.id == prefix)) {
        return Err("This name already means a model of one of your providers".into());
    }
    let mut seen = std::collections::HashSet::new();
    alias.targets.retain(|t| t.model.split_once('/').is_some_and(|(p, m)| !p.is_empty() && !m.is_empty()) && seen.insert(t.model.clone()));
    alias.targets.iter_mut().for_each(|t| t.weight = t.weight.clamp(1, 100));
    if alias.targets.is_empty() {
        return Err("Choose at least one model".into());
    }
    Ok(alias)
}

/// A program that uses the hub, with its own key and what it may do. None means everything.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct AppEntry {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub key_sha256: String,
    #[serde(default = "yes")]
    pub enabled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub services: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub models: Option<Vec<String>>,
    /// Micro-dollars a calendar month; requests with an unknown price do not count.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub monthly_limit: Option<u64>,
    /// The program that connected by itself (connect.rs), such as "pal-engine".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub program: Option<String>,
}

fn yes() -> bool {
    true
}

impl AppEntry {
    pub fn allows_service(&self, service: &str) -> bool {
        self.services.as_ref().is_none_or(|list| list.iter().any(|s| s == service))
    }
    pub fn allows_model(&self, model: &str) -> bool {
        self.models.as_ref().is_none_or(|list| list.iter().any(|m| m == model))
    }
}

pub fn sha256_hex(text: &str) -> String {
    Sha256::digest(text.as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}

/// "omni-" and 32 random bytes.
pub fn new_app_key() -> String {
    use base64::Engine;
    use rand::RngCore;
    let mut bytes = [0u8; 32];
    rand::rngs::OsRng.fill_bytes(&mut bytes);
    format!("omni-{}", base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes))
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Settings {
    #[serde(default = "default_port")]
    pub port: u16,
    /// "system", "light" or "dark"
    #[serde(default = "default_theme")]
    pub theme: String,
    /// The first-run screens were finished or skipped.
    #[serde(default)]
    pub welcomed: bool,
    /// Look once a day for new prices (prices.rs).
    #[serde(default = "yes")]
    pub update_prices: bool,
    /// Look once a day for a new version of the app (update.rs).
    #[serde(default = "yes")]
    pub look_for_updates: bool,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

fn default_port() -> u16 {
    DEFAULT_PORT
}

fn default_theme() -> String {
    "system".into()
}

impl Default for Settings {
    fn default() -> Self {
        Settings { port: DEFAULT_PORT, theme: default_theme(), welcomed: false, update_prices: true, look_for_updates: true, extra: Map::new() }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Config {
    pub providers: Vec<Provider>,
    pub aliases: Vec<Alias>,
    pub apps: Vec<AppEntry>,
    pub settings: Settings,
    /// Providers whose key could not be copied from the old place yet.
    pub pending_keys: Vec<String>,
    /// Fields a newer version added: kept as they are.
    pub extra: Map<String, Value>,
}

const KNOWN_FIELDS: [&str; 6] = ["version", "providers", "aliases", "apps", "settings", "pending_keys"];

fn list<T: serde::de::DeserializeOwned>(data: &Value, key: &str) -> Vec<T> {
    let items = data.get(key).and_then(Value::as_array).cloned().unwrap_or_default();
    items.into_iter().filter_map(|item| serde_json::from_value(item).ok()).collect()
}

impl Config {
    pub fn parse(data: &Value) -> Config {
        let providers = parse_providers(data);
        let aliases = list::<Alias>(data, "aliases").into_iter().filter_map(|a| validate_alias(a, &providers).ok()).collect();
        let extra = data.as_object().map(|map| {
            map.iter().filter(|(k, _)| !KNOWN_FIELDS.contains(&k.as_str())).map(|(k, v)| (k.clone(), v.clone())).collect()
        });
        Config {
            aliases,
            apps: list(data, "apps"),
            settings: data.get("settings").and_then(|s| serde_json::from_value(s.clone()).ok()).unwrap_or_default(),
            pending_keys: list(data, "pending_keys"),
            extra: extra.unwrap_or_default(),
            providers,
        }
    }

    pub fn to_json(&self) -> Value {
        let mut map = self.extra.clone();
        map.insert("version".into(), FILE_VERSION.into());
        map.insert("providers".into(), serde_json::to_value(&self.providers).unwrap_or_default());
        map.insert("aliases".into(), serde_json::to_value(&self.aliases).unwrap_or_default());
        map.insert("apps".into(), serde_json::to_value(&self.apps).unwrap_or_default());
        map.insert("settings".into(), serde_json::to_value(&self.settings).unwrap_or_default());
        if !self.pending_keys.is_empty() {
            map.insert("pending_keys".into(), serde_json::to_value(&self.pending_keys).unwrap_or_default());
        }
        Value::Object(map)
    }

    pub fn provider(&self, id: &str) -> Option<&Provider> {
        self.providers.iter().find(|p| p.id == id)
    }
    pub fn alias(&self, name: &str) -> Option<&Alias> {
        self.aliases.iter().find(|a| a.name == name)
    }
}

/// What the settings window may show of a key: its last four characters.
pub fn key_hint(key: &str) -> String {
    let chars: Vec<char> = key.chars().collect();
    if chars.len() >= 8 {
        format!("••••{}", chars[chars.len() - 4..].iter().collect::<String>())
    } else if chars.is_empty() {
        String::new()
    } else {
        "••••".into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn provider(id: &str, url: &str) -> Provider {
        Provider {
            id: id.into(),
            name: id.into(),
            base_url: url.into(),
            kind: "llm".into(),
            preset: "custom".into(),
            ..Default::default()
        }
    }

    #[test]
    fn https_everywhere_http_only_at_home() {
        assert_eq!(normalize_base_url(" https://api.x.com/v1/ ").unwrap(), "https://api.x.com/v1");
        for ok in [
            "http://127.0.0.1:1234/v1",
            "http://localhost:11434/v1",
            "http://[::1]:1234",
            "http://192.168.1.20:1234/v1",
            "http://10.0.0.5:11434/v1",
            "http://172.20.1.1:8000",
            "http://100.101.102.103:1234/v1",
            "http://laptop:1234/v1",
            "http://gaming-pc.local:1234/v1",
            "http://[fd12::1]:1234",
        ] {
            assert!(normalize_base_url(ok).is_ok(), "{ok}");
        }
        for bad in [
            "http://api.openai.com/v1",
            "http://8.8.8.8/v1",
            "http://172.32.0.1",
            "ftp://x.com",
            "https://x.com/v1?key=1",
            "https://user:pw@x.com",
            "not a url",
        ] {
            assert!(normalize_base_url(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn http_remote_is_only_plain_http_off_this_computer() {
        assert!(provider("a", "http://192.168.1.20:1234/v1").is_http_remote());
        assert!(!provider("a", "http://127.0.0.1:1234/v1").is_http_remote());
        assert!(!provider("a", "https://192.168.1.20/v1").is_http_remote());
    }

    #[test]
    fn ids_are_unique_slugs() {
        assert_eq!(slugify("My  Groq!"), "my-groq");
        assert_eq!(slugify("***"), "provider");
        let taken = vec!["groq".to_string(), "groq-2".to_string()];
        assert_eq!(unique_id("Groq", &taken), "groq-3");
    }

    #[test]
    fn vision_brings_chat_and_old_plain_lists_are_chat() {
        assert_eq!(normalize_services(&["vision".into()]), vec!["chat", "vision"]);
        assert_eq!(normalize_services(&["bogus".into()]), vec!["chat"]);
        let models = normalize_models(&json!(["a", {"id": "b", "services": ["images"]}, "a", 5]));
        assert_eq!(models.len(), 2);
        assert_eq!(models[0].services, vec!["chat"]);
        assert_eq!(models[1].services, vec!["images"]);
    }

    #[test]
    fn key_hint_shows_the_last_four_only() {
        assert_eq!(key_hint("sk-1234567890abcd"), "••••abcd");
        assert_eq!(key_hint("short"), "••••");
        assert_eq!(key_hint(""), "");
    }

    #[test]
    fn a_config_survives_reading_and_writing_with_unknown_fields() {
        let data = json!({
            "version": 3,
            "providers": [{"id": "a", "name": "A", "base_url": "https://a.com/v1",
                "models": [{"id": "m", "services": ["reasoning"], "price": {"in": 5, "out": 7}, "manual": true}]}],
            "aliases": [{"name": "fast", "targets": [{"model": "a/m"}, {"model": "a/m"}, {"model": "bad"}]},
                        {"name": "a/x", "targets": [{"model": "a/m"}]}, {"name": "none", "targets": []}],
            "apps": [{"id": "x", "name": "X", "key_sha256": "00"}, {"broken": 1}],
            "settings": {"port": 5000, "later": true},
            "future": {"x": 1}
        });
        let config = Config::parse(&data);
        assert_eq!(config.providers[0].models[0].services, ["chat", "reasoning"]);
        assert_eq!(config.providers[0].models[0].price, Some(Price { input: 5, output: 7, cached: None }));
        assert_eq!(config.aliases.len(), 1, "a name that means a provider's model, or nothing, is no alias");
        assert_eq!(config.aliases[0].targets, [AliasTarget { model: "a/m".into(), weight: 1 }]);
        assert!(config.apps.len() == 1 && config.apps[0].enabled && config.apps[0].allows_service("video"));
        let written = config.to_json();
        assert_eq!((&written["future"]["x"], &written["settings"]["later"]), (&json!(1), &json!(true)));
        assert_eq!(Config::parse(&written), config);
    }

    #[test]
    fn app_keys_are_long_and_never_the_same() {
        let (a, b) = (new_app_key(), new_app_key());
        assert!(a.starts_with("omni-") && a.len() == 48 && a != b);
        assert_eq!(sha256_hex("abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }
}
