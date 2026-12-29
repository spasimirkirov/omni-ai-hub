//! Programs known to connect by themselves (docs/connect.md), and whether they are on this computer.
//! Any other program can connect the same way; it is listed once it has.

use std::path::{Path, PathBuf};

use serde::Serialize;

enum Found {
    /// By its number in the Steam store.
    Steam(u32),
    /// By its name in "Installed apps" of Windows (what a Tauri installer writes).
    Installer(&'static str),
}

pub struct Program {
    pub id: &'static str,
    pub name: &'static str,
    about: &'static str,
    /// Where to get it. Without one it is listed only when it is installed.
    url: &'static str,
    /// Where in it to press Connect.
    place: &'static str,
    found: Found,
}

const PROGRAMS: [Program; 2] = [
    Program {
        id: "pal-engine",
        name: "Pal Engine",
        about: "A 3D companion on your desktop",
        url: "https://store.steampowered.com/app/3868880",
        place: "AI, Provider, Connections",
        found: Found::Steam(3868880),
    },
    Program {
        id: "nixri",
        name: "Nixri",
        about: "An AI companion on your desktop",
        url: "",
        place: "Settings, Models & Providers",
        found: Found::Installer("Nixri"),
    },
];

pub fn known(id: &str) -> Option<&'static Program> {
    PROGRAMS.iter().find(|p| p.id == id)
}

#[derive(Serialize)]
pub struct ProgramView {
    id: &'static str,
    name: &'static str,
    about: &'static str,
    url: &'static str,
    place: &'static str,
    installed: bool,
}

/// The folders games are in, from Steam's libraryfolders.vdf.
fn libraries(vdf: &str) -> Vec<PathBuf> {
    let path = |line: &str| Some(line.trim().strip_prefix("\"path\"")?.trim().trim_matches('"').replace("\\\\", "\\").into());
    vdf.lines().filter_map(path).collect()
}

fn in_steam(steam: &Path, app: u32) -> bool {
    let vdf = std::fs::read_to_string(steam.join("steamapps/libraryfolders.vdf")).unwrap_or_default();
    libraries(&vdf).iter().any(|dir| dir.join(format!("steamapps/appmanifest_{app}.acf")).is_file())
}

#[cfg(windows)]
fn registry(key: &str, value: &str) -> Option<String> {
    use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
    let read = |root| winreg::RegKey::predef(root).open_subkey(key).and_then(|k| k.get_value::<String, _>(value)).ok();
    read(HKEY_CURRENT_USER).or_else(|| read(HKEY_LOCAL_MACHINE))
}

#[cfg(windows)]
fn steam() -> Option<PathBuf> {
    registry(r"Software\Valve\Steam", "SteamPath").map(PathBuf::from)
}

#[cfg(not(windows))]
fn steam() -> Option<PathBuf> {
    let home = PathBuf::from(std::env::var_os("HOME")?);
    let places = ["Library/Application Support/Steam", ".steam/steam", ".local/share/Steam"];
    places.iter().map(|p| home.join(p)).find(|p| p.join("steamapps").is_dir())
}

/// The program's file, when an installer registered it and it is still there.
#[cfg(windows)]
fn installed_file(name: &str) -> Option<PathBuf> {
    let icon = registry(&format!(r"Software\Microsoft\Windows\CurrentVersion\Uninstall\{name}"), "DisplayIcon")?;
    Some(PathBuf::from(icon.trim_matches('"'))).filter(|p| p.is_file() && p.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe")))
}

#[cfg(not(windows))]
fn installed_file(_name: &str) -> Option<PathBuf> {
    None
}

impl Program {
    fn installed(&self) -> bool {
        match self.found {
            Found::Steam(app) => steam().is_some_and(|dir| in_steam(&dir, app)),
            Found::Installer(name) => installed_file(name).is_some(),
        }
    }

    /// What starts it: an address of Steam, or its file.
    pub fn starter(&self) -> Option<Starter> {
        match self.found {
            Found::Steam(app) => Some(Starter::Address(format!("steam://rungameid/{app}"))),
            Found::Installer(name) => installed_file(name).map(Starter::File),
        }
    }
}

pub enum Starter {
    Address(String),
    File(PathBuf),
}

pub fn list() -> Vec<ProgramView> {
    let view = |p: &Program| ProgramView { id: p.id, name: p.name, about: p.about, url: p.url, place: p.place, installed: p.installed() };
    PROGRAMS.iter().map(view).filter(|p| p.installed || !p.url.is_empty()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_game_is_found_in_any_steam_library_and_not_after_it_was_removed() {
        let dir = std::env::temp_dir().join(format!("omni-steam-{}", rand::random::<u64>()));
        let other = dir.join("other disk");
        std::fs::create_dir_all(dir.join("steamapps")).unwrap();
        std::fs::create_dir_all(other.join("steamapps")).unwrap();
        assert!(!in_steam(&dir, 42));
        let written = other.display().to_string().replace('\\', "\\\\");
        let vdf = format!("\"libraryfolders\"\n{{\n\t\"0\"\n\t{{\n\t\t\"path\"\t\t\"C:\\\\Nowhere\"\n\t}}\n\t\"1\"\n\t{{\n\t\t\"path\"\t\t\"{written}\"\n\t}}\n}}\n");
        std::fs::write(dir.join("steamapps/libraryfolders.vdf"), &vdf).unwrap();
        assert_eq!(libraries(&vdf)[1], other);
        assert!(!in_steam(&dir, 42));
        std::fs::write(other.join("steamapps/appmanifest_42.acf"), "").unwrap();
        assert!(in_steam(&dir, 42) && !in_steam(&dir, 4));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
