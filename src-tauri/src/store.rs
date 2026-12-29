//! Where the setup lives: config.json (no secrets), read again whenever it changes, and the keys
//! from the system's own key store. The app and the Pal Engine server share both.
//!
//! Coming from LM API Manager (0.5.0 and before): its provider list and keys are copied once. The
//! old file and the old keys stay as they are, so an older version keeps working.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use serde_json::Value;

use crate::config::{normalize_models, parse_providers, sha256_hex, Config, Provider, FILE_VERSION};
use crate::vault::Vault;

/// The folder of the setup and the statistics, and where an older version may have left its own.
pub struct Home {
    pub dir: PathBuf,
    /// Provider lists of older versions, newest first.
    pub old_files: Vec<PathBuf>,
    /// The name keys are saved under. A home of its own (OMNI_HUB_HOME) gets its own keys too.
    pub key_service: String,
}

const KEY_SERVICE: &str = "OmniAIHub";

fn default_dir() -> PathBuf {
    let env = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from);
    if cfg!(windows) {
        env("APPDATA").or_else(|| env("USERPROFILE")).unwrap_or_else(|| ".".into()).join("OmniAIHub")
    } else if cfg!(target_os = "macos") {
        env("HOME").unwrap_or_else(|| ".".into()).join("Library/Application Support/OmniAIHub")
    } else {
        env("XDG_CONFIG_HOME")
            .or_else(|| env("HOME").map(|h| h.join(".config")))
            .unwrap_or_else(|| ".".into())
            .join("omni-ai-hub")
    }
}

fn separate(dir: PathBuf, old_files: Vec<PathBuf>) -> Home {
    let key_service = format!("{KEY_SERVICE}-{}", &sha256_hex(&dir.to_string_lossy())[..8]);
    Home { dir, old_files, key_service }
}

impl Home {
    pub fn find() -> Home {
        if let Some(dir) = std::env::var_os("OMNI_HUB_HOME").filter(|v| !v.is_empty()) {
            return separate(dir.into(), vec![]);
        }
        // The old name of the same thing; its folder may hold an old list.
        if let Some(dir) = std::env::var_os("LM_PROVIDER_HOME").filter(|v| !v.is_empty()) {
            let dir = PathBuf::from(dir);
            return separate(dir.clone(), vec![dir.join("providers.json")]);
        }
        let old_files = std::env::var_os("APPDATA")
            .map(|dir| PathBuf::from(dir).join("PalEngine"))
            .map(|dir| ["lm-api-manager", "lm-open-ai-provider"].map(|name| dir.join(name).join("providers.json")).to_vec())
            .unwrap_or_default();
        Home { dir: default_dir(), old_files, key_service: KEY_SERVICE.into() }
    }

    pub fn config_path(&self) -> PathBuf {
        self.dir.join("config.json")
    }
    /// Engines and models: many gigabytes, so not in the part of the profile Windows copies between computers.
    pub fn local_dir(&self) -> PathBuf {
        match std::env::var_os("LOCALAPPDATA").filter(|_| cfg!(windows) && self.key_service == KEY_SERVICE) {
            Some(dir) => PathBuf::from(dir).join("OmniAIHub"),
            None => self.dir.join("local"),
        }
    }
    pub fn usage_path(&self) -> PathBuf {
        self.dir.join("usage.db")
    }
}

/// Why a file gave no setup.
#[derive(Debug)]
enum Unread {
    /// It is there but did not open: another program holds it, or it may not be read. What is in it
    /// is not known, so nothing may be saved over it.
    Busy(String),
    /// It opened, and what is in it is not a setup.
    Broken(String),
}

fn read_json(path: &Path) -> Result<Option<Value>, Unread> {
    let mut tries = 0;
    loop {
        return match std::fs::read(path) {
            Ok(raw) => match serde_json::from_slice::<Value>(&raw) {
                Ok(data) if data["providers"].is_array() => Ok(Some(data)),
                _ => Err(Unread::Broken(format!("{} could not be read", path.display()))),
            },
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
            // An antivirus or a backup lets go of it in a moment.
            Err(_) if tries < 3 => {
                tries += 1;
                std::thread::sleep(std::time::Duration::from_millis(40));
                continue;
            }
            Err(error) => Err(Unread::Busy(format!("{} cannot be opened: {error}", path.display()))),
        };
    }
}

