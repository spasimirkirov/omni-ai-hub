//! What is loaded on this computer now, who fills the graphics card, and giving that memory back.

use std::collections::BTreeMap;
use std::path::Path;
use std::time::Duration;

use serde::Serialize;
use serde_json::{json, Value};

use crate::machine::MB;

/// Less than this is not worth a word.
const LITTLE: u64 = 80 * MB;

/// A model that is in memory now.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Loaded {
    pub engine: &'static str,
    pub id: String,
    pub name: String,
    pub program: String,
    pub about: String,
    /// 0: the program does not tell.
    pub held: u64,
    /// In the memory of the computer; 0 = not known.
    pub ram: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Program {
    /// An engine the Hub works with, by this id; "" for every other program.
    #[serde(skip)]
    pub engine: &'static str,
    pub name: String,
    pub held: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Card {
    pub name: String,
    pub total: u64,
    pub used: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Status {
    /// None: no card here tells how much of it is free.
    pub card: Option<Card>,
    pub loaded: Vec<Loaded>,
    pub programs: Vec<Program>,
    /// What the card holds and no program above answers for: Windows itself and small ones.
    pub rest: u64,
    /// Bytes on the card by process.
    #[serde(skip)]
    by_pid: BTreeMap<u32, u64>,
}

impl Status {
    /// The engines say too little of what a model takes, so when only one is loaded its program's number is used.
    pub fn with(mut self, loaded: Vec<Loaded>) -> Status {
        for m in loaded.iter().map(|m| m.engine).collect::<std::collections::BTreeSet<_>>() {
            let held = self.held_by(m);
            let mut of: Vec<Loaded> = loaded.iter().filter(|l| l.engine == m).cloned().collect();
            if let ([one], true) = (of.as_mut_slice(), held > 0) {
                one.held = held;
            }
            self.loaded.extend(of);
        }
        self
    }

    pub fn held_in(&self, pids: &[u32]) -> u64 {
        pids.iter().filter_map(|pid| self.by_pid.get(pid)).sum()
    }

    pub fn held_by(&self, engine: &str) -> u64 {
        self.programs.iter().filter(|p| p.engine == engine).map(|p| p.held).sum()
    }
}

/// Whose program this is, by where it lies.
fn engine_of(path: &str, comfy: &str, tools: &Path) -> &'static str {
    let path = path.to_lowercase().replace('\\', "/");
    let under = |folder: &str| !folder.is_empty() && path.starts_with(&format!("{}/", folder.to_lowercase().replace('\\', "/").trim_end_matches('/')));
    if path.contains("ollama") {
        "ollama"
    } else if path.contains("lm studio") || path.contains(".lmstudio") {
        "lmstudio"
    } else if path.contains("basalt") {
        "basalt"
    } else if under(comfy) || path.contains("comfyui") {
        "comfyui"
    } else if under(&tools.to_string_lossy()) && path.contains("python") {
        "speech"
    } else {
        ""
    }
}

pub fn title(engine: &str) -> &'static str {
    match engine {
        "ollama" => "Ollama",
        "lmstudio" => "LM Studio",
        "basalt" => "Basalt",
        "comfyui" => "ComfyUI",
        _ => "Voice and hearing on this computer",
    }
}

