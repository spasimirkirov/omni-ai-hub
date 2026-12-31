//! The chats of the Playground: each is one file on this computer, chats/<start>.json. What is in it
//! is the page's business; here only its name and its times are read, for the list.

use std::path::{Path, PathBuf};

use serde::Serialize;
use serde_json::Value;

use crate::made::is_moment;

#[derive(Debug, Serialize, PartialEq)]
pub struct Entry {
    pub id: String,
    pub name: String,
    /// Milliseconds since 1970.
    pub changed: u64,
}

fn file(dir: &Path, shelf: &str, id: &str) -> Result<PathBuf, String> {
    // It becomes a path.
    if !is_moment(id) {
        return Err("There is no such chat".into());
    }
    Ok(dir.join(shelf).join(format!("{id}.json")))
}

const CHATS: &str = "chats";
pub fn list(dir: &Path) -> Vec<Entry> {
    list_in(dir, CHATS)
}
pub fn read(dir: &Path, id: &str) -> Result<Value, String> {
    read_in(dir, CHATS, id)
}
pub fn save(dir: &Path, id: &str, chat: &Value) -> Result<(), String> {
    save_in(dir, CHATS, id, chat)
}
pub fn delete(dir: &Path, id: &str) -> Result<(), String> {
    delete_in(dir, CHATS, id)
}

/// The newest first. The sessions of the studio (sessions.rs) are kept in the same way, on a shelf of their own.
pub fn list_in(dir: &Path, shelf: &str) -> Vec<Entry> {
    let mut all: Vec<Entry> = std::fs::read_dir(dir.join(shelf)).into_iter().flatten().flatten().filter_map(|entry| {
        let path = entry.path();
        let id = path.file_name()?.to_str()?.strip_suffix(".json").filter(|id| is_moment(id))?.to_string();
        // Only the two fields, however long the chat is.
        #[derive(serde::Deserialize)]
        struct Head {
            #[serde(default)]
            name: String,
            #[serde(default)]
            changed: u64,
        }
        let head: Head = serde_json::from_slice(&std::fs::read(&path).ok()?).ok()?;
        Some(Entry { id, name: head.name, changed: head.changed })
    }).collect();
    all.sort_by(|a, b| b.changed.cmp(&a.changed).then_with(|| b.id.cmp(&a.id)));
    all
}

pub fn read_in(dir: &Path, shelf: &str, id: &str) -> Result<Value, String> {
    let raw = std::fs::read(file(dir, shelf, id)?).map_err(|_| "This chat is not there any more")?;
    serde_json::from_slice(&raw).map_err(|_| "This chat could not be read".into())
}

pub fn save_in(dir: &Path, shelf: &str, id: &str, chat: &Value) -> Result<(), String> {
    let path = file(dir, shelf, id)?;
    let failed = |e: std::io::Error| format!("The chat could not be saved: {e}");
    std::fs::create_dir_all(dir.join(shelf)).map_err(failed)?;
    // Whole or not at all, also when the computer stops in the middle.
    let part = path.with_extension("part");
    std::fs::write(&part, chat.to_string()).map_err(failed)?;
    std::fs::rename(&part, &path).map_err(failed)
}

pub fn delete_in(dir: &Path, shelf: &str, id: &str) -> Result<(), String> {
    match std::fs::remove_file(file(dir, shelf, id)?) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(format!("The chat could not be deleted: {e}")),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn chats_are_kept_listed_and_deleted() {
        let dir = std::env::temp_dir().join(format!("omni-chats-{}", rand::random::<u64>()));
        assert!(list(&dir).is_empty());
        let (old, new) = ("2026-12-30_10-00-00", "2026-12-30_11-00-00");
        save(&dir, old, &json!({"name": "Лисица", "changed": 5, "items": [1]})).unwrap();
        save(&dir, new, &json!({"name": "B", "changed": 2})).unwrap();
        std::fs::write(dir.join("chats/2026-12-30_12-00-00.json"), "broken").unwrap();
        assert_eq!(list(&dir).iter().map(|e| e.name.as_str()).collect::<Vec<_>>(), ["Лисица", "B"]);
        assert_eq!(read(&dir, old).unwrap()["items"], json!([1]));
        for wrong in ["../config", "", "2026-12-30_11-00-0/"] {
            assert!(read(&dir, wrong).is_err() && save(&dir, wrong, &json!({})).is_err() && delete(&dir, wrong).is_err());
        }
        delete(&dir, old).unwrap();
        delete(&dir, old).unwrap();
        assert_eq!(list(&dir).len(), 1);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
