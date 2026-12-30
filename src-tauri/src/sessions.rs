//! The sessions of the studio (Pictures and Videos in the Playground). The files of one are in its folders
//! (made.rs), so a session is never without them; studio/<start>.json adds its name and how each was made.

use std::path::Path;
use std::time::UNIX_EPOCH;

use base64::Engine as _;
use serde::Serialize;
use serde_json::Value;

use crate::chats::{self, Entry};
use crate::made::{self, is_moment, Copies, KINDS};

const SHELF: &str = "studio";

#[derive(Debug, Serialize)]
pub struct Session {
    /// The newest first.
    pub paths: Vec<String>,
    /// As the page keeps it; null for one that has only files.
    pub kept: Value,
}

/// The newest first. Folders from before there were sessions are sessions without a name; those of a chat are the chat's.
pub fn list(dir: &Path) -> Vec<Entry> {
    let mut all = chats::list_in(dir, SHELF);
    for folder in KINDS.iter().filter_map(|kind| std::fs::read_dir(dir.join("generated").join(kind)).ok()).flatten().flatten() {
        let Some(id) = folder.file_name().to_str().filter(|id| is_moment(id)).map(String::from) else { continue };
        if all.iter().any(|e| e.id == id) || is_of_a_chat(dir, &id) || made::of(dir, &id).is_empty() {
            continue;
        }
        let changed = folder.metadata().ok().and_then(|m| m.modified().ok()).and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_millis() as u64);
        all.push(Entry { id, name: String::new(), changed });
    }
    all.sort_by(|a, b| b.changed.cmp(&a.changed).then_with(|| b.id.cmp(&a.id)));
    all
}

#[derive(Debug, Serialize)]
pub struct Shelf {
    #[serde(flatten)]
    pub entry: Entry,
    /// Of a chat, not of the studio.
    pub chat: bool,
    pub works: Vec<made::Work>,
}

/// Every chat and session in which something was made or given, the newest file first.
pub fn library(dir: &Path) -> Vec<Shelf> {
    let chats = chats::list(dir).into_iter().map(|e| (e, true));
    let mut all: Vec<Shelf> = chats.chain(list(dir).into_iter().map(|e| (e, false)))
        .map(|(entry, chat)| Shelf { works: made::works(dir, &entry.id), entry, chat }).filter(|s| !s.works.is_empty()).collect();
    all.sort_by_key(|s| std::cmp::Reverse(s.works[0].at));
    all
}

fn is_of_a_chat(dir: &Path, id: &str) -> bool {
    dir.join("chats").join(format!("{id}.json")).exists()
}

pub fn read(dir: &Path, id: &str) -> Result<Session, String> {
    if !is_moment(id) {
        return Err("There is no such session".into());
    }
    Ok(Session { paths: made::of(dir, id), kept: chats::read_in(dir, SHELF, id).unwrap_or(Value::Null) })
}

pub fn save(dir: &Path, id: &str, kept: &Value) -> Result<(), String> {
    chats::save_in(dir, SHELF, id, kept)
}

/// A chat with everything made in it, and the pictures it was given as ComfyUI has them. Says which files are gone.
pub fn delete_chat(dir: &Path, id: &str, copies: &Copies) -> Result<Vec<String>, String> {
    let chat = chats::read(dir, id).unwrap_or(Value::Null);
    let gone = made::of(dir, id);
    for path in &gone {
        made::delete(dir, path, copies)?;
    }
    let items = chat["items"].as_array().into_iter().flatten();
    for picture in items.flat_map(|i| ["images", "unseen"].map(|k| &i[k])).filter_map(Value::as_array).flatten().filter_map(Value::as_str) {
        if let Some(raw) = picture.split_once(";base64,").and_then(|(_, code)| base64::engine::general_purpose::STANDARD.decode(code).ok()) {
            copies.delete(&raw, true)?;
        }
    }
    chats::delete(dir, id)?;
    Ok(gone)
}

/// With everything made in it.
pub fn delete(dir: &Path, id: &str, copies: &Copies) -> Result<(), String> {
    if !is_moment(id) || is_of_a_chat(dir, id) {
        return Err("There is no such session".into());
    }
    for path in made::of(dir, id) {
        made::delete(dir, &path, copies)?;
    }
    chats::delete_in(dir, SHELF, id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_session_has_its_own_files_and_takes_only_them_away() {
        let dir = std::env::temp_dir().join(format!("omni-studio-{}", rand::random::<u64>()));
        let (named, old, chat) = ("2026-12-30_10-00-00", "2026-12-30_11-00-00", "2026-12-30_12-00-00");
        for (id, kind) in [(named, "images"), (named, "videos"), (old, "uploads"), (chat, "images")] {
            made::keep(&dir, kind, id, b"\x89PNG").unwrap();
        }
        save(&dir, named, &json!({"name": "A fox", "changed": 9_999_999_999_999u64})).unwrap();
        chats::save_in(&dir, "chats", chat, &json!({"name": "Talk"})).unwrap();
        let seen = |dir: &Path| list(dir).into_iter().map(|e| (e.id, e.name)).collect::<Vec<_>>();
        assert_eq!(seen(&dir), [(named.to_string(), "A fox".to_string()), (old.into(), "".into())], "the files of a chat are the chat's");
        let one = read(&dir, named).unwrap();
        assert_eq!((one.paths.len(), one.kept["name"].as_str()), (2, Some("A fox")));
        assert!(read(&dir, old).unwrap().kept.is_null() && read(&dir, "../x").is_err());
        let shelves = library(&dir);
        let of = |id: &str| shelves.iter().find(|s| s.entry.id == id).map(|s| (s.chat, s.works.len(), s.works[0].given));
        assert_eq!((shelves.len(), of(named), of(old), of(chat)), (3, Some((false, 2, false)), Some((false, 1, true)), Some((true, 1, false))));
        let none = Copies::default();
        assert!(delete(&dir, chat, &none).is_err() && delete(&dir, "..", &none).is_err());
        delete(&dir, named, &none).unwrap();
        assert_eq!(seen(&dir), [(old.to_string(), String::new())]);
        assert_eq!(made::of(&dir, chat).len(), 1);
        assert_eq!((delete_chat(&dir, chat, &none).unwrap().len(), made::of(&dir, chat).len()), (1, 0));
        assert!(chats::read(&dir, chat).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