/// `running`: path and bytes of each program; `tools`: where the Hub keeps the Python of its voices.
fn sort_out(used: u64, running: &[(String, u64)], comfy: &str, tools: &Path) -> (Vec<Program>, u64) {
    let mut found: BTreeMap<(&'static str, String), u64> = BTreeMap::new();
    for (path, held) in running {
        let file = path.rsplit(['/', '\\']).next().unwrap_or_default();
        let name = file.strip_suffix(".exe").unwrap_or(file);
        // The memory of every window is counted here too, so its number is more than the truth.
        if name.is_empty() || name.eq_ignore_ascii_case("dwm") {
            continue;
        }
        let engine = engine_of(path, comfy, tools);
        *found.entry((engine, if engine.is_empty() { name } else { title(engine) }.to_string())).or_default() += held;
    }
    let mut programs: Vec<Program> = found.into_iter().filter(|(_, held)| *held >= LITTLE).map(|((engine, name), held)| Program { engine, name, held }).collect();
    programs.sort_by_key(|p| std::cmp::Reverse(p.held));
    let known: u64 = programs.iter().map(|p| p.held).sum();
    (programs, used.saturating_sub(known))
}

/// Process, path and bytes of each program on the card that is used most.
#[cfg(windows)]
fn running() -> Vec<(u32, String, u64)> {
    let mut cards: BTreeMap<String, Vec<(u32, u64)>> = BTreeMap::new();
    for (name, held) in counters() {
        if let Some((pid, card)) = instance(&name) {
            cards.entry(card).or_default().push((pid, held));
        }
    }
    let most = cards.into_values().max_by_key(|list| list.iter().map(|(_, held)| held).sum::<u64>()).unwrap_or_default();
    most.into_iter().filter(|(_, held)| *held > 0).map(|(pid, held)| (pid, path_of(pid), held)).collect()
}

/// "pid_43256_luid_0x00000000_0x00012435_phys_0": the program and the card.
#[cfg(any(windows, test))]
fn instance(name: &str) -> Option<(u32, String)> {
    let (pid, card) = name.strip_prefix("pid_")?.split_once('_')?;
    Some((pid.parse().ok()?, card.to_string()))
}

/// The same numbers as in the Task Manager.
#[cfg(windows)]
fn counters() -> Vec<(String, u64)> {
    use windows_sys::Win32::System::Performance::*;
    let path: Vec<u16> = r"\GPU Process Memory(*)\Dedicated Usage".encode_utf16().chain([0]).collect();
    let mut found = vec![];
    unsafe {
        let (mut query, mut counter) = (0, 0);
        if PdhOpenQueryW(std::ptr::null(), 0, &mut query) != 0 {
            return found;
        }
        let (mut bytes, mut count) = (0u32, 0u32);
        if PdhAddEnglishCounterW(query, path.as_ptr(), 0, &mut counter) == 0
            && PdhCollectQueryData(query) == 0
            && PdhGetFormattedCounterArrayW(counter, PDH_FMT_LARGE, &mut bytes, &mut count, std::ptr::null_mut()) == PDH_MORE_DATA
        {
            // The names lie behind the items in the same piece of memory.
            let mut room = vec![0u64; bytes as usize / 8 + 1];
            let items = room.as_mut_ptr().cast::<PDH_FMT_COUNTERVALUE_ITEM_W>();
            if PdhGetFormattedCounterArrayW(counter, PDH_FMT_LARGE, &mut bytes, &mut count, items) == 0 {
                for item in std::slice::from_raw_parts(items, count as usize) {
                    let length = (0..).take_while(|i| *item.szName.add(*i) != 0).count();
                    let name = String::from_utf16_lossy(std::slice::from_raw_parts(item.szName, length));
                    found.push((name, item.FmtValue.Anonymous.largeValue.max(0) as u64));
                }
            }
        }
        PdhCloseQuery(query);
    }
    found
}

/// "" when it is gone or the system does not tell.
#[cfg(windows)]
fn path_of(pid: u32) -> String {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION};
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if process.is_null() {
            return String::new();
        }
        let mut name = [0u16; 1024];
        let mut length = name.len() as u32;
        let done = QueryFullProcessImageNameW(process, 0, name.as_mut_ptr(), &mut length);
        CloseHandle(process);
        if done == 0 { String::new() } else { String::from_utf16_lossy(&name[..length as usize]) }
    }
}

/// What these processes hold in the memory of the computer, as in the Task Manager.
pub fn ram_of(pids: &[u32]) -> u64 {
    #[cfg(windows)]
    return pids.iter().map(|pid| ram(*pid)).sum();
    #[cfg(not(windows))]
    pids.iter().map(|_| 0).sum()
}

#[cfg(windows)]
fn ram(pid: u32) -> u64 {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
    use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if process.is_null() {
            return 0;
        }
        let mut counters: PROCESS_MEMORY_COUNTERS = std::mem::zeroed();
        let done = K32GetProcessMemoryInfo(process, &mut counters, std::mem::size_of_val(&counters) as u32);
        CloseHandle(process);
        if done == 0 { 0 } else { counters.WorkingSetSize as u64 }
    }
}

