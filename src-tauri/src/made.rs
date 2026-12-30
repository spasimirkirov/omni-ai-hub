//! What is made in the Playground is kept as files: generated/images/<start of the session>/001-3fa2b1.png.

use std::path::{Path, PathBuf};

pub const KINDS: [&str; 3] = ["images", "videos", "uploads"];

fn folder(dir: &Path, kind: &str) -> Result<PathBuf, String> {
    match kind {
        "images" | "videos" | "uploads" => Ok(dir.join("generated").join(kind)),
        _ => Err("Unknown kind".into()),
    }
}

/// "261230140512", or "2026-12-30_14-05-12" as it was before: from our own page, but it becomes a path, so it is checked.
pub fn is_moment(text: &str) -> bool {
    if text.len() == 12 {
        return text.bytes().all(|c| c.is_ascii_digit());
    }
    text.len() == 19 && text.bytes().zip(b"0000-00-00_00-00-00").all(|(c, like)| if *like == b'0' { c.is_ascii_digit() } else { c == *like })
}

fn ending(raw: &[u8]) -> &'static str {
    match raw {
        [0xff, 0xd8, ..] => "jpg",
        [b'R', b'I', b'F', b'F', ..] => "webp",
        [b'G', b'I', b'F', ..] => "gif",
        [_, _, _, _, b'f', b't', b'y', b'p', ..] => "mp4",
        [0x1a, 0x45, 0xdf, 0xa3, ..] => "webm",
        _ => "png",
    }
}

/// Keeps one file and says where. Nothing is ever overwritten.
pub fn keep(dir: &Path, kind: &str, session: &str, raw: &[u8]) -> Result<PathBuf, String> {
    if !is_moment(session) {
        return Err("Wrong name of a session".into());
    }
    let place = folder(dir, kind)?.join(session);
    let failed = |e: std::io::Error| format!("The file could not be saved: {e}");
    std::fs::create_dir_all(&place).map_err(failed)?;
    let numbers = inside(place.clone()).filter_map(|p| p.file_name()?.to_str()?.get(..3)?.parse::<u32>().ok());
    let n = numbers.max().unwrap_or(0) + 1;
    for _ in 0..100 {
        // Never the name of one that was deleted: a chat or the window may still mean that one by it.
        let path = place.join(format!("{n:03}-{:06x}.{}", rand::random::<u32>() >> 8, ending(raw)));
        match std::fs::File::create_new(&path) {
            Ok(mut file) => {
                std::io::Write::write_all(&mut file, raw).map_err(failed)?;
                return Ok(path);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(failed(e)),
        }
    }
    Err("The file could not be saved".into())
}

/// The folder to open: of one session when it has one, else of all.
pub fn place(dir: &Path, kind: &str, session: Option<&str>) -> Result<PathBuf, String> {
    let all = folder(dir, kind)?;
    let one = session.filter(|s| is_moment(s)).map(|s| all.join(s)).filter(|p| p.is_dir());
    std::fs::create_dir_all(&all).map_err(|e| e.to_string())?;
    Ok(one.unwrap_or(all))
}

/// What was made and what the user gave, the newest first.
pub fn list(dir: &Path, most: usize) -> Vec<String> {
    newest(KINDS.iter().filter_map(|kind| folder(dir, kind).ok()).flat_map(inside)).take(most).collect()
}

#[derive(Debug, serde::Serialize)]
pub struct Work {
    pub path: String,
    /// Milliseconds since 1970.
    pub at: u64,
    /// The user put it there.
    pub given: bool,
    /// 0 where it is not known.
    pub width: u32,
    pub height: u32,
}

/// Of one session with their sizes, the newest first. Only the beginning of each file is read.
pub fn works(dir: &Path, session: &str) -> Vec<Work> {
    of(dir, session).into_iter().map(|path| {
        let file = Path::new(&path);
        let at = file.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_millis() as u64);
        let mut head = [0; 24];
        let read = std::fs::File::open(file).and_then(|mut f| std::io::Read::read_exact(&mut f, &mut head)).is_ok();
        let side = |from: usize| u32::from_be_bytes([head[from], head[from + 1], head[from + 2], head[from + 3]]);
        let (width, height) = if read && head.starts_with(b"\x89PNG") { (side(16), side(20)) } else { (0, 0) };
        Work { given: file.ancestors().nth(2).is_some_and(|p| p.ends_with("uploads")), at, width, height, path }
    }).collect()
}

