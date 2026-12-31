use super::*;
use crate::config::Config;
use crate::store::save_config;
use crate::vault::MemoryVault;
use axum::extract::{Path as Part, State};
use axum::routing::{get as on_get, post};
use axum::{Json, Router};

struct Place(PathBuf);

impl Drop for Place {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn place() -> Place {
    let dir = std::env::temp_dir().join(format!("omni-comfy-{}", rand::random::<u64>()));
    std::fs::create_dir_all(&dir).unwrap();
    Place(dir)
}

fn put(path: PathBuf) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, b"x").unwrap();
}

fn comfy_in(dir: &Path) {
    for file in ["main.py", "nodes.py", "comfy/sd.py"] {
        put(dir.join(file));
    }
}

fn comfy(place: &Place) -> Comfy {
    save_config(&Config::default(), &place.0.join("config.json")).unwrap();
    Comfy::new(place.0.join("comfyui"), Arc::new(Store::new(Arc::new(MemoryVault::default()), place.0.join("config.json"), vec![])), Default::default())
}

#[test]
fn a_portable_copy_is_known_from_its_outer_and_its_inner_folder() {
    let place = place();
    let root = place.0.join("ComfyUI_windows_portable");
    comfy_in(&root.join("ComfyUI"));
    put(root.join("python_embeded/python.exe"));
    let copy = recognise(&root).unwrap();
    assert_eq!((copy.kind, &copy.folder), ("portable", &root));
    assert_eq!(recognise(&root.join("ComfyUI")), Some(copy));
    assert_eq!(recognise(&place.0), None);
}

#[test]
fn a_copy_of_comfy_desktop_gets_its_own_models_and_folders() {
    let place = place();
    let root = place.0.join("Comfy-Desktop/ComfyUI-Installs/ComfyUI");
    comfy_in(&root.join("ComfyUI"));
    put(root.join("standalone-env/python.exe"));
    put(root.join("ComfyUI/.venv/Scripts/python.exe"));
    let shared = place.0.join("Comfy-Desktop/ComfyUI-Shared");
    std::fs::create_dir_all(shared.join("output")).unwrap();
    let data = place.0.join("data");
    put(data.join("instance-model-paths/inst-1.yaml"));
    std::fs::write(data.join("installations.json"), json!([{"id": "inst-1", "installPath": root}, {"id": "gone", "installPath": place.0.join("none")}]).to_string()).unwrap();
    let found = of_desktop(&data);
    assert_eq!(found.len(), 1);
    assert_eq!((found[0].kind, found[0].python.clone()), ("desktop", root.join("ComfyUI/.venv/Scripts/python.exe")));
    assert_eq!(found[0].args[0], "--output-directory");
    assert!(found[0].args[1].ends_with("output") && found[0].args.contains(&"--extra-model-paths-config".to_string()) && !found[0].args.contains(&"--input-directory".to_string()));
}

#[test]
fn the_first_comfy_desktop_keeps_its_files_apart() {
    let place = place();
    let (program, data, files) = (place.0.join("Programs/ComfyUI"), place.0.join("data"), place.0.join("My ComfyUI"));
    comfy_in(&program);
    put(files.join(".venv/Scripts/python.exe"));
    put(data.join("extra_models_config.yaml"));
    std::fs::write(data.join("config.json"), json!({"basePath": files}).to_string()).unwrap();
    assert_eq!(find_old(&program, &data), None, "it was never set up");
    std::fs::create_dir_all(files.join("models")).unwrap();
    let copy = find_old(&program, &data).unwrap();
    assert_eq!((copy.kind, copy.models(), copy.main.clone()), ("old_desktop", files.join("models"), program.join("main.py")));
    assert_eq!((copy.args.len(), copy.args[0].as_str(), copy.args[2].as_str()), (4, "--base-directory", "--extra-model-paths-config"));
}

#[test]
fn a_copy_made_by_hand_needs_its_python() {
    let place = place();
    comfy_in(&place.0);
    assert_eq!(recognise(&place.0), None);
    put(place.0.join("venv/Scripts/python.exe"));
    assert_eq!(recognise(&place.0).unwrap().kind, "folder");
}

