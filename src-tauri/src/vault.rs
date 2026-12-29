//! API keys in the system's own key store: Windows Credential Manager, macOS Keychain, or the Linux
//! Secret Service (GNOME Keyring, KWallet). A key is never written to a file, a log or stdout;
//! without a key store the app says so and saves nothing.
//!
//! Names: "OmniAIHub:<provider id>", and "OmniAIHub:app:<app id>" for the keys of the user's apps.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

pub trait Vault: Send + Sync {
    fn get(&self, id: &str) -> Option<String>;
    fn set(&self, id: &str, key: &str) -> Result<(), String>;
    fn delete(&self, id: &str);
    /// The key LM API Manager (0.5.0 and before) saved for a provider. Only read.
    fn old_key(&self, _id: &str) -> Option<String> {
        None
    }
    /// Why keys cannot be saved on this computer, when they cannot.
    fn problem(&self) -> Option<String> {
        None
    }
}

/// In-memory stand-in for tests.
#[derive(Default)]
pub struct MemoryVault {
    keys: Mutex<HashMap<String, String>>,
    old: HashMap<String, String>,
    refusing: AtomicBool,
}

#[allow(dead_code)]
impl MemoryVault {
    pub fn with(keys: &[(&str, &str)]) -> Self {
        let keys = keys.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect();
        MemoryVault { keys: Mutex::new(keys), ..Default::default() }
    }
    pub fn with_old(mut self, keys: &[(&str, &str)]) -> Self {
        self.old = keys.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect();
        self
    }
    pub fn refuse(&self, refusing: bool) {
        self.refusing.store(refusing, Ordering::Relaxed);
    }
}

impl Vault for MemoryVault {
    fn get(&self, id: &str) -> Option<String> {
        self.keys.lock().unwrap().get(id).cloned()
    }
    fn set(&self, id: &str, key: &str) -> Result<(), String> {
        if self.refusing.load(Ordering::Relaxed) {
            return Err("refused".into());
        }
        self.keys.lock().unwrap().insert(id.into(), key.into());
        Ok(())
    }
    fn delete(&self, id: &str) {
        self.keys.lock().unwrap().remove(id);
    }
    fn old_key(&self, id: &str) -> Option<String> {
        self.old.get(id).cloned()
    }
}

/// The key store of this computer. `service` is the first part of every name.
pub struct SystemVault {
    service: String,
}

impl SystemVault {
    pub fn new(service: String) -> Self {
        SystemVault { service }
    }
}

/// Where older versions kept a provider's key: (name, the user name it must have). Python's
/// `keyring` used the plain service name, or "<id>@<service>" for a key it moved aside.
#[cfg(any(windows, test))]
fn old_names(id: &str) -> Vec<(String, Option<String>)> {
    let mut names = vec![(format!("PalEngine.LmApiManager:{id}"), None)];
    for service in ["PalEngine.LmApiManager", "PalEngine.LmOpenAiProvider"] {
        names.push((service.to_string(), Some(id.to_string())));
        names.push((format!("{id}@{service}"), None));
    }
    names
}

#[cfg(windows)]
impl Vault for SystemVault {
    fn get(&self, id: &str) -> Option<String> {
        wincred::read(&format!("{}:{id}", self.service)).map(|(_, key)| key)
    }

    fn set(&self, id: &str, key: &str) -> Result<(), String> {
        if wincred::write(&format!("{}:{id}", self.service), id, key) {
            Ok(())
        } else {
            Err("Windows did not save the key in the Credential Manager".into())
        }
    }

    fn delete(&self, id: &str) {
        wincred::delete(&format!("{}:{id}", self.service));
    }

    fn old_key(&self, id: &str) -> Option<String> {
        old_names(id).into_iter().find_map(|(name, user)| {
            let (found, key) = wincred::read(&name)?;
            user.is_none_or(|u| u == found).then_some(key)
        })
    }
}

#[cfg(not(windows))]
impl SystemVault {
    fn entry(&self, id: &str) -> Result<keyring::Entry, String> {
        keyring::Entry::new(&self.service, id).map_err(|e| {
            crate::warn!("Key store: {e}");
            NO_KEY_STORE.to_string()
        })
    }
}

#[cfg(target_os = "macos")]
const NO_KEY_STORE: &str = "The Keychain did not answer, so keys cannot be saved.";
#[cfg(all(not(windows), not(target_os = "macos")))]
const NO_KEY_STORE: &str =
    "This computer has no key store that is running, so keys cannot be saved. Install and unlock GNOME Keyring or KWallet.";