#[cfg(not(windows))]
fn running() -> Vec<(u32, String, u64)> {
    crate::machine::said("nvidia-smi", &["--query-compute-apps=process_name,used_memory", "--format=csv,noheader,nounits"]).map(|t| listed(&t)).unwrap_or_default().into_iter().map(|(path, held)| (0, path, held)).collect()
}

/// "/usr/bin/python3, 1582" per line.
#[cfg(any(not(windows), test))]
fn listed(text: &str) -> Vec<(String, u64)> {
    text.lines().filter_map(|l| l.rsplit_once(',')).filter_map(|(path, held)| Some((path.trim().to_string(), held.trim().parse::<u64>().ok()? * MB))).collect()
}

/// The card and who fills it, without the models.
pub fn look(comfy: &str, tools: &Path) -> Status {
    let card = crate::machine::look().cards.into_iter().find_map(|c| Some(Card { used: c.total.saturating_sub(c.free?), name: c.name, total: c.total }));
    let Some(card) = card else { return Status::default() };
    let running = running();
    let by_pid = running.iter().map(|(pid, _, held)| (*pid, *held)).collect();
    let running: Vec<_> = running.into_iter().map(|(_, path, held)| (path, held)).collect();
    let (programs, rest) = sort_out(card.used, &running, comfy, tools);
    Status { card: Some(card), programs, rest, by_pid, loaded: vec![] }
}

const SOON: Duration = Duration::from_secs(3);
const LOADING: Duration = Duration::from_secs(300);

async fn read(request: reqwest::RequestBuilder) -> Option<Value> {
    request.timeout(SOON).send().await.ok()?.error_for_status().ok()?.json().await.ok()
}

pub fn reads(tokens: &Value) -> String {
    tokens.as_u64().map(|n| format!("reads up to {n} tokens")).unwrap_or_default()
}

/// `root`: the address of Ollama without "/v1". Nothing when it does not run.
pub async fn in_ollama(client: &reqwest::Client, root: &str) -> Vec<Loaded> {
    let said = read(client.get(format!("{root}/api/ps"))).await.unwrap_or_default();
    let one = |m: &Value| {
        let id = m["name"].as_str()?.to_string();
        Some(Loaded { engine: "ollama", name: id.clone(), id, program: title("ollama").into(), about: reads(&m["context_length"]), held: m["size_vram"].as_u64().unwrap_or(0), ram: 0 })
    };
    said["models"].as_array().into_iter().flatten().filter_map(one).collect()
}

/// How many tokens a model loaded in Ollama reads now.
pub async fn context_in_ollama(client: &reqwest::Client, root: &str, id: &str) -> Option<u64> {
    let said = read(client.get(format!("{root}/api/ps"))).await?;
    said["models"].as_array()?.iter().find(|m| m["name"] == id)?["context_length"].as_u64()
}

/// The size of its file: what it will take when it is loaded.
pub async fn size_in_ollama(client: &reqwest::Client, root: &str, id: &str) -> Option<u64> {
    let said = read(client.get(format!("{root}/api/tags"))).await?;
    said["models"].as_array()?.iter().find(|m| m["name"] == id)?["size"].as_u64()
}

pub async fn size_in_lmstudio(client: &reqwest::Client, root: &str, key: &str, id: &str) -> Option<u64> {
    let said = read(with_key(client.get(format!("{root}/api/v1/models")), key)).await?;
    said["models"].as_array()?.iter().find(|m| m["key"] == id)?["size_bytes"].as_u64()
}

pub async fn in_lmstudio(client: &reqwest::Client, root: &str, key: &str) -> Vec<Loaded> {
    let said = read(with_key(client.get(format!("{root}/api/v1/models")), key)).await.unwrap_or_default();
    let mut found = vec![];
    for m in said["models"].as_array().into_iter().flatten() {
        for one in m["loaded_instances"].as_array().into_iter().flatten() {
            let Some(id) = one["id"].as_str() else { continue };
            let name = m["display_name"].as_str().unwrap_or(id).to_string();
            found.push(Loaded { engine: "lmstudio", id: id.into(), name, program: title("lmstudio").into(), about: reads(&one["config"]["context_length"]), held: m["size_bytes"].as_u64().unwrap_or(0), ram: 0 });
        }
    }
    found
}

