use super::*;
use crate::config::Config;
use crate::store::save_config;
use crate::vault::MemoryVault;
use axum::extract::State;
use axum::http::Uri;
use axum::Json;

const GB: u64 = 1024 * MB;

struct Place(PathBuf);

impl Drop for Place {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn put(path: &Path, content: &[u8]) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, content).unwrap();
}

fn weights(arch: &str, more: &[(&str, u32)]) -> Vec<u8> {
    gguf::sample(arch, &[&[("block_count", 2), ("context_length", 8192), ("embedding_length", 64), ("attention.head_count", 4)], more].concat())
}

/// A Hub with its engine "downloaded" and these files in its folder of models.
fn with(files: &[(&str, Vec<u8>)]) -> (Place, Local) {
    let place = Place(std::env::temp_dir().join(format!("omni-local-{}", rand::random::<u64>())));
    let mut config = Config::default();
    config.local.build = "cpu".into();
    save_config(&config, &place.0.join("config.json")).unwrap();
    let program = if cfg!(windows) { "llama-server.exe" } else { "llama-server" };
    put(&place.0.join(format!("engines/llama-{VERSION}-cpu/{program}")), b"program");
    for (name, content) in files {
        put(&place.0.join("models").join(name), content);
    }
    let store = Store::new(Arc::new(MemoryVault::default()), place.0.join("config.json"), vec![]);
    let local = Local::new(place.0.clone(), Arc::new(store));
    local.refresh().unwrap();
    (place, local)
}

fn on(local: &Local) -> Vec<(String, Vec<String>)> {
    local.store.config().providers.iter().filter(|p| p.preset == PRESET).flat_map(|p| p.models.iter().map(|m| (m.id.clone(), m.services.clone()))).collect()
}

fn ids(local: &Local) -> Vec<String> {
    on(local).into_iter().map(|(id, _)| id).collect()
}

#[test]
fn every_kind_of_file_is_understood() {
    let (place, local) = with(&[
        ("talk/talk.gguf", weights("llama", &[])),
        ("eye/eye.gguf", weights("llama", &[])),
        ("eye/mmproj-F16.gguf", weights("clip", &[])),
        ("find [v2].gguf", weights("bert", &[("pooling_type", 1)])),
        ("rank.gguf", weights("bert", &[("pooling_type", 4)])),
        ("big/big-00001-of-00002.gguf", weights("llama", &[])),
        ("big/big-00002-of-00002.gguf", b"rest".to_vec()),
        ("half-00001-of-00002.gguf", weights("llama", &[])),
        ("half.gguf.part", weights("llama", &[])),
        ("broken.gguf", b"not a model".to_vec()),
    ]);
    let expected = [("big", vec!["chat"]), ("eye", vec!["chat", "vision"]), ("find--v2-", vec!["embeddings"]), ("rank", vec!["rerank"]), ("talk", vec!["chat"])];
    let expected: Vec<(String, Vec<String>)> = expected.into_iter().map(|(id, s)| (id.into(), s.into_iter().map(String::from).collect())).collect();
    assert_eq!(on(&local), expected);
    let mut settings = local.settings();
    settings.contexts.insert("talk".into(), 4096);
    let list = presets(&local.models.lock().unwrap(), &settings);
    assert!(list.contains("[talk]\nmodel = ") && list.contains("ctx-size = 4096") && list.contains("ctx-size = 8192"), "never more than the model can: {list}");
    assert!(list.contains("mmproj = ") && list.contains("embedding = true") && list.contains("reranking = true"));
    assert_eq!(local.store.config().uses["chat"], ["this-computer/big"]);
    drop(place);
}

#[test]
fn a_model_turned_off_stays_off_and_a_gone_one_is_forgotten() {
    let (place, local) = with(&[("a.gguf", weights("llama", &[])), ("b.gguf", weights("llama", &[]))]);
    local.store.update(|c| c.switch_model("chat", "this-computer/a", false, &[])).unwrap();
    put(&place.0.join("models/c.gguf"), &weights("llama", &[]));
    local.refresh().unwrap();
    assert_eq!(ids(&local), ["b", "c"]);
    std::fs::remove_file(place.0.join("models/b.gguf")).unwrap();
    local.refresh().unwrap();
    assert_eq!(ids(&local), ["c"]);
}