#[cfg(not(windows))]
impl Vault for SystemVault {
    fn get(&self, id: &str) -> Option<String> {
        self.entry(id).ok()?.get_password().ok().filter(|k| !k.is_empty())
    }

    fn set(&self, id: &str, key: &str) -> Result<(), String> {
        self.entry(id)?.set_password(key).map_err(|e| format!("The key was not saved: {e}"))
    }

    fn delete(&self, id: &str) {
        if let Ok(entry) = self.entry(id) {
            let _ = entry.delete_credential();
        }
    }

    fn problem(&self) -> Option<String> {
        self.entry("check").err()
    }
}

#[cfg(windows)]
mod wincred {
    use windows_sys::Win32::Security::Credentials::{
        CredDeleteW, CredFree, CredReadW, CredWriteW, CREDENTIALW, CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC,
    };

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    unsafe fn from_wide(ptr: *const u16) -> String {
        if ptr.is_null() {
            return String::new();
        }
        let mut len = 0;
        while *ptr.add(len) != 0 {
            len += 1;
        }
        String::from_utf16_lossy(std::slice::from_raw_parts(ptr, len))
    }

    /// (user name, secret) of a generic credential.
    pub fn read(target: &str) -> Option<(String, String)> {
        let name = wide(target);
        let mut credential: *mut CREDENTIALW = std::ptr::null_mut();
        unsafe {
            if CredReadW(name.as_ptr(), CRED_TYPE_GENERIC, 0, &mut credential) == 0 || credential.is_null() {
                return None;
            }
            let c = &*credential;
            let secret = if c.CredentialBlob.is_null() || c.CredentialBlobSize == 0 {
                None
            } else {
                let blob = std::slice::from_raw_parts(c.CredentialBlob, c.CredentialBlobSize as usize);
                if blob.len() % 2 == 0 {
                    let units: Vec<u16> = blob.chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]])).collect();
                    String::from_utf16(&units).ok()
                } else {
                    String::from_utf8(blob.to_vec()).ok()
                }
            };
            let user = from_wide(c.UserName);
            CredFree(credential as *const _);
            secret.filter(|s| !s.is_empty()).map(|s| (user, s))
        }
    }

    pub fn write(target: &str, user: &str, secret: &str) -> bool {
        let mut name = wide(target);
        let mut user = wide(user);
        let mut blob: Vec<u8> = secret.encode_utf16().flat_map(|u| u.to_le_bytes()).collect();
        let ok = unsafe {
            let mut credential: CREDENTIALW = std::mem::zeroed();
            credential.Type = CRED_TYPE_GENERIC;
            credential.TargetName = name.as_mut_ptr();
            credential.UserName = user.as_mut_ptr();
            credential.CredentialBlobSize = blob.len() as u32;
            credential.CredentialBlob = blob.as_mut_ptr();
            credential.Persist = CRED_PERSIST_LOCAL_MACHINE;
            CredWriteW(&credential, 0) != 0
        };
        blob.iter_mut().for_each(|b| *b = 0);
        ok
    }

    pub fn delete(target: &str) {
        let name = wide(target);
        unsafe {
            CredDeleteW(name.as_ptr(), CRED_TYPE_GENERIC, 0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn older_places_are_checked_newest_first() {
        let names = old_names("groq");
        assert_eq!(names[0], ("PalEngine.LmApiManager:groq".to_string(), None));
        assert_eq!(names[1], ("PalEngine.LmApiManager".to_string(), Some("groq".to_string())));
        assert_eq!(names[4], ("groq@PalEngine.LmOpenAiProvider".to_string(), None));
    }

    #[cfg(windows)]
    #[test]
    fn windows_round_trip_and_an_old_key_is_read_but_never_removed() {
        let id = format!("test-{}", rand::random::<u32>());
        let vault = SystemVault::new("OmniAIHub-test".into());
        assert!(vault.get(&id).is_none());
        vault.set(&id, "sk-test-ünïcode-1234").unwrap();
        assert_eq!(vault.get(&id).as_deref(), Some("sk-test-ünïcode-1234"));
        vault.delete(&id);
        assert!(vault.get(&id).is_none() && vault.old_key(&id).is_none());
        let old = format!("PalEngine.LmApiManager:{id}");
        assert!(wincred::write(&old, &id, "sk-old-key-5678"));
        assert_eq!(vault.old_key(&id).as_deref(), Some("sk-old-key-5678"));
        assert!(vault.get(&id).is_none() && wincred::read(&old).is_some());
        wincred::delete(&old);
    }
}