#[derive(Default)]
struct Fake {
    prompts: Mutex<Vec<Value>>,
    stopped: Mutex<Vec<Value>>,
    /// "error", "memory", "never" or "" = a picture.
    how: &'static str,
}

/// Speaks as ComfyUI does (server.py, 0.43).
async fn fake(how: &'static str) -> (Arc<Fake>, Provider) {
    let state = Arc::new(Fake { how, ..Default::default() });
    let app = Router::new()
        .route("/system_stats", on_get(|| async { Json(json!({"system": {"comfyui_version": "0.43.0"}, "devices": []})) }))
        .route("/models/{folder}", on_get(|Part(folder): Part<String>| async move {
            Json(match folder.as_str() {
                "diffusion_models" => json!(["z_image_turbo_bf16.safetensors", "flux-2-klein-4b-fp8.safetensors", "flux1-dev.safetensors"]),
                "text_encoders" => json!(["qwen_3_4b.safetensors"]),
                "vae" => json!(["ae.safetensors", "flux2-vae.safetensors"]),
                _ => json!([]),
            })
        }))
        .route("/upload/image", post(|| async { Json(json!({"name": "up.png", "subfolder": "omni-ai-hub", "type": "input"})) }))
        .route("/prompt", post(|State(s): State<Arc<Fake>>, Json(body): Json<Value>| async move {
            s.prompts.lock().unwrap().push(body);
            Json(json!({"prompt_id": "p1", "number": 1, "node_errors": {}}))
        }))
        .route("/history/{id}", on_get(|State(s): State<Arc<Fake>>| async move {
            let broken = |kind: &str, text: &str| json!({"p1": {"outputs": {}, "status": {"status_str": "error", "messages": [["execution_start", {}], ["execution_error", {"node_type": "KSampler", "exception_type": kind, "exception_message": text}]]}}});
            Json(match s.how {
                "never" => json!({}),
                "error" => broken("ValueError", "bad shape"),
                "memory" => broken("torch.OutOfMemoryError", "Allocation on device"),
                _ => json!({"p1": {"status": {"status_str": "success"}, "outputs": {"9": {"images": [{"filename": "a.png", "subfolder": "", "type": "temp"}]}}}}),
            })
        }))
        .route("/view", on_get(|| async { &b"PICTURE"[..] }))
        .route("/queue", post(|State(s): State<Arc<Fake>>, Json(body): Json<Value>| async move { s.stopped.lock().unwrap().push(body); }))
        .route("/interrupt", post(|State(s): State<Arc<Fake>>, Json(body): Json<Value>| async move { s.stopped.lock().unwrap().push(body); }))
        .with_state(state.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base_url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await });
    (state, Provider { id: "comfyui".into(), name: "ComfyUI".into(), base_url, preset: PRESET.into(), ..Default::default() })
}

fn wish() -> Wish {
    Wish { prompt: "a red fox".into(), width: 1024, height: 1024, seed: 1, ..Default::default() }
}

#[tokio::test]
async fn a_picture_is_made_and_brought_back() {
    let place = place();
    let (fake, provider) = fake("").await;
    let comfy = comfy(&place);
    let models = list_models(&comfy.client, &provider).await.unwrap();
    assert_eq!(models.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(), ["z_image_turbo_bf16", "flux-2-klein-4b-fp8"]);
    let made = comfy.make(&provider, "z_image_turbo_bf16", wish(), &[]).await.unwrap();
    assert_eq!(made, [base64::engine::general_purpose::STANDARD.encode(b"PICTURE")]);
    comfy.make(&provider, "flux-2-klein-4b-fp8", wish(), &[b"\x89PNG....".to_vec()]).await.unwrap();
    let sent = fake.prompts.lock().unwrap().clone();
    assert!(sent[0]["prompt"].to_string().contains("a red fox") && sent[1]["prompt"].to_string().contains("omni-ai-hub/up.png"));
    assert!(fake.stopped.lock().unwrap().is_empty());
    let bad = comfy.make(&provider, "flux-2-klein-4b-fp8", wish(), &[b"text".to_vec()]).await.unwrap_err();
    assert_eq!(bad.code, "invalid_image");
}