/// The same, of one session.
pub fn of(dir: &Path, session: &str) -> Vec<String> {
    newest(KINDS.iter().filter(|_| is_moment(session)).filter_map(|kind| Some(folder(dir, kind).ok()?.join(session)))).collect()
}

fn inside(p: PathBuf) -> impl Iterator<Item = PathBuf> {
    std::fs::read_dir(p).into_iter().flatten().flatten().map(|e| e.path())
}

fn newest(folders: impl Iterator<Item = PathBuf>) -> impl Iterator<Item = String> {
    let mut all: Vec<_> = folders.flat_map(inside)
        .filter(|p| p.extension().and_then(|e| e.to_str()).is_some_and(|e| ["png", "jpg", "webp", "gif", "mp4", "webm"].contains(&e)))
        .filter_map(|p| Some((p.metadata().ok()?.modified().ok()?, p))).collect();
    all.sort_by(|a, b| b.cmp(a));
    all.into_iter().map(|(_, p)| p.display().to_string())
}

const GONE: &str = "This file is not there any more";

/// One of our own files, and nothing else on this computer.
pub fn ours(dir: &Path, path: &str) -> Result<PathBuf, String> {
    let ours = dir.join("generated").canonicalize().map_err(|_| GONE)?;
    let real = Path::new(path).canonicalize().map_err(|_| GONE)?;
    if !real.starts_with(ours) || !real.is_file() {
        return Err("This file was not made here".into());
    }
    Ok(path.into())
}

pub fn read(dir: &Path, path: &str) -> Result<Vec<u8>, String> {
    std::fs::read(ours(dir, path)?).map_err(|_| GONE.into())
}

/// What lies in the folders of ComfyUI, by its size: it keeps its own file of what it made and of what it was given.
#[derive(Default)]
pub struct Copies(std::collections::HashMap<u64, Vec<PathBuf>>);

impl Copies {
    pub fn look(places: &[PathBuf]) -> Copies {
        let (mut all, mut open) = (Copies::default(), places.to_vec());
        while let Some(place) = open.pop() {
            for entry in std::fs::read_dir(place).into_iter().flatten().flatten() {
                // A link to elsewhere is neither.
                match entry.file_type() {
                    Ok(kind) if kind.is_dir() => open.push(entry.path()),
                    Ok(kind) if kind.is_file() => if let Ok(about) = entry.metadata() { all.0.entry(about.len()).or_default().push(entry.path()) },
                    _ => {}
                }
            }
        }
        all
    }

    /// Only files that are the same to the last byte. `given`: a picture of the user, whose own file may lie in `output`,
    /// so only what the Hub itself put in `input/omni-ai-hub` goes.
    pub fn delete(&self, raw: &[u8], given: bool) -> Result<(), String> {
        let ours = |p: &PathBuf| p.parent().is_some_and(|p| p.ends_with("input/omni-ai-hub"));
        for path in self.0.get(&(raw.len() as u64)).into_iter().flatten().filter(|p| !raw.is_empty() && (!given || ours(p))) {
            if std::fs::read(path).is_ok_and(|there| there == raw) {
                std::fs::remove_file(path).map_err(|e| format!("The file of ComfyUI could not be deleted: {e}"))?;
            }
        }
        Ok(())
    }
}