/// A file that cannot be read is kept as config.broken-<number>.json before a save replaces it.
fn keep_broken_file(path: &Path) -> std::io::Result<()> {
    match read_json(path) {
        Ok(_) => return Ok(()),
        Err(Unread::Busy(problem)) => return Err(std::io::Error::other(problem)),
        Err(Unread::Broken(_)) => {}
    }
    let kept = path.with_file_name(format!("config.broken-{}.json", rand::random::<u32>()));
    crate::warn!("The setup could not be read; kept as {}", kept.display());
    std::fs::copy(path, kept).map(|_| ())
}

/// Atomic: a running server never reads a half-written file.
pub fn save_config(config: &Config, path: &Path) -> Result<(), String> {
    let fail = |e: std::io::Error| format!("Could not save the setup: {e}");
    let dir = path.parent().unwrap_or(Path::new("."));
    std::fs::create_dir_all(dir).map_err(fail)?;
    if let Ok(Some(data)) = read_json(path) {
        if data.get("version").and_then(Value::as_u64).unwrap_or(0) > FILE_VERSION {
            return Err("The setup was saved by a newer version of Omni AI Hub. Update this one to change it.".into());
        }
    }
    keep_broken_file(path).map_err(fail)?;
    let tmp = dir.join(format!(".config-{}.json", rand::random::<u64>()));
    let text = serde_json::to_string_pretty(&config.to_json()).map_err(|e| e.to_string())?;
    std::fs::write(&tmp, text).and_then(|_| std::fs::rename(&tmp, path)).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        fail(e)
    })
}

/// The setup of an older version, or None when there is none. Its keys are copied, never moved.
/// An error when there is one that does not open now: starting without it would lose it for good.
fn from_old_version(old_files: &[PathBuf], vault: &dyn Vault) -> Result<Option<Config>, Unread> {
    let mut data = None;
    for file in old_files {
        match read_json(file) {
            Ok(None) => continue,
            Ok(found) => {
                data = found;
                break;
            }
            Err(Unread::Broken(problem)) => crate::warn!("An old provider list was not taken over: {problem}"),
            Err(busy) => return Err(busy),
        }
    }
    let Some(data) = data else { return Ok(None) };
    let mut config = Config { providers: parse_providers(&data), ..Config::default() };
    config.pending_keys = config.providers.iter().map(|p| p.id.clone()).collect();
    copy_old_keys(&mut config, vault);
    Ok(Some(config))
}

/// Copies the keys still waiting; returns whether any arrived. A provider without a key in the old
/// place needs none (LM Studio), so it does not wait.
fn copy_old_keys(config: &mut Config, vault: &dyn Vault) -> bool {
    let before = config.pending_keys.len();
    config.pending_keys.retain(|id| {
        if vault.get(id).is_some() {
            return false;
        }
        let Some(key) = vault.old_key(id) else { return false };
        // Read back: only a key that is really there counts as copied.
        vault.set(id, &key).is_err() || vault.get(id).as_deref() != Some(key.as_str())
    });
    config.pending_keys.len() != before
}

type Stamp = Option<(SystemTime, u64)>;

struct Loaded {
    stamp: Option<Stamp>,
    config: Arc<Config>,
    keys: HashMap<String, String>,
    problem: Option<String>,
    /// A provider has no key though it needs one: the key store may have been locked, so look again.
    keys_again: Option<Instant>,
}

/// How often a missing key is looked for again. Not more often: a locked store may ask the user.
const KEYS_AGAIN: Duration = Duration::from_secs(60);

pub struct Store {
    path: PathBuf,
    old_files: Vec<PathBuf>,
    vault: Arc<dyn Vault>,
    loaded: Mutex<Loaded>,
    /// One change at a time: read, change, write.
    writing: Mutex<()>,
}