#[tokio::test]
async fn one_on_another_computer_is_asked_but_never_started_or_looked_up_here() {
    let place = place();
    let comfy = comfy(&place);
    let (_, ours) = fake("").await;
    let (sent, far) = fake("").await;
    let far = Provider { id: "comfyui-2".into(), name: "ComfyUI 2".into(), ..far };
    comfy.store.update(|c| { c.providers = [&ours, &far].map(|p| Provider { kind: "llm".into(), ..p.clone() }).into(); Ok(()) }).unwrap();
    assert!(comfy.is_mine(&ours) && !comfy.is_mine(&far));
    comfy.make(&far, "z_image_turbo_bf16", wish(), &[]).await.unwrap();
    assert_eq!(sent.prompts.lock().unwrap().len(), 1);
    // Gone: the files and the copy of this computer do not stand in for it.
    let gone = Provider { base_url: "http://127.0.0.1:9".into(), ..far };
    assert!(comfy.models(&gone).await.is_none());
    let error = comfy.make(&gone, "z_image_turbo_bf16", wish(), &[]).await.unwrap_err();
    assert!(error.message.starts_with("ComfyUI 2 does not answer"), "{}", error.message);
}

#[tokio::test]
async fn a_failure_is_told_in_plain_words() {
    let place = place();
    let comfy = comfy(&place);
    let (_, provider) = fake("error").await;
    let error = comfy.make(&provider, "z_image_turbo_bf16", wish(), &[]).await.unwrap_err();
    assert!(error.message.contains("KSampler: bad shape"), "{}", error.message);
    let (_, provider) = fake("memory").await;
    assert_eq!(comfy.make(&provider, "z_image_turbo_bf16", wish(), &[]).await.unwrap_err().code, "model_too_big");
    let nobody = Provider { base_url: "http://127.0.0.1:9".into(), ..provider };
    assert_eq!(comfy.make(&nobody, "z_image_turbo_bf16", wish(), &[]).await.unwrap_err().code, "comfyui_not_running");
}