fn with_key(request: reqwest::RequestBuilder, key: &str) -> reqwest::RequestBuilder {
    if key.is_empty() { request } else { request.bearer_auth(key) }
}

async fn tell(request: reqwest::RequestBuilder, who: &str) -> Result<(), String> {
    let answer = request.timeout(Duration::from_secs(20)).send().await.map_err(|_| format!("{who} did not answer."))?;
    if answer.status().is_success() { Ok(()) } else { Err(format!("{who} did not unload it ({}).", answer.status().as_u16())) }
}

/// Ends when it is in memory. A big one from a slow disk takes minutes.
pub async fn load_ollama(client: &reqwest::Client, root: &str, id: &str) -> bool {
    let answer = client.post(format!("{root}/api/generate")).json(&json!({"model": id})).timeout(LOADING).send().await;
    answer.is_ok_and(|a| a.status().is_success())
}

/// The loaded copies of a model there, and how many tokens each reads.
pub async fn sizes_in_lmstudio(client: &reqwest::Client, root: &str, key: &str, id: &str) -> Vec<(String, u64)> {
    let said = read(with_key(client.get(format!("{root}/api/v1/models")), key)).await.unwrap_or_default();
    let one = said["models"].as_array().into_iter().flatten().filter(|m| m["key"] == id).flat_map(|m| m["loaded_instances"].as_array().into_iter().flatten());
    one.filter_map(|i| Some((i["id"].as_str()?.to_string(), i["config"]["context_length"].as_u64().unwrap_or(0)))).collect()
}

pub async fn load_lmstudio(client: &reqwest::Client, root: &str, key: &str, id: &str, context: Option<u64>) -> bool {
    let mut wish = json!({"model": id});
    if let Some(tokens) = context {
        wish["context_length"] = json!(tokens);
    }
    let answer = with_key(client.post(format!("{root}/api/v1/models/load")), key).json(&wish).timeout(LOADING).send().await;
    answer.is_ok_and(|a| a.status().is_success())
}

/// After the answer it is writing now.
pub async fn unload_ollama(client: &reqwest::Client, root: &str, id: &str) -> Result<(), String> {
    tell(client.post(format!("{root}/api/generate")).json(&json!({"model": id, "keep_alive": 0})), "Ollama").await
}