#[tokio::test]
async fn only_our_own_files_are_deleted() {
    let (place, local) = with(&[("mine/mine.gguf", weights("llama", &[])), ("mine/mmproj-F16.gguf", weights("clip", &[]))]);
    let other = place.0.join("other program");
    put(&other.join("theirs.gguf"), &weights("llama", &[]));
    local.save(LocalSettings { folders: vec![other.display().to_string(), " ".into()], ..local.settings() }).await.unwrap();
    assert_eq!(ids(&local), ["mine", "theirs"]);
    assert!(local.delete("theirs").await.unwrap_err().contains("another program") && other.join("theirs.gguf").exists());
    local.delete("mine").await.unwrap();
    assert!(!place.0.join("models/mine").exists());
    assert_eq!(ids(&local), ["theirs"]);
    assert!(local.save(LocalSettings { folders: vec!["relative".into()], ..local.settings() }).await.is_err());
}

type Asked = Arc<Mutex<Vec<String>>>;

/// Speaks like the router of llama-server; "old" is loaded and holds everything.
async fn router(memory: u64) -> (Up, Asked) {
    let asked = Asked::default();
    let answer = move |State(asked): State<Asked>, uri: Uri, body: String| async move {
        asked.lock().unwrap().push(format!("{uri} {body}"));
        let size = |n: u64| json!({"devices": [{"kind": "host", "model": n, "context": 0, "compute": 0}]});
        Json(json!({"data": [
            {"id": "old", "status": {"value": "loaded"}, "memory": {"min": size(memory), "effective": size(memory)}},
            {"id": "new", "status": {"value": "unloaded"}, "memory": {"min": size(memory), "effective": null}}]}))
    };
    let app = axum::Router::new().fallback(answer).with_state(asked.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (Up { process: None, base, key: "secret".into(), build: "cpu".into() }, asked)
}

fn target(local: &Local, model: &str) -> Target {
    Target { provider: local.store.config().providers[0].clone(), model: model.into(), key: String::new() }
}

#[tokio::test]
async fn a_request_goes_to_the_engine_unless_the_model_is_too_big() {
    let (_place, local) = with(&[("old.gguf", weights("llama", &[])), ("new.gguf", weights("llama", &[]))]);
    let (up, asked) = router(MB).await;
    let base = up.base.clone();
    *local.up.lock().await = Some(up);
    let mut to = target(&local, "new");
    local.ready(&mut to).await.unwrap();
    assert_eq!((to.provider.base_url, to.key.as_str()), (format!("{base}/v1"), "secret"));
    assert!(!asked.lock().unwrap().iter().any(|a| a.contains("unload")), "there is room for both");

    // More than any computer has.
    let (up, _) = router(1 << 50).await;
    *local.up.lock().await = Some(up);
    let refused = local.ready(&mut target(&local, "new")).await.unwrap_err();
    assert_eq!((refused.code, refused.failover), ("model_too_big", Failover::Safe));
    assert!(refused.message.contains("GB") && refused.message.contains("smaller model"), "{}", refused.message);
    local.ready(&mut target(&local, "old")).await.expect("it is loaded: nothing to refuse");
    local.store.update(|c| { c.local.care = "off".into(); Ok(()) }).unwrap();
    local.ready(&mut target(&local, "new")).await.expect("the user said so");

    local.store.update(|c| { c.local.paused = true; Ok(()) }).unwrap();
    assert_eq!(local.ready(&mut target(&local, "old")).await.unwrap_err().code, "local_paused");
}

#[tokio::test]
async fn what_rested_longest_leaves_first_and_no_more_than_needed() {
    let (_place, local) = with(&[]);
    let (up, asked) = router(MB).await;
    let seen = |gb: u64| Seen { state: "loaded".into(), need: None, held: Some((0, gb * GB)) };
    let now = HashMap::from([("a".to_string(), seen(4)), ("b".to_string(), seen(4)), ("c".to_string(), seen(4))]);
    local.asked.lock().unwrap().extend([("b".to_string(), Instant::now()), ("a".to_string(), Instant::now() + Duration::from_secs(5))]);
    let room = Room { ram_total: 16 * GB, ram_free: GB, ram_ours: 12 * GB, ..Default::default() };
    local.make_room(&up, &now, &room, 8 * GB).await;
    let left: Vec<String> = asked.lock().unwrap().iter().map(|a| a.split(' ').next_back().unwrap().to_string()).collect();
    assert_eq!(left, [r#"{"model":"c"}"#, r#"{"model":"b"}"#], "one nobody asked for, then the older");
}

#[test]
fn the_version_that_suits_the_card() {
    let with = |name: &str, nvidia: bool, driver: u32| Machine { cards: vec![machine::Card { name: name.into(), total: 8 * GB, nvidia, driver, ..Default::default() }], ..Default::default() };
    if cfg!(all(any(windows, target_os = "linux"), target_arch = "x86_64")) {
        assert_eq!(suits(&with("NVIDIA GeForce RTX 5080", true, 591)), "cuda");
        assert_eq!(suits(&with("NVIDIA GeForce GTX 1080", true, 580)), "cuda12");
        assert_eq!(suits(&with("NVIDIA GeForce RTX 3060", true, 470)), "vulkan", "its driver is too old for CUDA");
        assert_eq!(suits(&with("AMD Radeon RX 7800 XT", false, 0)), "vulkan");
        assert_eq!(suits(&Machine::default()), "cpu");
    }
    assert!(Build::here().next().is_some(), "every system we ship for has a build");
    for build in &BUILDS {
        assert!(build.files.iter().all(|(name, size, sha)| name.contains("llama") && *size > MB && sha.len() == 64));
    }
    for ready in &READY {
        assert!(ready.sha256.len() == 64 && ready.revision.len() == 40 && ready.eyes.is_none_or(|e| e.1.len() == 64), "{}", ready.id);
    }
}

#[test]
fn log_lines_keep_their_numbers() {
    let place = Place(std::env::temp_dir().join(format!("omni-log-{}", rand::random::<u64>())));
    put(&place.0.join("l"), b"0.02.663.744 I srv load: one\n[61707] 0.00.014.178 W cmn init: two\nplain\n");
    let all = log_lines(&place.0.join("l"), None);
    assert_eq!((all["last"].as_u64(), &all["lines"][1]["lvl"], &all["lines"][1]["msg"]), (Some(3), &json!("warn"), &json!("W cmn init: two")));
    assert_eq!(all["lines"][2]["msg"], "plain");
    let rest = log_lines(&place.0.join("l"), Some(2));
    assert_eq!((rest["lines"].as_array().unwrap().len(), &rest["lines"][0]["id"]), (1, &json!(3)));
    assert_eq!(log_lines(&place.0.join("none"), None)["last"], 0);
}

/// The real llama.cpp on the processor, by hand: cargo test the_real_engine -- --ignored --nocapture
#[tokio::test]
#[ignore = "needs .local/engine with llama.cpp and a small model"]
async fn the_real_engine_starts_answers_and_ends() {
    let there = Path::new(env!("CARGO_MANIFEST_DIR")).join("../.local/engine").canonicalize().unwrap();
    let there = PathBuf::from(there.display().to_string().replace(r"\\?\", ""));
    let (place, local) = with(&[]);
    let engines = place.0.join(format!("engines/llama-{VERSION}-cpu"));
    for file in std::fs::read_dir(there.join(format!("llama-{VERSION}-cpu"))).unwrap().flatten() {
        std::fs::copy(file.path(), engines.join(file.file_name())).unwrap();
    }
    local.save(LocalSettings { folders: vec![there.join("models").display().to_string()], context: 2048, ..local.settings() }).await.unwrap();
    let model = ids(&local)[0].clone();
    let mut to = target(&local, &model);
    let began = Instant::now();
    local.ready(&mut to).await.unwrap();
    println!("ready after {:?}", began.elapsed());
    let body = json!({"model": model, "max_tokens": 16, "messages": [{"role": "user", "content": "Say hello."}]});
    let answer: Value = local.client.post(format!("{}/chat/completions", to.provider.base_url)).bearer_auth(&to.key).json(&body).send().await.unwrap().json().await.unwrap();
    println!("answered after {:?}: {}", began.elapsed(), answer["choices"][0]["message"]["content"]);
    let view = serde_json::to_value(local.view().await).unwrap();
    println!("{:#}\n{:#}", view["models"], view["machine"]);
    assert_eq!((&view["running"], &view["models"][0]["state"]), (&json!(true), &json!("loaded")));
    let live = local.live(None).await.unwrap();
    println!("{:#}\n{:#}", live["metrics"], live["slots"][0]);
    assert!(live["metrics"]["live"]["tok_s"].as_f64().unwrap() > 0.0 && live["logs"]["last"].as_u64().unwrap() > 10);
    local.unload(None).await.unwrap();
    assert_eq!(serde_json::to_value(local.view().await).unwrap()["models"][0]["state"], "unloaded");
    local.stop().await;
    assert!(local.up.lock().await.is_none());
}
