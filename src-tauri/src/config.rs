//! What the user set up: providers, model names of their own (aliases), apps and settings.
//! Reading and checking only; the file itself and the keys are in store.rs. No key is ever here.

use std::collections::BTreeMap;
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
/// What a request can ask for without naming a model, and the name that means "the model in use for it".
const ABILITIES: [(&str, &str); 10] = [
    ("chat", "chat"), ("vision", "vision"), ("images", "image"), ("tts", "tts"), ("stt", "stt"), ("decision", "decision"),
    ("embeddings", "embeddings"), ("rerank", "rerank"), ("video", "video"), (COMPACT, COMPACT),
];
/// Shortening a long conversation (compact.rs). Any chat model can, so it is no kind of model of its own.
pub const COMPACT: &str = "compact";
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
    /// What programs may ask it for.
    pub services: Vec<String>,
    /// What else it can do, switched off under "Models in use": the Hub shows it there, programs do not see it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub off: Vec<String>,
    /// Typed by the user: wins over what the catalog says.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub price: Option<Price>,
    /// Added by hand: the provider does not list it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub manual: bool,
    /// What the provider says about it: "tee" (in a sealed part of the server), "private" (nothing is kept) or "anonymized". "" = it says nothing.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub privacy: String,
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

impl ModelEntry {
    /// Switches it on for these again, or for the first time.
    fn turn_on(&mut self, services: &[String]) {
        self.services.extend(services.iter().cloned());
        self.services = normalize_services(&self.services);
        self.off.retain(|s| !self.services.contains(s));
    }
}

impl Provider {
    /// One that was just got or set up is on, also when it was there and switched off.
    pub fn add_model(&mut self, new: ModelEntry) {
        match self.models.iter_mut().find(|m| m.id == new.id) {
            Some(there) if there.services.is_empty() => there.turn_on(&new.services),
            Some(_) => {}
            None => self.models.push(new),
        }
    }

    pub fn preset(&self) -> Option<&'static Preset> {
        preset_for(&self.preset)
    }

    pub fn model_services(&self, model_id: &str) -> Option<&[String]> {
        self.models.iter().find(|m| m.id == model_id).map(|m| m.services.as_slice())
    }

    pub fn adapter(&self) -> &'static str {
        self.preset().map(|p| p.adapter).unwrap_or("")
    }

    /// On this computer or in the home network: what is asked of it does not go out to the internet.
    pub fn is_local(&self) -> bool {
        Url::parse(&self.base_url).is_ok_and(|url| host_kind(&url) != HostKind::Public)
    }

    /// On this very computer, also when it is named by its address in the home network.
    pub fn is_here(&self) -> bool {
        let Ok(url) = Url::parse(&self.base_url) else { return false };
        // Only an address of this computer can be listened on.
        let ours = |ip: IpAddr| std::net::UdpSocket::bind((ip, 0)).is_ok();
        host_kind(&url) == HostKind::Loopback || match url.host() {
            Some(Host::Ipv4(ip)) => ours(ip.into()),
            Some(Host::Ipv6(ip)) => ours(ip.into()),
            Some(Host::Domain(name)) => std::env::var("COMPUTERNAME").is_ok_and(|me| name.trim_end_matches(".local").eq_ignore_ascii_case(&me)),
            None => false,
        }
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

/// "image" -> "images": the ability a program means by a name.
pub fn ability_named(name: &str) -> Option<&'static str> {
    ABILITIES.iter().find(|(ability, short)| *ability == name || *short == name).map(|(ability, _)| *ability)
}

