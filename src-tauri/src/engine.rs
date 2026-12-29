//! Programs that run models on this computer (llama.cpp first). The Hub runs no model itself: it
//! downloads a fixed version, checks it, starts it for itself only and ends it when it ends.
// Work in progress: the commands and the window that use this come next.
#![allow(dead_code)]

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};

use futures_util::StreamExt;
use sha2::{Digest, Sha256};

/// One file of an engine, as it was when this version of the Hub was made.
#[derive(Debug, Clone, PartialEq)]
pub struct Package {
    pub url: String,
    pub size: u64,
    pub sha256: String,
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Downloads to `to`. What arrives is checked while it is written: a file of another size or
/// content is deleted and refused. `seen` hears how many bytes are there.
pub async fn download(
    client: &reqwest::Client, package: &Package, to: &Path, cancel: &AtomicBool, seen: impl Fn(u64),
) -> Result<(), String> {
    let result = write_checked(client, package, to, cancel, seen).await;
    if result.is_err() {
        let _ = fs::remove_file(to);
    }
    result
}

async fn write_checked(
    client: &reqwest::Client, package: &Package, to: &Path, cancel: &AtomicBool, seen: impl Fn(u64),
) -> Result<(), String> {
    let lost = "The download stopped. Check your internet and try again.";
    let response = client.get(&package.url).send().await.map_err(|_| lost.to_string())?;
    if !response.status().is_success() {
        return Err(format!("The file could not be downloaded ({}).", response.status().as_u16()));
    }
    let disk = |e: std::io::Error| format!("The file could not be saved: {e}");
    let mut file = fs::File::create(to).map_err(disk)?;
    let (mut hash, mut done) = (Sha256::new(), 0u64);
    let mut body = response.bytes_stream();
    while let Some(part) = body.next().await {
        if cancel.load(Ordering::Relaxed) {
            return Err("Stopped.".into());
        }
        let part = part.map_err(|_| lost.to_string())?;
        done += part.len() as u64;
        if done > package.size {
            break;
        }
        hash.update(&part);
        file.write_all(&part).map_err(disk)?;
        seen(done);
    }
    if done < package.size {
        return Err(lost.into());
    }
    if done != package.size || hex(&hash.finalize()) != package.sha256 {
        return Err("The downloaded file is not the one we expect, so it was deleted.".into());
    }
    file.sync_all().map_err(disk)
}

/// Unpacks a .zip or .tar.gz. Neither crate writes outside `into`, whatever the names in it say.
fn unpack(archive: &Path, into: &Path) -> Result<(), String> {
    let bad = |e: &dyn std::fmt::Display| format!("The downloaded file could not be unpacked: {e}");
    let file = fs::File::open(archive).map_err(|e| bad(&e))?;
    if archive.extension().is_some_and(|e| e == "zip") {
        zip::ZipArchive::new(file).map_err(|e| bad(&e))?.extract(into).map_err(|e| bad(&e))
    } else {
        tar::Archive::new(flate2::read::GzDecoder::new(file)).unpack(into).map_err(|e| bad(&e))
    }
}

/// The program in an unpacked engine: some archives hold a folder, some do not.
pub fn find_program(dir: &Path, name: &str) -> Option<PathBuf> {
    let name = if cfg!(windows) { format!("{name}.exe") } else { name.to_string() };
    let mut waiting = vec![(dir.to_path_buf(), 0)];
    while let Some((dir, depth)) = waiting.pop() {
        for entry in fs::read_dir(dir).ok()?.flatten() {
            let path = entry.path();
            if path.is_dir() && depth < 3 {
                waiting.push((path, depth + 1));
            } else if path.file_name().is_some_and(|n| n == name.as_str()) {
                return Some(path);
            }
        }
    }
    None
}

/// Downloads and unpacks an engine into `dir`, which appears only when everything worked.
pub async fn install(
    client: &reqwest::Client, packages: &[Package], dir: &Path, program: &str, cancel: &AtomicBool, seen: impl Fn(u64),
) -> Result<PathBuf, String> {
    if let Some(found) = find_program(dir, program) {
        return Ok(found);
    }
    let work = dir.with_extension("part");
    let disk = |e: std::io::Error| format!("The folder for it could not be made: {e}");
    let _ = fs::remove_dir_all(&work);
    fs::create_dir_all(work.join("out")).map_err(disk)?;
    let result = async {
        let mut before = 0;
        for package in packages {
            let name = package.url.rsplit('/').next().unwrap_or("file");
            let archive = work.join(name);
            download(client, package, &archive, cancel, |now| seen(before + now)).await?;
            before += package.size;
            let out = work.join("out");
            tokio::task::spawn_blocking(move || unpack(&archive, &out)).await.map_err(|e| e.to_string())??;
        }
        find_program(&work.join("out"), program).ok_or("The downloaded files do not hold the program.")?;
        let _ = fs::remove_dir_all(dir);
        fs::rename(work.join("out"), dir).map_err(disk)?;
        find_program(dir, program).ok_or_else(|| "The program is missing after it was unpacked.".to_string())
    }
    .await;
    let _ = fs::remove_dir_all(&work);
    result
}

/// A started engine. It ends when this is dropped, and on Windows also when the Hub is killed.
pub struct Running {
    child: Child,
    #[cfg(windows)]
    _job: job::Job,
}

impl Running {
    /// `secrets` go in the environment: a command line can be read by every program.
    pub fn start(program: &Path, args: &[String], secrets: &[(&str, &str)], log: &Path) -> Result<Running, String> {
        let failed = |e: std::io::Error| format!("{} did not start: {e}", program.display());
        let out = fs::File::create(log).map_err(failed)?;
        let mut command = Command::new(program);
        command.args(args).envs(secrets.iter().copied()).stdin(Stdio::null());
        command.stdout(out.try_clone().map_err(failed)?).stderr(out);
        if let Some(dir) = program.parent().filter(|d| d.is_absolute()) {
            command.current_dir(dir);
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(windows_sys::Win32::System::Threading::CREATE_NO_WINDOW);
        }
        #[cfg(windows)]
        let job = job::Job::new().map_err(failed)?;
        #[allow(unused_mut)]
        let mut child = command.spawn().map_err(failed)?;
        #[cfg(windows)]
        if let Err(error) = job.hold(&child) {
            let _ = child.kill();
            return Err(failed(error));
        }
        Ok(Running {
            child,
            #[cfg(windows)]
            _job: job,
        })
    }