/// With the same file in ComfyUI, and with the folder of its session, once that is empty.
pub fn delete(dir: &Path, path: &str, copies: &Copies) -> Result<(), String> {
    let path = ours(dir, path)?;
    if !copies.0.is_empty() {
        let given = path.ancestors().nth(2).is_some_and(|p| p.ends_with("uploads"));
        copies.delete(&std::fs::read(&path).map_err(|_| GONE)?, given)?;
    }
    std::fs::remove_file(&path).map_err(|e| format!("The file could not be deleted: {e}"))?;
    if let Some(session) = path.parent().filter(|p| p.file_name().and_then(|n| n.to_str()).is_some_and(is_moment)) {
        let _ = std::fs::remove_dir(session);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_same_file_in_comfyui_goes_too_and_no_other() {
        let dir = std::env::temp_dir().join(format!("omni-copies-{}", rand::random::<u64>()));
        let output = dir.join("output");
        std::fs::create_dir_all(output.join("omni-ai-hub")).unwrap();
        let (same, other) = (output.join("omni-ai-hub/a.png"), output.join("b.png"));
        std::fs::write(&same, b"\x89PNG1").unwrap();
        std::fs::write(&other, b"\x89PNG2").unwrap();
        let made = keep(&dir, "images", "261230140512", b"\x89PNG1").unwrap();
        delete(&dir, made.to_str().unwrap(), &Copies::look(&[output, dir.join("missing")])).unwrap();
        assert_eq!((made.exists(), same.exists(), other.exists()), (false, false, true));
        let sent = dir.join("input/omni-ai-hub/c.png");
        std::fs::create_dir_all(sent.parent().unwrap()).unwrap();
        std::fs::write(&sent, b"\x89PNG2").unwrap();
        let given = keep(&dir, "uploads", "261230140512", b"\x89PNG2").unwrap();
        delete(&dir, given.to_str().unwrap(), &Copies::look(&[dir.join("output"), dir.join("input/omni-ai-hub")])).unwrap();
        assert_eq!((given.exists(), sent.exists(), other.exists()), (false, false, true), "the user's own file stays");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn what_is_made_goes_in_the_folder_of_its_session() {
        let dir = std::env::temp_dir().join(format!("omni-made-{}", rand::random::<u64>()));
        let moment = "2026-12-30_14-05-12";
        let first = keep(&dir, "images", moment, b"\x89PNG").unwrap();
        let is = |path: &Path, begin: &str, end: &str| path.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with(begin) && n.ends_with(end));
        assert!(first.starts_with(dir.join("generated/images").join(moment)) && is(&first, "001-", ".png"));
        let second = keep(&dir, "images", moment, b"\x89PNG").unwrap();
        assert!(is(&second, "002-", ".png"));
        assert!(is(&keep(&dir, "videos", moment, b"\0\0\0\x20ftypisom").unwrap(), "001-", ".mp4"));
        assert_eq!(read(&dir, first.to_str().unwrap()).unwrap(), b"\x89PNG");
        std::fs::write(dir.join("secret.txt"), "x").unwrap();
        assert!(read(&dir, dir.join("generated/../secret.txt").to_str().unwrap()).is_err());
        assert!(keep(&dir, "images", "261230140512", b"\x89PNG").unwrap().starts_with(dir.join("generated/images/261230140512")));
        std::fs::remove_dir_all(dir.join("generated/images/261230140512")).unwrap();
        for wrong in ["..", "2026-12-30_14-05-1/", "26123014051/", "2612301405", ""] {
            assert!(keep(&dir, "images", wrong, b"x").is_err());
        }
        assert!(keep(&dir, "../x", moment, b"x").is_err());
        std::thread::sleep(std::time::Duration::from_millis(30));
        let given = keep(&dir, "uploads", moment, b"\x89PNG").unwrap();
        std::fs::write(given.with_file_name("notes.txt"), "x").unwrap();
        let all = list(&dir, 10);
        assert_eq!((all.len(), all[0].as_str()), (4, given.to_str().unwrap()), "the newest first, only pictures and videos");
        assert_eq!(list(&dir, 2).len(), 2);
        assert_eq!(place(&dir, "images", Some(moment)).unwrap(), dir.join("generated/images").join(moment));
        assert_eq!(place(&dir, "images", Some("2020-01-01_00-00-00")).unwrap(), dir.join("generated/images"));
        let none = Copies::default();
        assert!(delete(&dir, dir.join("generated/../secret.txt").to_str().unwrap(), &none).is_err() && delete(&dir, dir.join("generated/images").to_str().unwrap(), &none).is_err());
        assert!(dir.join("secret.txt").is_file());
        delete(&dir, first.to_str().unwrap(), &none).unwrap();
        assert!(!first.exists() && second.is_file(), "only this one");
        delete(&dir, second.to_str().unwrap(), &none).unwrap();
        assert!(!first.parent().unwrap().exists() && given.is_file());
        assert_ne!(keep(&dir, "images", moment, b"\x89PNG").unwrap(), first, "the name of a deleted one is not given again");
        std::fs::remove_dir_all(dir).unwrap();
    }
}