/// The abilities with the names programs ask for.
pub fn abilities() -> impl Iterator<Item = (&'static str, &'static str)> {
    ABILITIES.into_iter()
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
        let list = |map: &serde_json::Map<String, Value>, key: &str| -> Vec<String> { map.get(key).and_then(Value::as_array).map(|a| a.iter().filter_map(|v| v.as_str().map(String::from)).collect()).unwrap_or_default() };
        let (id, services, off) = match item {
            Value::String(id) => (id.clone(), vec!["chat".to_string()], vec![]),
            Value::Object(map) => match map.get("id").and_then(Value::as_str) {
                Some(id) => {
                    let (services, off) = (list(map, "services"), list(map, "off"));
                    let services = if services.is_empty() && !off.is_empty() { services } else { normalize_services(&services) };
                    let off = SERVICES.iter().filter(|s| off.iter().any(|o| o == *s) && !services.iter().any(|x| x == *s)).map(|s| s.to_string()).collect();
                    (id.to_string(), services, off)
                }
                None => continue,
            },
            _ => continue,
        };
        let id = id.trim().to_string();
        if !id.is_empty() && !models.iter().any(|m| m.id == id) {
            let price = item.get("price").and_then(|p| serde_json::from_value(p.clone()).ok());
            let manual = item.get("manual").and_then(Value::as_bool).unwrap_or(false);
            let privacy = item.get("privacy").and_then(Value::as_str).filter(|p| ["tee", "private", "anonymized"].contains(p)).unwrap_or("").to_string();
            models.push(ModelEntry { id, services, off, price, manual, privacy });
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
    /// Other models in use than everybody's, for each ability.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub uses: Option<BTreeMap<String, Vec<String>>>,
    /// What it has set for itself, for each ability (remembered.rs).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub settings: BTreeMap<String, crate::remembered::Settings>,
    /// The user said it may have models downloaded without a question each time.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub may_get: bool,
    /// The program that connected by itself (connect.rs), such as "pal-engine".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub program: Option<String>,
    /// The servers of shared tools it may use, each with its tools that need no question and how they looked then.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub tools: BTreeMap<String, BTreeMap<String, String>>,
}

fn yes() -> bool {
    true
}

impl AppEntry {
    pub fn allows_service(&self, service: &str) -> bool {
        let service = if service == COMPACT { "chat" } else { service };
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
    /// The first-run screens were finished or skipped.
    #[serde(default)]
    pub welcomed: bool,
    /// Look once a day for new prices (prices.rs).
    #[serde(default = "yes")]
    pub update_prices: bool,
    /// Look once a day for a new version of the app (update.rs).
    #[serde(default = "yes")]
    pub look_for_updates: bool,
    /// One model for each thing on the graphics card (room.rs).
    #[serde(default = "yes")]
    pub make_room: bool,
    /// Every program gets the models in use in the Hub; off, each may have its own (`AppEntry::uses`).
    #[serde(default = "yes")]
    pub one_choice: bool,
    /// Minutes after which voices, hearing and a ComfyUI the Hub started leave the memory when nobody asks for them.
    #[serde(default = "ten")]
    pub rest_minutes: u64,
    /// Threads of the processor a voice or hearing engine may use there.
    #[serde(default = "four")]
    pub speech_threads: u64,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

fn ten() -> u64 {
    10
}

fn four() -> u64 {
    4
}

fn default_port() -> u16 {
    DEFAULT_PORT
}

impl Default for Settings {
    fn default() -> Self {
        Settings { port: DEFAULT_PORT, welcomed: false, update_prices: true, look_for_updates: true, make_room: true, one_choice: true, rest_minutes: ten(), speech_threads: four(), extra: Map::new() }
    }
}

/// Programs or addresses that give models tools (MCP). Added by a person in the window only.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ToolServer {
    pub id: String,
    pub name: String,
    pub on: bool,
    /// Started together with the Hub, not only when it is used.
    pub auto_start: bool,
    /// From our own list: its id there.
    pub ready: String,
    /// What runs on this computer. "uvx", "uv", "npx" and "node" are the Hub's own copies.
    pub program: String,
    pub args: Vec<String>,
    /// Or where it is on the internet.
    pub url: String,
    /// What it is told in its environment, or in the headers of an address. Not secret.
    pub settings: BTreeMap<String, String>,
    /// Names of the secret ones; their values are in the key store.
    pub secrets: Vec<String>,
    /// Tools that may be used without asking, with a mark of how they looked then.
    pub allowed: BTreeMap<String, String>,
    /// Tools models are not shown.
    pub off: Vec<String>,
    /// What it was installed from, when it has settings, and what they are. The secret ones are not here.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub offer: Option<Box<crate::tool_specs::Offer>>,
    pub values: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Config {
    pub providers: Vec<Provider>,
    pub aliases: Vec<Alias>,
    pub apps: Vec<AppEntry>,
    /// For each ability the model that answers when a program names none, then its backups.
    pub uses: BTreeMap<String, Vec<String>>,
    pub settings: Settings,
    pub tools: Vec<ToolServer>,
    /// The copy of ComfyUI the Hub starts when it does not run; "" = none.
    pub comfy_folder: String,
    /// Copies that were found once or shown by the user: the disks need not be searched again.
    pub comfy_places: Vec<String>,
    /// Where the voices and the hearing of speech.rs run: "cpu", "cuda" or "gpu".
    pub runs_on: crate::speech::RunsOn,
    /// What people speak to Whisper: "bg"; empty = found out from the recording.
    pub hearing_language: String,
    /// For each provider the voice of a language: {"kokoro": {"en": "af_heart"}}.
    pub voices: BTreeMap<String, BTreeMap<String, String>>,
    /// Models ComfyUI had when it was looked at; a new one is turned on by itself, one turned off stays off.
    pub comfy_seen: Vec<String>,
    /// What the user said about the LoRAs of ComfyUI, by their names.
    pub loras: BTreeMap<String, crate::comfy_loras::Chosen>,
    /// Another address for the API of Civitai; "" = its own.
    pub civitai_address: String,
    /// The user is 18 and wants to see those for adults.
    pub adult_loras: bool,
    /// Providers whose key could not be copied from the old place yet.
    pub pending_keys: Vec<String>,
    /// Fields a newer version added: kept as they are.
    pub extra: Map<String, Value>,
}

const KNOWN_FIELDS: [&str; 18] = ["version", "providers", "aliases", "apps", "uses", "settings", "local", "tools", "comfy_folder", "comfy_places", "runs_on", "hearing_language", "voices", "comfy_seen", "loras", "adult_loras", "civitai_address", "pending_keys"];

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
        let uses = data.get("uses").and_then(|u| serde_json::from_value(u.clone()).ok());
        let choose = uses.is_none();
        let mut config = Config {
            uses: uses.unwrap_or_default(),
            aliases,
            apps: list(data, "apps"),
            settings: data.get("settings").and_then(|s| serde_json::from_value(s.clone()).ok()).unwrap_or_default(),
            tools: list(data, "tools"),
            comfy_folder: data.get("comfy_folder").and_then(Value::as_str).unwrap_or_default().into(),
            comfy_places: list(data, "comfy_places"),
            runs_on: data.get("runs_on").and_then(|r| serde_json::from_value(r.clone()).ok()).unwrap_or_default(),
            hearing_language: data.get("hearing_language").and_then(Value::as_str).unwrap_or_default().into(),
            voices: data.get("voices").and_then(|v| serde_json::from_value(v.clone()).ok()).unwrap_or_default(),
            comfy_seen: list(data, "comfy_seen"),
            loras: data.get("loras").and_then(|l| serde_json::from_value(l.clone()).ok()).unwrap_or_default(),
            civitai_address: data.get("civitai_address").and_then(Value::as_str).unwrap_or_default().into(),
            adult_loras: data.get("adult_loras").and_then(Value::as_bool).unwrap_or(false),
            pending_keys: list(data, "pending_keys"),
            extra: extra.unwrap_or_default(),
            providers,
        };
        // Saved before there were choices.
        if choose {
            config.fill_uses(None);
        }
        config
    }

    pub fn to_json(&self) -> Value {
        let mut map = self.extra.clone();
        map.insert("version".into(), FILE_VERSION.into());
        map.insert("providers".into(), serde_json::to_value(&self.providers).unwrap_or_default());
        map.insert("aliases".into(), serde_json::to_value(&self.aliases).unwrap_or_default());
        map.insert("apps".into(), serde_json::to_value(&self.apps).unwrap_or_default());
        map.insert("uses".into(), serde_json::to_value(&self.uses).unwrap_or_default());
        map.insert("settings".into(), serde_json::to_value(&self.settings).unwrap_or_default());
        if !self.tools.is_empty() {
            map.insert("tools".into(), serde_json::to_value(&self.tools).unwrap_or_default());
        }
        if !self.comfy_folder.is_empty() {
            map.insert("comfy_folder".into(), self.comfy_folder.clone().into());
        }
        if !self.comfy_places.is_empty() {
            map.insert("comfy_places".into(), serde_json::to_value(&self.comfy_places).unwrap_or_default());
        }
        if !self.runs_on.is_empty() {
            map.insert("runs_on".into(), serde_json::to_value(&self.runs_on).unwrap_or_default());
        }
        if !self.hearing_language.is_empty() {
            map.insert("hearing_language".into(), self.hearing_language.clone().into());
        }
        if !self.voices.is_empty() {
            map.insert("voices".into(), serde_json::to_value(&self.voices).unwrap_or_default());
        }
        if !self.comfy_seen.is_empty() {
            map.insert("comfy_seen".into(), serde_json::to_value(&self.comfy_seen).unwrap_or_default());
        }
        if !self.loras.is_empty() {
            map.insert("loras".into(), serde_json::to_value(&self.loras).unwrap_or_default());
        }
        if !self.civitai_address.is_empty() {
            map.insert("civitai_address".into(), self.civitai_address.clone().into());
        }
        if self.adult_loras {
            map.insert("adult_loras".into(), true.into());
        }
        if !self.pending_keys.is_empty() {
            map.insert("pending_keys".into(), serde_json::to_value(&self.pending_keys).unwrap_or_default());
        }
        Value::Object(map)
    }

    /// The copy in use from now on. The one before stays known: the user can go back to it.
    pub fn use_comfy(&mut self, folder: &str) {
        let before = std::mem::replace(&mut self.comfy_folder, folder.into());
        for place in [before.as_str(), folder] {
            if !place.is_empty() && !self.comfy_places.iter().any(|p| p == place) {
                self.comfy_places.push(place.into());
            }
        }
    }

    /// Turns on what ComfyUI has got since the last look. True when there was something new.
    pub fn comfy_has(&mut self, models: &[(String, Vec<String>)]) -> bool {
        let first = self.comfy_seen.is_empty();
        let new: Vec<_> = models.iter().filter(|(id, _)| !self.comfy_seen.contains(id)).cloned().collect();
        let Some(provider) = self.providers.iter_mut().find(|p| p.preset == crate::comfy::PRESET && p.is_here()).filter(|_| !new.is_empty()) else { return false };
        for (id, services) in new {
            // At the first look nobody knows what the user has turned off.
            if !first && !provider.models.iter().any(|m| m.id == id) {
                provider.models.push(ModelEntry { id: id.clone(), services, ..Default::default() });
            }
            self.comfy_seen.push(id);
        }
        let id = provider.id.clone();
        self.fill_uses(Some(&id));
        true
    }

    pub fn provider(&self, id: &str) -> Option<&Provider> {
        self.providers.iter().find(|p| p.id == id)
    }
    /// The one that is there already, for what makes sense only once: an engine of the Hub itself, or a
    /// free service without an account. Of the others there may be many, each with its own key or address.
    pub fn only_one(&self, preset: &str) -> Option<&Provider> {
        let once = crate::presets::preset_for(preset).is_some_and(|p| matches!(p.category, "own" | "unofficial"));
        self.providers.iter().find(|p| once && p.preset == preset)
    }
    pub fn alias(&self, name: &str) -> Option<&Alias> {
        self.aliases.iter().find(|a| a.name == name)
    }

    /// Is this model ("<provider>/<model>") on for the ability? A chat model can also decide and shorten.
    fn can(&self, model: &str, ability: &str) -> bool {
        let services = model.split_once('/').and_then(|(p, m)| self.provider(p)?.model_services(m));
        services.is_some_and(|s| s.iter().any(|s| s == ability || (matches!(ability, "decision" | COMPACT) && s == "chat")))
    }

    /// Chooses a model for every ability that has none, from one provider or from all: those on this
    /// computer first, those run by strangers last. Never a video (each costs a lot), never a backup.
    pub fn fill_uses(&mut self, provider: Option<&str>) {
        let place = |p: &Provider| match p.preset().map(|preset| preset.category) {
            _ if p.is_local() => 0,
            Some("unofficial") => 2,
            _ => 1,
        };
        let mut from: Vec<&Provider> = self.providers.iter().filter(|p| provider.is_none_or(|id| p.id == id)).collect();
        from.sort_by_key(|p| place(p));
        let first = |ability: &str| {
            from.iter().find_map(|p| p.models.iter().find(|m| m.services.iter().any(|s| s == ability)).map(|m| format!("{}/{}", p.id, m.id)))
        };
        let mut found: Vec<(&str, String)> = abilities()
            .filter(|(ability, _)| *ability != "video" && self.uses.get(*ability).is_none_or(Vec::is_empty))
            .filter_map(|(ability, _)| Some((ability, first(ability)?)))
            .collect();
        let chat = self.uses.get("chat").and_then(|list| list.first()).or(found.iter().find(|(a, _)| *a == "chat").map(|(_, m)| m));
        if chat.is_some_and(|model| self.can(model, "vision")) {
            found.retain(|(ability, _)| *ability != "vision");
        }
        self.uses.extend(found.into_iter().map(|(ability, model)| (ability.to_string(), vec![model])));
    }

    /// Forgets choices that are gone or were turned off.
    pub fn prune_uses(&mut self) {
        let mut uses = std::mem::take(&mut self.uses);
        for (ability, models) in &mut uses {
            models.retain(|m| self.can(m, ability));
        }
        uses.retain(|_, models| !models.is_empty());
        self.uses = uses;
    }

    /// Lets programs ask a model for one ability, or not. It stays in the Hub either way. One the Hub does not
    /// have yet comes with everything it `offers`.
    pub fn switch_model(&mut self, ability: &str, id: &str, on: bool, offers: &[String]) -> Result<(), String> {
        let ability = ability_named(ability).ok_or("Unknown ability")?;
        let (provider, model) = id.split_once('/').filter(|(_, m)| !m.is_empty()).ok_or("Unknown model")?;
        let provider = self.providers.iter_mut().find(|p| p.id == provider).ok_or("This provider was deleted")?;
        // Seeing and thinking are things a chat model does: they go and come back with it.
        let with_it = |s: &str| s == ability || ability == "chat" && matches!(s, "vision" | "reasoning");
        match provider.models.iter_mut().find(|m| m.id == model) {
            Some(entry) if on => {
                let mut back: Vec<String> = entry.off.iter().filter(|s| with_it(s)).cloned().collect();
                back.push(ability.into());
                entry.turn_on(&back);
            }
            Some(entry) => {
                let (gone, left): (Vec<String>, Vec<String>) = std::mem::take(&mut entry.services).into_iter().partition(|s| with_it(s));
                entry.services = left;
                entry.off.extend(gone);
                entry.off = SERVICES.iter().filter(|s| entry.off.iter().any(|o| o == *s)).map(|s| s.to_string()).collect();
            }
            None if on => {
                let services = [offers, &[ability.to_string()]].concat();
                provider.models.push(ModelEntry { id: model.into(), services: normalize_services(&services), ..Default::default() });
            }
            None => {}
        }
        if on && self.uses.get(ability).is_none_or(Vec::is_empty) && ability != "video" && !matches!(ability, "vision" | "decision" | COMPACT) {
            self.uses.insert(ability.into(), vec![id.into()]);
        }
        self.prune_uses();
        Ok(())
    }

    /// The user's choice: the model in use, then its backups. They are turned on for it.
    pub fn use_for(&mut self, ability: &str, models: Vec<String>) -> Result<(), String> {
        let ability = ability_named(ability).ok_or("Unknown ability")?;
        let mut chosen: Vec<String> = Vec::new();
        for id in models {
            let (provider, model) = id.split_once('/').filter(|(_, m)| !m.is_empty()).ok_or("Unknown model")?;
            let provider = self.providers.iter().position(|p| p.id == provider).ok_or("This provider was deleted")?;
            if !self.can(&id, ability) {
                let models = &mut self.providers[provider].models;
                match models.iter_mut().find(|m| m.id == model) {
                    Some(entry) => entry.turn_on(&[if ability == COMPACT { "chat" } else { ability }.to_string()]),
                    None => models.push(ModelEntry { id: model.into(), services: normalize_services(&[ability.into()]), ..Default::default() }),
                }
            }
            if !chosen.contains(&id) {
                chosen.push(id);
            }
        }
        self.uses.insert(ability.into(), chosen);
        Ok(())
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
    fn an_engine_of_the_hub_is_there_only_once() {
        let one = |preset: &str| Provider { id: format!("{preset}-1"), preset: preset.into(), ..Default::default() };
        let config = Config { providers: vec![one("parakeet"), one("openrouter"), one("edge")], ..Default::default() };
        let there = |preset: &str| config.only_one(preset).map(|p| p.id.as_str());
        assert_eq!([there("parakeet"), there("edge"), there("openrouter"), there("piper")], [Some("parakeet-1"), Some("edge-1"), None, None]);
    }

    #[test]
    fn the_copy_of_comfyui_used_before_stays_known() {
        let mut config = Config { comfy_folder: "D:\\portable".into(), ..Default::default() };
        config.use_comfy("C:\\installed");
        config.use_comfy("D:\\portable");
        let config = Config::parse(&config.to_json());
        assert_eq!((config.comfy_folder.as_str(), config.comfy_places.len()), ("D:\\portable", 2));
    }

    #[test]
    fn a_new_model_of_comfyui_is_turned_on_and_one_turned_off_stays_off() {
        let mut config = Config { providers: vec![Provider { id: "comfyui".into(), name: "ComfyUI".into(), kind: "llm".into(), base_url: "http://127.0.0.1:8188".into(), preset: "comfyui".into(), ..Default::default() }], ..Default::default() };
        let has = |ids: &[&str]| ids.iter().map(|id| (id.to_string(), vec!["images".to_string()])).collect::<Vec<_>>();
        let on = |config: &Config| config.providers[0].models.iter().map(|m| m.id.clone()).collect::<Vec<_>>();
        assert!(config.comfy_has(&has(&["a", "b"])) && on(&config).is_empty(), "the first look only remembers");
        let mut config = Config::parse(&config.to_json());
        assert!(config.comfy_has(&has(&["a", "b", "c"])) && !config.comfy_has(&has(&["a", "c"])));
        assert_eq!(on(&config), ["c"]);
        config.providers.clear();
        assert!(!config.comfy_has(&has(&["d"])));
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

    fn with_models(id: &str, preset: &str, models: Value) -> Provider {
        Provider { preset: preset.into(), models: normalize_models(&models), ..provider(id, "http://127.0.0.1:1/v1") }
    }

    #[test]
    fn a_new_provider_fills_only_what_is_empty() {
        let mut config = Config::default();
        config.providers.push(with_models("far", "openai", json!([{"id": "talk", "services": ["chat"]}, {"id": "film", "services": ["video"]}])));
        config.fill_uses(Some("far"));
        assert_eq!(serde_json::to_value(&config.uses).unwrap(), json!({"chat": ["far/talk"]}), "a video is never chosen for the user");
        config.providers.push(with_models("near", "ollama-local", json!([{"id": "eye", "services": ["vision"]}, {"id": "say", "services": ["tts"]}])));
        config.fill_uses(Some("near"));
        assert_eq!(serde_json::to_value(&config.uses).unwrap(), json!({"chat": ["far/talk"], "vision": ["near/eye"], "tts": ["near/say"]}));
    }

    #[test]
    fn an_older_setup_gets_its_choices_once_and_local_ones_first() {
        let mut data = json!({"version": 3, "providers": [
            {"id": "far", "name": "Far", "base_url": "https://a.com/v1", "models": [{"id": "talk", "services": ["chat"]}]},
            {"id": "near", "name": "Near", "base_url": "http://127.0.0.1:1/v1", "preset": "ollama-local", "models": [{"id": "eye", "services": ["chat", "vision"]}]}]});
        let config = Config::parse(&data);
        assert_eq!(serde_json::to_value(&config.uses).unwrap(), json!({"chat": ["near/eye"]}), "vision follows a chat model that sees");
        assert_eq!(Config::parse(&config.to_json()), config);
        data["uses"] = json!({});
        assert!(Config::parse(&data).uses.is_empty(), "nothing chosen stays nothing chosen");
    }

    #[test]
    fn using_a_model_turns_it_on_and_a_gone_one_is_no_choice() {
        let mut config = Config { providers: vec![with_models("a", "custom", json!([{"id": "m", "services": ["chat"]}]))], ..Default::default() };
        config.use_for("vision", vec!["a/m".into(), "a/m".into()]).unwrap();
        config.use_for("decision", vec!["a/m".into()]).unwrap();
        assert_eq!(config.uses["vision"], ["a/m"]);
        assert_eq!(config.providers[0].models[0].services, ["chat", "vision"], "a chat model decides as it is");
        config.use_for("tts", vec!["a/new".into()]).unwrap();
        assert_eq!(config.providers[0].model_services("new").unwrap(), ["tts"]);
        assert!(config.use_for("chat", vec!["b/m".into()]).is_err() && config.use_for("dance", vec![]).is_err());
        config.providers[0].models.remove(0);
        config.prune_uses();
        assert_eq!(serde_json::to_value(&config.uses).unwrap(), json!({"tts": ["a/new"]}));
    }

    #[test]
    fn a_switch_is_for_one_ability() {
        let mut config = Config { providers: vec![with_models("a", "custom", json!([{"id": "m", "services": ["chat", "vision", "reasoning"]}]))], ..Default::default() };
        config.fill_uses(None);
        let services = |c: &Config| c.providers[0].model_services("m").map(<[String]>::to_vec);
        config.switch_model("vision", "a/m", false, &[]).unwrap();
        assert_eq!(services(&config).unwrap(), ["chat", "reasoning"]);
        config.switch_model("chat", "a/m", false, &[]).unwrap();
        assert!(services(&config).unwrap().is_empty() && config.uses.is_empty(), "programs do not see it");
        assert_eq!(config.providers[0].models[0].off, ["chat", "vision", "reasoning"], "the Hub still has it");
        config = Config::parse(&config.to_json());
        config.switch_model("chat", "a/m", true, &[]).unwrap();
        assert_eq!((services(&config).unwrap().len(), config.providers[0].models[0].off.len()), (3, 0), "it comes back whole");
        config.switch_model("image", "a/new", true, &["images".into(), "chat".into(), "dance".into()]).unwrap();
        assert_eq!(config.providers[0].model_services("new").unwrap(), ["chat", "images"], "a new one comes with all it can do");
        assert_eq!(config.uses["images"], ["a/new"], "nothing was chosen yet");
        config.switch_model("images", "a/new", false, &[]).unwrap();
        config.providers[0].add_model(ModelEntry { id: "new".into(), services: vec!["images".into()], ..Default::default() });
        assert_eq!(config.providers[0].model_services("new").unwrap(), ["chat"], "one that does something stays as the user left it");
        assert!(config.switch_model("chat", "none/m", true, &[]).is_err());
    }
}
