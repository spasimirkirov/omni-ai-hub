//! What is made in the Playground is kept as files: generated/images/<start of the session>/001.png.

use std::path::{Path, PathBuf};

fn folder(dir: &Path, kind: &str) -> Result<PathBuf, String> {
    match kind {
        "images" | "videos" | "uploads" => Ok(dir.join("generated").join(kind)),
        _ => Err("Unknown kind".into()),
    }
}

/// "2026-12-30_14-05-12": from our own page, but it becomes a path, so it is checked.
pub fn is_moment(text: &str) -> bool {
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
    for n in 1..10_000 {
        let path = place.join(format!("{n:03}.{}", ending(raw)));
        match std::fs::File::create_new(&path) {
            Ok(mut file) => {
                std::io::Write::write_all(&mut file, raw).map_err(failed)?;
                return Ok(path);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(failed(e)),
        }
    }
    Err("This folder is full".into())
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
    let inside = |p: PathBuf| std::fs::read_dir(p).into_iter().flatten().flatten().map(|e| e.path());
    let mut all: Vec<_> = ["images", "videos", "uploads"].iter().filter_map(|kind| folder(dir, kind).ok()).flat_map(inside).flat_map(inside)
        .filter(|p| p.extension().and_then(|e| e.to_str()).is_some_and(|e| ["png", "jpg", "webp", "gif", "mp4", "webm"].contains(&e)))
        .filter_map(|p| Some((p.metadata().ok()?.modified().ok()?, p))).collect();
    all.sort_by(|a, b| b.cmp(a));
    all.into_iter().take(most).map(|(_, p)| p.display().to_string()).collect()
}

/// One of our own files, and nothing else on this computer.
pub fn read(dir: &Path, path: &str) -> Result<Vec<u8>, String> {
    let gone = "This file is not there any more";
    let ours = dir.join("generated").canonicalize().map_err(|_| gone)?;
    let path = Path::new(path).canonicalize().map_err(|_| gone)?;
    if !path.starts_with(ours) {
        return Err("This file was not made here".into());
    }
    std::fs::read(path).map_err(|_| gone.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_made_goes_in_the_folder_of_its_session() {
        let dir = std::env::temp_dir().join(format!("omni-made-{}", rand::random::<u64>()));
        let moment = "2026-12-30_14-05-12";
        let first = keep(&dir, "images", moment, b"\x89PNG").unwrap();
        assert_eq!(first, dir.join("generated/images").join(moment).join("001.png"));
        assert!(keep(&dir, "images", moment, b"\x89PNG").unwrap().ends_with("002.png"));
        assert!(keep(&dir, "videos", moment, b"\0\0\0\x20ftypisom").unwrap().ends_with("001.mp4"));
        assert_eq!(read(&dir, first.to_str().unwrap()).unwrap(), b"\x89PNG");
        std::fs::write(dir.join("secret.txt"), "x").unwrap();
        assert!(read(&dir, dir.join("generated/../secret.txt").to_str().unwrap()).is_err());
        for wrong in ["..", "2026-12-30_14-05-1/", ""] {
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
        std::fs::remove_dir_all(dir).unwrap();
    }
}
