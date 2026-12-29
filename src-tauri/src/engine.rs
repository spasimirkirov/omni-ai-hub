//! Programs that run models on this computer (llama.cpp first). The Hub runs no model itself: it
//! downloads a fixed version, checks it, starts it for itself only and ends it when it ends.

use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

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

pub fn sha256(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}

const LOST: &str = "The download stopped. Check your internet and try again.";
/// How often a cut download goes on by itself before it says so.
const TRIES: u32 = 6;

/// For files of many gigabytes: only a silent connection ends it, not the time it takes.
pub fn client() -> reqwest::Client {
    reqwest::Client::builder()
        .no_gzip()
        .connect_timeout(Duration::from_secs(20))
        .read_timeout(Duration::from_secs(60))
        .redirect(reqwest::redirect::Policy::custom(|attempt| {
            if attempt.url().scheme() == "https" && attempt.previous().len() < 5 { attempt.follow() } else { attempt.stop() }
        }))
        .user_agent("OmniAiHub")
        .build()
        .expect("http client")
}

/// Downloads to `to`. What arrives is checked while it is written: a file of another size or
/// content is deleted and refused. A cut download goes on where it stopped, also when it is asked
/// for again later. `seen` hears how many bytes are there.
pub async fn download(
    client: &reqwest::Client, package: &Package, to: &Path, cancel: &AtomicBool, seen: impl Fn(u64),
) -> Result<(), String> {
    let mut tries = 0;
    loop {
        let before = fs::metadata(to).map_or(0, |m| m.len());
        let result = write_checked(client, package, to, cancel, &seen).await;
        let Err(problem) = result else { return Ok(()) };
        if problem != LOST {
            let _ = fs::remove_file(to);
            return Err(problem);
        }
        // As long as something arrives it is worth going on.
        tries = if fs::metadata(to).map_or(0, |m| m.len()) > before + 1024 * 1024 { 0 } else { tries + 1 };
        if tries >= TRIES {
            return Err(problem);
        }
        let wait = if cfg!(test) { Duration::from_millis(1) } else { Duration::from_secs(1 << tries) };
        tokio::time::sleep(wait).await;
    }
}

async fn write_checked(
    client: &reqwest::Client, package: &Package, to: &Path, cancel: &AtomicBool, seen: &impl Fn(u64),
) -> Result<(), String> {
    let lost = LOST;
    let disk = |e: std::io::Error| format!("The file could not be saved: {e}");
    let mut done = fs::metadata(to).map_or(0, |m| m.len());
    if done >= package.size {
        // Not ours, or whole but never checked: from the beginning.
        fs::remove_file(to).map_err(disk)?;
        done = 0;
    }
    let mut request = client.get(&package.url);
    if done > 0 {
        request = request.header("range", format!("bytes={done}-"));
    }
    let response = tokio::select! {
        response = request.send() => response.map_err(|_| lost.to_string())?,
        _ = cancelled(cancel) => return Err("Stopped.".into()),
    };
    let status = response.status().as_u16();
    if matches!(status, 408 | 429 | 500..=599) {
        return Err(lost.into());
    }
    if !response.status().is_success() {
        return Err(format!("The file could not be downloaded ({status})."));
    }
    let mut hash = Sha256::new();
    let mut file = if done > 0 && status == 206 {
        let (path, start) = (to.to_path_buf(), hash);
        hash = tokio::task::spawn_blocking(move || hashed(&path, start)).await.map_err(|e| e.to_string())?.map_err(disk)?;
        fs::OpenOptions::new().append(true).open(to).map_err(disk)?
    } else {
        done = 0;
        fs::File::create(to).map_err(disk)?
    };
    let mut body = response.bytes_stream();
    loop {
        let part = tokio::select! {
            part = body.next() => part,
            _ = cancelled(cancel) => return Err("Stopped.".into()),
        };
        let Some(part) = part else { break };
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

async fn cancelled(cancel: &AtomicBool) {
    while !cancel.load(Ordering::Relaxed) {
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
}

/// Goes on with a hash over what is in a file already.
fn hashed(path: &Path, mut hash: Sha256) -> std::io::Result<Sha256> {
    let mut file = fs::File::open(path)?;
    let mut part = vec![0; 1024 * 1024];
    loop {
        match file.read(&mut part)? {
            0 => return Ok(hash),
            n => hash.update(&part[..n]),
        }
    }
}

/// Unpacks a .zip or .tar.gz. Neither crate writes outside `into`, whatever the names in it say.
pub fn unpack(archive: &Path, into: &Path) -> Result<(), String> {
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
pub mod job {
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
            self.hold_handle(child.as_raw_handle())
        }

        pub fn hold_handle(&self, child: std::os::windows::io::RawHandle) -> Result<()> {
            let done = unsafe { AssignProcessToJobObject(self.0, child as HANDLE) };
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
    async fn a_cut_download_goes_on_where_it_stopped() {
        use axum::http::{HeaderMap, StatusCode};
        let content: Vec<u8> = (0..5000u32).map(|n| n as u8).collect();
        let package = Package { url: String::new(), size: 5000, sha256: hex(&Sha256::digest(&content)) };
        let asked = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let seen = asked.clone();
        let app = axum::Router::new().route("/m", get(move |headers: HeaderMap| async move {
            let from = headers.get("range").map_or(0, |r| r.to_str().unwrap()[6..].trim_end_matches('-').parse().unwrap());
            seen.lock().unwrap().push(from);
            let end = (from + 2000).min(content.len());
            (if from > 0 { StatusCode::PARTIAL_CONTENT } else { StatusCode::OK }, content[from..end].to_vec())
        }));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let package = Package { url: format!("http://127.0.0.1:{}/m", listener.local_addr().unwrap().port()), ..package };
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        let home = place();
        download(&reqwest::Client::new(), &package, &home.join("m"), &AtomicBool::new(false), |_| {}).await.unwrap();
        assert_eq!(*asked.lock().unwrap(), [0, 2000, 4000]);
        assert_eq!(fs::metadata(home.join("m")).unwrap().len(), 5000);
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
            // By its name too: Windows soon gives the number to another program.
            String::from_utf8_lossy(&list.stdout).to_lowercase().contains("ping.exe")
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