#[tokio::test]
async fn a_picture_nobody_waits_for_is_stopped() {
    let place = place();
    let (fake, provider) = fake("never").await;
    let comfy = comfy(&place);
    assert!(tokio::time::timeout(Duration::from_millis(1500), comfy.make(&provider, "z_image_turbo_bf16", wish(), &[])).await.is_err());
    for _ in 0..50 {
        if fake.stopped.lock().unwrap().len() == 2 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert_eq!(*fake.stopped.lock().unwrap(), [json!({"delete": ["p1"]}), json!({"prompt_id": "p1"})]);
    assert_eq!(*comfy.working.lock().unwrap(), 0);
}

#[tokio::test]
async fn a_workflow_of_the_user_is_kept_used_and_deleted() {
    let place = place();
    let (fake, provider) = fake("").await;
    let comfy = comfy(&place);
    let text = r#"{"1": {"class_type": "X", "inputs": {"words": "%prompt%"}}}"#;
    assert_eq!(comfy.save_workflow("../My look.json", text).unwrap(), "-My look");
    assert!(comfy.save_workflow("x", "{}").is_err());
    let id = comfy.own_models()[0].id.clone();
    comfy.make(&provider, &id, wish(), &[]).await.unwrap();
    assert_eq!(fake.prompts.lock().unwrap()[0]["prompt"]["1"]["inputs"]["words"], "a red fox");
    assert!(comfy.delete_workflow("../config").is_err());
    comfy.delete_workflow("-My look").unwrap();
    assert!(comfy.own_models().is_empty());
}

#[test]
fn a_job_waits_only_while_another_one_is_before_it() {
    let queue = json!({"queue_running": [[1, "a", {}]], "queue_pending": [[2, "b", {}]]});
    assert_eq!([stands_in(&queue, "a"), stands_in(&queue, "b"), stands_in(&json!({}), "b")], [false, true, false]);
}

#[test]
fn a_deleted_model_takes_only_the_loras_nothing_else_uses() {
    let place = place();
    let at = |name: &str| { let path = place.0.join(name); put(path.clone()); (name.to_string(), path) };
    let lora = |name: &str| (format!("{name}.safetensors"), Some(at(&format!("{name}.safetensors")).1));
    let files = [lora("wan22_i2v_camera"), lora("wan22_t2v_film"), lora("z_image_ink")];
    let loras = crate::comfy_loras::all(&files, &Default::default(), &place.0);
    let wan = [at("wan2.2_i2v_high_noise_14B.safetensors"), at("wan2.2_i2v_low_noise_14B.safetensors")];
    let flows = [("uses wan2.2_i2v_low_noise_14B.safetensors".to_string(), "Mine".to_string())];
    let names = |f: &ModelFiles| f.files.iter().map(|f| f.name.clone()).collect::<Vec<_>>();
    let alone = goes_with("wan2.2_i2v_high_noise_14B", &wan, &[], "", &loras, &flows);
    assert_eq!(names(&alone), ["wan2.2_i2v_high_noise_14B.safetensors", "wan2.2_i2v_low_noise_14B.safetensors", "wan22_i2v_camera.safetensors"]);
    assert_eq!((alone.shared.len(), alone.workflows), (0, vec!["Mine".to_string()]));
    // Another one of its kind is there: the LoRAs stay.
    let two = [wan.to_vec(), vec![at("wan2.2_i2v_high_noise_14B_Q4.gguf")]].concat();
    let shared = goes_with("wan2.2_i2v_high_noise_14B", &two, &[], "", &loras, &[]);
    assert_eq!((names(&shared).len(), shared.shared), (2, vec!["wan2.2_i2v_high_noise_14B_Q4".to_string()]));
    // One whose name says nothing takes no LoRAs.
    assert_eq!(names(&goes_with("something", &[at("something.safetensors")], &[], "", &loras, &[])), ["something.safetensors"]);
}

#[test]
fn a_text_encoder_goes_only_when_no_model_here_needs_it() {
    let place = place();
    let at = |name: &str| { let path = place.0.join(name); put(path.clone()); (name.to_string(), path) };
    let part = |kind, name: &str| { let (name, path) = at(name); (kind, name, path) };
    let parts = [part("text encoder", "qwen_3_4b.safetensors"), part("text encoder", "umt5_xxl_fp8_e4m3fn_scaled.safetensors"), part("VAE", "ae.safetensors"), part("VAE", "my_own.safetensors")];
    let (image, klein, other) = (at("z_image_turbo_bf16.safetensors"), at("flux-2-klein-4b-fp8.safetensors"), at("my_model.safetensors"));
    let names = |stay: &[&(String, std::path::PathBuf)], written: &str| spare(&parts, stay, written).into_iter().map(|f| f.name.replace(".safetensors", "")).collect::<Vec<_>>();
    // Both need the same text encoder; what we do not know stays.
    assert_eq!(names(&[&klein], ""), ["umt5_xxl_fp8_e4m3fn_scaled", "ae"]);
    assert_eq!(names(&[&klein], "a workflow with ae.safetensors"), ["umt5_xxl_fp8_e4m3fn_scaled"]);
    assert!(names(&[&klein, &other], "").is_empty());
    assert_eq!(names(&[], "").len(), 4);
    let gone = goes_with("z_image_turbo_bf16", &[image, klein], &parts, "", &[], &[]);
    assert_eq!(gone.files.iter().map(|f| f.kind).collect::<Vec<_>>(), ["model", "text encoder", "VAE"]);
}

#[tokio::test]
async fn a_lora_is_deleted_by_its_id_and_nothing_else() {
    let place = place();
    comfy_in(&place.0.join("mine/ComfyUI"));
    put(place.0.join("mine/python_embeded/python.exe"));
    let loras = place.0.join("mine/ComfyUI/models/loras");
    for name in ["ink.safetensors", "oil.safetensors"] {
        put(loras.join(name));
    }
    let (_, mut provider) = fake("").await;
    provider.preset = PRESET.into();
    let comfy = comfy(&place);
    comfy.store.update(|c| { c.comfy_folder = place.0.join("mine").display().to_string(); c.providers = vec![provider.clone()]; c.loras.insert("ink".into(), Default::default()); Ok(()) }).unwrap();
    assert!(comfy.delete_loras(&provider, &["../oil".into()]).await.is_err());
    comfy.delete_loras(&provider, &["ink".into()]).await.unwrap();
    assert!(!loras.join("ink.safetensors").exists() && loras.join("oil.safetensors").exists() && comfy.store.config().loras.is_empty());
}