    pub fn id(&self) -> u32 {
        self.child.id()
    }

    /// Its exit code once it has ended by itself.
    pub fn ended(&mut self) -> Option<i32> {
        self.child.try_wait().ok().flatten().map(|status| status.code().unwrap_or(-1))
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Windows ends everything in the job, the engine's own children too, when its last handle closes.
#[cfg(windows)]
mod job {
    use std::io::{Error, Result};
    use std::os::windows::io::AsRawHandle;
    use std::process::Child;

    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation, SetInformationJobObject,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    };

    pub struct Job(HANDLE);
    // A handle may be used and closed from any thread.
    unsafe impl Send for Job {}
    unsafe impl Sync for Job {}

    impl Job {
        pub fn new() -> Result<Job> {
            let handle = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
            if handle.is_null() {
                return Err(Error::last_os_error());
            }
            let job = Job(handle);
            let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { std::mem::zeroed() };
            limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            let size = std::mem::size_of_val(&limits) as u32;
            let done = unsafe {
                SetInformationJobObject(job.0, JobObjectExtendedLimitInformation, std::ptr::from_ref(&limits).cast(), size)
            };
            if done == 0 { Err(Error::last_os_error()) } else { Ok(job) }
        }

        pub fn hold(&self, child: &Child) -> Result<()> {
            let done = unsafe { AssignProcessToJobObject(self.0, child.as_raw_handle() as HANDLE) };
            if done == 0 { Err(Error::last_os_error()) } else { Ok(()) }
        }
    }

    impl Drop for Job {
        fn drop(&mut self) {
            unsafe { CloseHandle(self.0) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::routing::get;

    fn place() -> PathBuf {
        let dir = std::env::temp_dir().join(format!("omni-engine-{}", rand::random::<u64>()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn program_name() -> &'static str {
        if cfg!(windows) { "engine.exe" } else { "engine" }
    }

    fn zipped(names: &[&str]) -> Vec<u8> {
        let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        for name in names {
            zip.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
            zip.write_all(b"program").unwrap();
        }
        zip.finish().unwrap().into_inner()
    }

    async fn serve(content: Vec<u8>) -> Package {
        let (size, sha256) = (content.len() as u64, hex(&Sha256::digest(&content)));
        let app = axum::Router::new().route("/engine.zip", get(move || async move { content }));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://127.0.0.1:{}/engine.zip", listener.local_addr().unwrap().port());
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        Package { url, size, sha256 }
    }

    #[tokio::test]
    async fn an_engine_is_there_only_when_it_is_whole_and_ours() {
        let (home, client, go) = (place(), reqwest::Client::new(), AtomicBool::new(false));
        let good = serve(zipped(&[&format!("llama/{}", program_name()), "llama/readme.txt"])).await;
        let dir = home.join("b1-cpu");

        let other = Package { sha256: "0".repeat(64), ..good.clone() };
        assert!(install(&client, &[other], &dir, "engine", &go, |_| {}).await.unwrap_err().contains("not the one we expect"));
        let longer = Package { size: good.size + 1, ..good.clone() };
        assert!(install(&client, &[longer], &dir, "engine", &go, |_| {}).await.is_err());
        let shorter = Package { size: good.size - 1, ..good.clone() };
        assert!(install(&client, &[shorter], &dir, "engine", &go, |_| {}).await.is_err());
        let stopped = AtomicBool::new(true);
        assert_eq!(install(&client, std::slice::from_ref(&good), &dir, "engine", &stopped, |_| {}).await.unwrap_err(), "Stopped.");
        assert_eq!(fs::read_dir(&home).unwrap().count(), 0, "nothing is left behind");

        let seen = std::sync::atomic::AtomicU64::new(0);
        let program = install(&client, std::slice::from_ref(&good), &dir, "engine", &go, |n| seen.store(n, Ordering::Relaxed)).await.unwrap();
        assert!(program.is_file() && program.starts_with(&dir));
        assert_eq!(seen.load(Ordering::Relaxed), good.size);
        assert_eq!(fs::read_dir(&home).unwrap().count(), 1, "the archive is gone");

        // Once there, nothing is asked of the network.
        let nowhere = Package { url: "http://127.0.0.1:1/engine.zip".into(), ..good };
        assert_eq!(install(&client, &[nowhere], &dir, "engine", &go, |_| {}).await.unwrap(), program);
        fs::remove_dir_all(home).unwrap();
    }

    #[tokio::test]
    async fn an_archive_cannot_write_outside_its_folder() {
        let (home, client, go) = (place(), reqwest::Client::new(), AtomicBool::new(false));
        let evil = serve(zipped(&["../../escaped.txt", program_name()])).await;
        let _ = install(&client, &[evil], &home.join("a/engine"), "engine", &go, |_| {}).await;
        assert!(!home.join("escaped.txt").exists() && !home.join("a/escaped.txt").exists());
        fs::remove_dir_all(home).unwrap();
    }

    fn alive(pid: u32) -> bool {
        if cfg!(windows) {
            let list = Command::new("tasklist").args(["/FI", &format!("PID eq {pid}"), "/NH"]).output().unwrap();
            String::from_utf8_lossy(&list.stdout).contains(&pid.to_string())
        } else {
            Command::new("kill").args(["-0", &pid.to_string()]).stderr(Stdio::null()).status().unwrap().success()
        }
    }

    #[test]
    fn a_started_program_ends_with_its_owner() {
        let home = place();
        let (program, args): (&str, &[&str]) = if cfg!(windows) { ("ping", &["-n", "60", "127.0.0.1"]) } else { ("sleep", &["60"]) };
        let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
        let mut running = Running::start(Path::new(program), &args, &[("SECRET", "x")], &home.join("log.txt")).unwrap();
        let pid = running.id();
        assert!(running.ended().is_none() && alive(pid));
        drop(running);
        assert!(!alive(pid));
        assert!(Running::start(Path::new("no-such-program-here"), &[], &[], &home.join("log.txt")).is_err());
        fs::remove_dir_all(home).unwrap();
    }

    /// The real llama.cpp on the processor, by hand, with a small model in .local/engine/models:
    /// cargo test the_real_llama -- --ignored --nocapture
    #[tokio::test]
    #[ignore = "downloads llama.cpp and needs a model"]
    async fn the_real_llama_serves_a_folder_of_models() {
        let home = Path::new(env!("CARGO_MANIFEST_DIR")).join("../.local/engine");
        let package = Package {
            url: "https://github.com/ggml-org/llama.cpp/releases/download/b13805/llama-b13805-bin-win-cpu-x64.zip".into(),
            size: 27822940,
            sha256: "af28a189f4e95251f042aae6cca8a7574164f8bab1f3884db5403ef808d5a1fd".into(),
        };
        let started = std::time::Instant::now();
        let client = crate::upstream::download_client();
        let program = install(&client, &[package], &home.join("llama-b13805-cpu"), "llama-server", &AtomicBool::new(false), |_| {}).await.unwrap();
        println!("installed after {:?}: {}", started.elapsed(), program.display());
        let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let args: Vec<String> = ["--host", "127.0.0.1", "--port", &port.to_string(), "--models-max", "1", "--threads", "4", "--ctx-size", "2048", "--models-dir"]
            .iter().map(|a| a.to_string()).chain([home.join("models").canonicalize().unwrap().display().to_string().replace(r"\\?\", "")]).collect();
        let mut running = Running::start(&program, &args, &[("LLAMA_API_KEY", "test-key")], &home.join("llama.log")).unwrap();
        let base = format!("http://127.0.0.1:{port}");
        let client = reqwest::Client::new();
        let started = std::time::Instant::now();
        while !client.get(format!("{base}/health")).send().await.is_ok_and(|r| r.status() == 200) {
            assert!(running.ended().is_none() && started.elapsed().as_secs() < 30, "see .local/engine/llama.log");
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        }
        println!("ready after {:?}", started.elapsed());
        let body = |model: &str| serde_json::json!({"model": model, "max_tokens": 24, "messages": [{"role": "user", "content": "Say hello."}]});
        assert_eq!(client.post(format!("{base}/v1/chat/completions")).json(&body("x")).send().await.unwrap().status(), 401, "only the Hub may use it");
        let models: serde_json::Value = client.get(format!("{base}/models")).bearer_auth("test-key").send().await.unwrap().json().await.unwrap();
        println!("{models:#}");
        let id = models["data"][0]["id"].as_str().unwrap();
        let started = std::time::Instant::now();
        let answer: serde_json::Value = client.post(format!("{base}/v1/chat/completions")).bearer_auth("test-key").json(&body(id)).send().await.unwrap().json().await.unwrap();
        println!("loaded and answered after {:?}: {}", started.elapsed(), answer["choices"][0]["message"]["content"]);
        assert!(!answer["choices"][0]["message"]["content"].as_str().unwrap().is_empty());
        drop(running);
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        let left = Command::new("tasklist").args(["/FI", "IMAGENAME eq llama-server.exe", "/NH"]).output().unwrap();
        println!("left running: {}", String::from_utf8_lossy(&left.stdout).trim());
    }
}