pub async fn unload_lmstudio(client: &reqwest::Client, root: &str, key: &str, id: &str) -> Result<(), String> {
    tell(with_key(client.post(format!("{root}/api/v1/models/unload")), key).json(&json!({"instance_id": id})), "LM Studio").await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_program_is_found_by_where_it_lies() {
        let tools = Path::new("C:/Users/me/AppData/OmniAIHub/local/tools");
        let running = [
            (r"C:\Users\me\AppData\Local\Programs\Ollama\lib\ollama\llama-server.exe", 7633),
            (r"C:\Users\me\AppData\Local\Basalt\Manager\engines\v0.12.0\bin\basalt.exe", 900),
            (r"D:\Comfy\python_embeded\python.exe", 1007),
            (r"C:\Users\me\AppData\OmniAIHub\local\tools\python\cpython-3.12\python.exe", 1582),
            (r"C:\Windows\System32\dwm.exe", 10_000),
            (r"C:\Chrome\chrome.exe", 400),
            (r"C:\Chrome\chrome.exe", 366),
            (r"C:\small.exe", 5),
            ("", 223),
        ]
        .map(|(path, held)| (path.to_string(), held * MB));
        let (programs, rest) = sort_out(12_000 * MB, &running, r"D:\Comfy", tools);
        let list: Vec<_> = programs.iter().map(|p| (p.engine, p.name.as_str(), p.held / MB)).collect();
        assert_eq!(list, [("ollama", "Ollama", 7633), ("speech", "Voice and hearing on this computer", 1582), ("comfyui", "ComfyUI", 1007), ("basalt", "Basalt", 900), ("", "chrome", 766)]);
        assert_eq!(rest, (12_000 - 7633 - 900 - 1007 - 1582 - 766) * MB);
    }

    #[test]
    fn a_model_alone_in_its_engine_holds_what_the_program_holds() {
        let model = |engine, id: &str| Loaded { engine, id: id.into(), held: 5, ..Default::default() };
        let programs = vec![Program { engine: "ollama", name: "Ollama".into(), held: 53 }];
        let held = |loaded| Status { programs: programs.clone(), ..Default::default() }.with(loaded).loaded.iter().map(|m| m.held).collect::<Vec<_>>();
        assert_eq!(held(vec![model("ollama", "a"), model("lmstudio", "x")]), [5, 53]);
        assert_eq!(held(vec![model("ollama", "a"), model("ollama", "b")]), [5, 5]);
    }

    #[cfg(windows)]
    #[test]
    fn the_processes_of_a_program_and_their_memory_are_known() {
        use std::os::windows::io::AsRawHandle;
        let job = crate::engine::job::Job::new().unwrap();
        assert!(job.pids().is_empty());
        let mut child = std::process::Command::new("ping").args(["-n", "20", "127.0.0.1"]).stdout(std::process::Stdio::null()).spawn().unwrap();
        job.hold_handle(child.as_raw_handle()).unwrap();
        assert!(job.pids().contains(&child.id()));
        assert!(ram_of(&job.pids()) > 0);
        child.kill().unwrap();
        child.wait().unwrap();
        let status = Status { by_pid: BTreeMap::from([(1, 5), (2, 7), (3, 100)]), ..Default::default() };
        assert_eq!(status.held_in(&[1, 2, 9]), 12);
    }

    #[test]
    fn what_the_systems_say_is_read() {
        assert_eq!(instance("pid_43256_luid_0x00000000_0x00012435_phys_0"), Some((43256, "luid_0x00000000_0x00012435_phys_0".into())));
        assert_eq!(instance("_Total"), None);
        assert_eq!(listed("/opt/a, b/python3, 1582\n[N/A], [N/A]\n"), [("/opt/a, b/python3".to_string(), 1582 * MB)]);
    }

    #[tokio::test]
    async fn loaded_models_are_listed_and_unloaded() {
        use axum::{extract::State, http::Uri, routing, Json, Router};
        type Asked = std::sync::Arc<std::sync::Mutex<Vec<(String, Value)>>>;
        let asked = Asked::default();
        let note = |State(asked): State<Asked>, uri: Uri, Json(body): Json<Value>| async move { asked.lock().unwrap().push((uri.path().into(), body)) };
        let app = Router::new()
            .route("/api/ps", routing::get(|| async { Json(json!({"models": [{"name": "a:9b", "size_vram": 7, "context_length": 32768}]})) }))
            .route("/api/v1/models", routing::get(|| async {
                Json(json!({"models": [{"key": "x", "display_name": "X", "size_bytes": 5, "loaded_instances": [{"id": "x:2", "config": {"context_length": 4096}}]}, {"key": "y", "loaded_instances": []}]}))
            }))
            .route("/api/generate", routing::post(note))
            .route("/api/v1/models/unload", routing::post(note))
            .with_state(asked.clone());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let root = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, app).await });
        let client = reqwest::Client::new();
        let (a, x) = (in_ollama(&client, &root).await, in_lmstudio(&client, &root, "").await);
        assert_eq!((a.len(), a[0].id.as_str(), a[0].held, a[0].about.as_str()), (1, "a:9b", 7, "reads up to 32768 tokens"));
        assert_eq!((x.len(), x[0].id.as_str(), x[0].name.as_str(), x[0].held), (1, "x:2", "X", 5));
        unload_ollama(&client, &root, "a:9b").await.unwrap();
        unload_lmstudio(&client, &root, "", "x:2").await.unwrap();
        assert_eq!(*asked.lock().unwrap(), [("/api/generate".into(), json!({"model": "a:9b", "keep_alive": 0})), ("/api/v1/models/unload".into(), json!({"instance_id": "x:2"}))]);
        assert!(in_ollama(&client, "http://127.0.0.1:9").await.is_empty());
        assert!(unload_ollama(&client, "http://127.0.0.1:9", "a").await.is_err());
    }
}