impl Store {
    pub fn new(vault: Arc<dyn Vault>, path: PathBuf, old_files: Vec<PathBuf>) -> Self {
        let loaded = Loaded { stamp: None, config: Arc::default(), keys: HashMap::new(), problem: None, keys_again: None };
        Store { path, old_files, vault, loaded: Mutex::new(loaded), writing: Mutex::new(()) }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
    pub fn vault(&self) -> &dyn Vault {
        self.vault.as_ref()
    }

    fn stamp(&self) -> Stamp {
        std::fs::metadata(&self.path).ok().and_then(|m| Some((m.modified().ok()?, m.len())))
    }

    /// The setup and what is wrong with it. An error when it cannot be known now.
    fn read(&self) -> Result<(Config, Option<String>), String> {
        Ok(match read_json(&self.path) {
            Ok(Some(data)) => {
                let mut config = Config::parse(&data);
                if !config.pending_keys.is_empty() && copy_old_keys(&mut config, self.vault()) {
                    let _ = save_config(&config, &self.path);
                }
                (config, None)
            }
            Ok(None) => match from_old_version(&self.old_files, self.vault()) {
                Err(Unread::Busy(problem) | Unread::Broken(problem)) => return Err(problem),
                Ok(Some(config)) => {
                    crate::info!("Took over {} providers from the older version", config.providers.len());
                    let problem = save_config(&config, &self.path).err();
                    (config, problem)
                }
                Ok(None) => (Config::default(), None),
            },
            Err(Unread::Broken(problem)) => (Config::default(), Some(problem)),
            Err(Unread::Busy(problem)) => return Err(problem),
        })
    }

    /// Reads the file and the keys again when the file changed.
    pub fn refresh(&self) {
        let mut loaded = self.loaded.lock().unwrap();
        if loaded.stamp != Some(self.stamp()) || loaded.keys_again.is_some_and(|at| at <= Instant::now()) {
            self.reload(&mut loaded);
        }
    }

    fn reload(&self, loaded: &mut Loaded) {
        // Before reading: what is saved while it is being read is then read next time.
        let stamp = self.stamp();
        let (config, problem) = match self.read() {
            Ok(found) => found,
            Err(problem) => {
                // What was known stays in force, and the next request tries again.
                loaded.stamp = None;
                loaded.problem = Some(problem);
                return;
            }
        };
        loaded.stamp = Some(stamp);
        loaded.keys = config.providers.iter().filter_map(|p| Some((p.id.clone(), self.vault.get(&p.id)?))).collect();
        let waiting = config.providers.iter().any(|p| !p.key_optional() && !loaded.keys.contains_key(&p.id));
        loaded.keys_again = waiting.then(|| Instant::now() + KEYS_AGAIN);
        loaded.config = Arc::new(config);
        loaded.problem = problem;
        crate::logging::set_secrets(loaded.keys.values().cloned().collect());
    }

    pub fn config(&self) -> Arc<Config> {
        self.refresh();
        self.loaded.lock().unwrap().config.clone()
    }

    /// Why the setup could not be read, when it could not.
    pub fn problem(&self) -> Option<String> {
        self.refresh();
        self.loaded.lock().unwrap().problem.clone()
    }

    /// Changes the newest saved setup, so nothing another window or program saved is lost.
    /// Keys change before this is called: the reload that follows reads them.
    pub fn update<T>(&self, change: impl FnOnce(&mut Config) -> Result<T, String>) -> Result<T, String> {
        let _writing = self.writing.lock().unwrap();
        let (mut config, _) = self.read().map_err(|problem| format!("Nothing was changed. {problem}"))?;
        let result = change(&mut config)?;
        save_config(&config, &self.path)?;
        self.reload(&mut self.loaded.lock().unwrap());
        Ok(result)
    }

    pub fn key(&self, id: &str) -> String {
        self.loaded.lock().unwrap().keys.get(id).cloned().unwrap_or_default()
    }

    pub fn all_keys(&self) -> Vec<String> {
        self.loaded.lock().unwrap().keys.values().cloned().collect()
    }

    pub fn provider(&self, id: &str) -> Option<Provider> {
        self.config().provider(id).cloned()
    }

    /// Once, for a provider that had no ticks before 0.3.1: tick all its known models for chat.
    pub fn migrate_legacy_ticks(&self, provider_id: &str, model_ids: &[String]) -> bool {
        let ids: Vec<Value> = model_ids.iter().filter(|m| !m.is_empty()).map(|m| Value::String(m.clone())).collect();
        !ids.is_empty()
            && self
                .update(|config| {
                    let provider = config.providers.iter_mut().find(|p| p.id == provider_id && p.legacy_all_chat && p.models.is_empty());
                    let provider = provider.ok_or("nothing to migrate")?;
                    provider.models = normalize_models(&Value::Array(ids));
                    provider.legacy_all_chat = false;
                    Ok(())
                })
                .is_ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vault::MemoryVault;
    use serde_json::json;

    fn provider(id: &str) -> Provider {
        Provider {
            id: id.into(),
            name: id.into(),
            base_url: format!("https://{id}.com/v1"),
            kind: "llm".into(),
            preset: "custom".into(),
            ..Default::default()
        }
    }

    fn folder() -> PathBuf {
        let dir = std::env::temp_dir().join(format!("omni-test-{}", rand::random::<u64>()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_setup_of_0_5_0_is_copied_with_its_keys_and_left_as_it_was() {
        let dir = folder();
        let old = dir.join("providers.json");
        let text = json!({"version": 2, "providers": [
            {"id": "groq", "name": "Groq", "base_url": "https://api.groq.com/openai/v1", "preset": "groq",
             "models": [{"id": "whisper", "services": ["stt"]}]},
            {"id": "lms", "name": "LM Studio", "base_url": "http://localhost:1234/v1", "preset": "lmstudio-local", "models": []}
        ]})
        .to_string();
        std::fs::write(&old, &text).unwrap();
        let vault = Arc::new(MemoryVault::with(&[]).with_old(&[("groq", "gsk-old-key")]));
        let store = Store::new(vault.clone(), dir.join("config.json"), vec![dir.join("missing.json"), old.clone()]);
        let config = store.config();
        assert_eq!(config.providers.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(), ["groq", "lms"]);
        assert_eq!(config.providers[0].models[0].services, ["stt"]);
        assert_eq!(store.key("groq"), "gsk-old-key");
        assert!(config.pending_keys.is_empty());
        assert_eq!(std::fs::read_to_string(&old).unwrap(), text);
        assert_eq!(vault.old_key("groq").as_deref(), Some("gsk-old-key"));
        assert!(!std::fs::read_to_string(dir.join("config.json")).unwrap().contains("gsk-old"));
        // Only once: what is deleted later does not come back from the old place.
        store.update(|c| { c.providers.clear(); Ok(()) }).unwrap();
        assert!(Store::new(vault, dir.join("config.json"), vec![old]).config().providers.is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_key_that_could_not_be_copied_is_tried_again() {
        let dir = folder();
        let old = dir.join("providers.json");
        std::fs::write(&old, json!({"version": 2, "providers": [
            {"id": "groq", "name": "Groq", "base_url": "https://api.groq.com/openai/v1", "preset": "groq", "models": []}]}).to_string()).unwrap();
        let vault = Arc::new(MemoryVault::with(&[]).with_old(&[("groq", "gsk-old-key")]));
        vault.refuse(true);
        let path = dir.join("config.json");
        assert_eq!(Store::new(vault.clone(), path.clone(), vec![old]).config().pending_keys, ["groq"]);
        vault.refuse(false);
        let store = Store::new(vault, path, vec![]);
        assert!(store.config().pending_keys.is_empty());
        assert_eq!(store.key("groq"), "gsk-old-key");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_broken_setup_is_kept_aside_and_a_newer_one_is_never_replaced() {
        let dir = folder();
        let path = dir.join("config.json");
        for broken in ["[1]", "{\"providers\": [{\"id\": \"mine\""] {
            std::fs::write(&path, broken).unwrap();
            let store = Store::new(Arc::new(MemoryVault::default()), path.clone(), vec![]);
            assert!(store.problem().is_some() && store.config().providers.is_empty());
            assert_eq!(std::fs::read_to_string(&path).unwrap(), broken, "reading changes nothing");
            store.update(|c| { c.providers.push(provider("a")); Ok(()) }).unwrap();
            assert!(store.problem().is_none() && store.config().providers.len() == 1);
        }
        let kept = std::fs::read_dir(&dir).unwrap().filter(|f| f.as_ref().unwrap().file_name().to_string_lossy().contains("broken")).count();
        assert_eq!(kept, 2);
        let newer = json!({"version": FILE_VERSION + 1, "providers": []}).to_string();
        std::fs::write(&path, &newer).unwrap();
        let store = Store::new(Arc::new(MemoryVault::default()), path.clone(), vec![]);
        assert!(store.update(|_| Ok(())).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), newer);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn two_programs_see_each_others_changes() {
        let dir = folder();
        let vault = Arc::new(MemoryVault::with(&[("a", "sk-aaaaaaaaaaaa")]));
        let (one, two) = (
            Store::new(vault.clone(), dir.join("config.json"), vec![]),
            Store::new(vault, dir.join("config.json"), vec![]),
        );
        assert!(two.config().providers.is_empty());
        one.update(|c| { c.providers.push(provider("a")); Ok(()) }).unwrap();
        two.update(|c| { c.providers.push(provider("b")); Ok(()) }).unwrap();
        assert_eq!((one.config().providers.len(), two.config().providers.len()), (2, 2));
        assert_eq!(one.key("a"), "sk-aaaaaaaaaaaa");
        assert!(one.update(|c| { c.providers.clear(); Err::<(), _>("no".to_string()) }).is_err());
        assert_eq!(one.config().providers.len(), 2);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn old_lists_without_ticks_are_flagged_and_migrated_once() {
        let dir = folder();
        let old = dir.join("providers.json");
        std::fs::write(&old, json!({"providers": [
            {"id": "ds", "name": "DeepSeek", "base_url": "https://api.deepseek.com/v1", "preset": "deepseek"}]}).to_string()).unwrap();
        let store = Store::new(Arc::new(MemoryVault::default()), dir.join("config.json"), vec![old]);
        assert!(store.config().providers[0].legacy_all_chat);
        assert!(store.migrate_legacy_ticks("ds", &["deepseek-chat".into()]));
        let after = store.config();
        assert!(!after.providers[0].legacy_all_chat);
        assert_eq!(after.providers[0].models[0].id, "deepseek-chat");
        assert!(!store.migrate_legacy_ticks("ds", &["other".into()]));
        let _ = std::fs::remove_dir_all(dir);
    }

    /// A folder in the place of the file: it is there, and it does not open.
    #[test]
    fn a_setup_that_does_not_open_is_not_replaced_and_the_last_one_stays_in_force() {
        let dir = std::env::temp_dir().join(format!("omni-busy-{}", rand::random::<u64>()));
        let path = dir.join("config.json");
        let provider = |id: &str| Provider { id: id.into(), name: id.into(), base_url: "http://localhost:1/v1".into(), kind: "llm".into(), preset: "custom".into(), ..Default::default() };
        save_config(&Config { providers: vec![provider("a")], ..Default::default() }, &path).unwrap();
        let store = Store::new(Arc::new(MemoryVault::default()), path.clone(), vec![]);
        assert_eq!(store.config().providers.len(), 1);
        let aside = dir.join("aside.json");
        std::fs::rename(&path, &aside).unwrap();
        std::fs::create_dir(&path).unwrap();
        assert_eq!(store.config().providers.len(), 1);
        assert!(store.problem().is_some());
        assert!(store.update(|c| { c.providers.push(provider("b")); Ok(()) }).is_err());
        std::fs::remove_dir(&path).unwrap();
        std::fs::rename(&aside, &path).unwrap();
        store.update(|c| { c.providers.push(provider("b")); Ok(()) }).unwrap();
        assert_eq!(store.config().providers.len(), 2);
        assert!(store.problem().is_none());
    }

    #[test]
    fn an_old_list_that_does_not_open_is_waited_for() {
        let dir = std::env::temp_dir().join(format!("omni-oldbusy-{}", rand::random::<u64>()));
        let old = dir.join("providers.json");
        std::fs::create_dir_all(&old).unwrap();
        let store = Store::new(Arc::new(MemoryVault::default()), dir.join("config.json"), vec![old.clone()]);
        assert!(store.problem().is_some() && store.update(|_| Ok(())).is_err());
        std::fs::remove_dir(&old).unwrap();
        std::fs::write(&old, json!({"providers": [{"id": "a", "name": "A", "base_url": "http://localhost:1/v1", "preset": "custom", "models": ["m"]}]}).to_string()).unwrap();
        assert_eq!(store.config().providers.len(), 1);
    }
}
