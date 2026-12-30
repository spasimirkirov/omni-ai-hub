//! What this computer has: its memory, its graphics cards, and how much of both is free now.

use std::path::Path;
use std::process::{Command, Stdio};

use serde::Serialize;

pub const MB: u64 = 1024 * 1024;

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Card {
    pub name: String,
    pub total: u64,
    /// None: this card does not tell.
    pub free: Option<u64>,
    /// In percent, degrees and watts.
    pub busy: Option<u32>,
    pub heat: Option<u32>,
    pub power: Option<f32>,
    #[serde(skip)]
    pub nvidia: bool,
    /// The first number of the driver's version (NVIDIA only).
    #[serde(skip)]
    pub driver: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Machine {
    pub ram_total: u64,
    /// What a program can still take: on Windows not more than the page file allows.
    pub ram_free: u64,
    pub cards: Vec<Card>,
    /// The graphics part uses the memory of the computer (Apple silicon).
    pub shared: bool,
}

/// What a small program of the system says; nothing when it is not there.
pub fn said(program: &str, args: &[&str]) -> Option<String> {
    let mut command = Command::new(program);
    command.args(args).stdin(Stdio::null()).stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(windows_sys::Win32::System::Threading::CREATE_NO_WINDOW);
    }
    let out = command.output().ok().filter(|o| o.status.success())?;
    Some(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// "NVIDIA GeForce RTX 5080, 16303, 12300, 8, 45, 32.10, 591.44" per card; "[N/A]" where it does not know.
fn nvidia_cards(text: &str) -> Vec<Card> {
    let card = |line: &str| {
        let parts: Vec<&str> = line.split(',').map(str::trim).collect();
        let number = |i: usize| parts.get(i).and_then(|p| p.parse::<f64>().ok());
        Some(Card {
            name: parts.first()?.to_string(),
            total: number(1)? as u64 * MB,
            free: number(2).map(|n| n as u64 * MB),
            busy: number(3).map(|n| n as u32),
            heat: number(4).map(|n| n as u32),
            power: number(5).map(|n| n as f32),
            nvidia: true,
            driver: parts.get(6).and_then(|v| v.split('.').next()?.parse().ok()).unwrap_or(0),
        })
    };
    text.lines().filter_map(card).collect()
}

fn cards() -> Vec<Card> {
    let query = "--query-gpu=name,memory.total,memory.free,utilization.gpu,temperature.gpu,power.draw,driver_version";
    let nvidia = said("nvidia-smi", &[query, "--format=csv,noheader,nounits"]).map(|t| nvidia_cards(&t)).unwrap_or_default();
    if nvidia.is_empty() { other_cards() } else { nvidia }
}

/// Cards of other makers. The registry knows their name and size, not what is free.
#[cfg(windows)]
fn other_cards() -> Vec<Card> {
    let class = r"SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}";
    let Ok(class) = winreg::RegKey::predef(winreg::enums::HKEY_LOCAL_MACHINE).open_subkey(class) else { return vec![] };
    let card = |key: String| {
        let key = class.open_subkey(key).ok()?;
        let total: u64 = key.get_value("HardwareInformation.qwMemorySize").ok()?;
        // Less is a part of the processor that borrows the computer's memory.
        (total >= 2048 * MB).then(|| Card { name: key.get_value("DriverDesc").unwrap_or_default(), total, ..Default::default() })
    };
    let mut found: Vec<Card> = class.enum_keys().flatten().filter_map(card).collect();
    found.dedup();
    found
}

#[cfg(target_os = "linux")]
fn other_cards() -> Vec<Card> {
    let Ok(all) = std::fs::read_dir("/sys/class/drm") else { return vec![] };
    let card = |dir: std::path::PathBuf| {
        let number = |name: &str| std::fs::read_to_string(dir.join("device").join(name)).ok()?.trim().parse::<u64>().ok();
        let total = number("mem_info_vram_total").filter(|t| *t >= 2048 * MB)?;
        Some(Card { name: "AMD graphics card".into(), total, free: number("mem_info_vram_used").map(|u| total.saturating_sub(u)), ..Default::default() })
    };
    all.flatten().filter(|e| !e.file_name().to_string_lossy().contains('-')).filter_map(|e| card(e.path())).collect()
}

#[cfg(not(any(windows, target_os = "linux")))]
fn other_cards() -> Vec<Card> {
    vec![]
}

#[cfg(windows)]
fn memory() -> (u64, u64) {
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    let mut status: MEMORYSTATUSEX = unsafe { std::mem::zeroed() };
    status.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
    unsafe { GlobalMemoryStatusEx(&mut status) };
    // What is left of "commit": a load can fail for it while memory looks free.
    (status.ullTotalPhys, status.ullAvailPhys.min(status.ullAvailPageFile))
}

#[cfg(target_os = "macos")]
fn memory() -> (u64, u64) {
    let total = said("sysctl", &["-n", "hw.memsize"]).and_then(|t| t.trim().parse().ok()).unwrap_or(0);
    (total, said("vm_stat", &[]).map_or(0, |text| mac_free(&text)))
}

#[cfg(not(any(windows, target_os = "macos")))]
fn memory() -> (u64, u64) {
    let text = std::fs::read_to_string("/proc/meminfo").unwrap_or_default();
    let line = |name: &str| text.lines().find_map(|l| l.strip_prefix(name)?.trim().strip_suffix("kB")?.trim().parse::<u64>().ok()).unwrap_or(0) * 1024;
    (line("MemTotal:"), line("MemAvailable:"))
}

/// Pages that are free or can be given back at once.
#[cfg(any(target_os = "macos", test))]
fn mac_free(text: &str) -> u64 {
    let size: u64 = text.split("page size of ").nth(1).and_then(|t| t.split(' ').next()?.parse().ok()).unwrap_or(4096);
    let pages = |name: &str| text.lines().find_map(|l| l.strip_prefix(name)?.trim().trim_end_matches('.').parse::<u64>().ok()).unwrap_or(0);
    (pages("Pages free:") + pages("Pages inactive:") + pages("Pages purgeable:")) * size
}

pub fn look() -> Machine {
    let (ram_total, ram_free) = memory();
    Machine { ram_total, ram_free, cards: cards(), shared: cfg!(target_os = "macos") }
}

/// Free space where this folder is or will be.
pub fn free_space(folder: &Path) -> Option<u64> {
    let there = folder.ancestors().find(|f| f.is_dir())?;
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        let name: Vec<u16> = there.as_os_str().encode_wide().chain([0]).collect();
        let mut free = 0u64;
        let done = unsafe {
            windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW(name.as_ptr(), &mut free, std::ptr::null_mut(), std::ptr::null_mut())
        };
        (done != 0).then_some(free)
    }
    #[cfg(not(windows))]
    {
        let text = said("df", &["-Pk", there.to_str()?])?;
        Some(text.lines().nth(1)?.split_whitespace().nth(3)?.parse::<u64>().ok()? * 1024)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn this_computer_has_memory_and_a_disk() {
        let (total, free) = memory();
        assert!(total > 512 * MB && free > 0 && free <= total, "{total} {free}");
        assert!(free_space(&std::env::temp_dir().join("not/there/yet")).unwrap() > 0);
    }

    #[test]
    fn cards_and_pages_are_read_from_what_the_system_says() {
        let cards = nvidia_cards("NVIDIA GeForce RTX 5080, 16303, 12300, 8, 45, 32.10, 591.44\r\nTesla, 8192, [N/A], [N/A], 30, [N/A], 535.1\nbroken\n");
        assert_eq!(cards.len(), 2);
        assert_eq!((cards[0].total, cards[0].free, cards[0].driver), (16303 * MB, Some(12300 * MB), 591));
        assert_eq!((cards[1].free, cards[1].busy, cards[1].heat), (None, None, Some(30)));
        let mac = "Mach Virtual Memory Statistics: (page size of 16384 bytes)\nPages free:      10.\nPages active:    99.\nPages inactive:  20.\nPages purgeable: 5.\n";
        assert_eq!(mac_free(mac), 35 * 16384);
    }
}
