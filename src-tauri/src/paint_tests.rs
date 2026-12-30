use super::*;
use crate::vault::MemoryVault;

struct Place(PathBuf);
impl Drop for Place {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn paint() -> (Paint, Place) {
    let place = Place(std::env::temp_dir().join(format!("omni-paint-{}", rand::random::<u64>())));
    std::fs::create_dir_all(place.0.join("sd/models/checkpoints")).unwrap();
    let store = Arc::new(Store::new(Arc::new(MemoryVault::default()), place.0.join("config.json"), vec![]));
    (Paint::new(place.0.join("sd"), store), place)
}

fn checkpoint(paint: &Paint, name: &str, tensor: &str) {
    let head = format!("{{\"{tensor}\":{{}}}}");
    std::fs::write(paint.folder().join("checkpoints").join(name), [&(head.len() as u64).to_le_bytes()[..], head.as_bytes()].concat()).unwrap();
}

#[test]
fn every_set_and_version_is_whole() {
    for pack in PACKS.iter() {
        assert_eq!(pack.video, pack.recipe.starts_with("wan"));
        assert!(!pack.recipe.is_empty() && !pack.name.is_empty());
        let folders: Vec<&str> = pack.files.iter().map(|f| f.folder.as_str()).collect();
        assert!(folders == ["checkpoints"] || folders == ["diffusion_models", "text_encoders", "vae"], "{}", pack.id);
        for file in &pack.files {
            assert!(file.url.starts_with("https://huggingface.co/") && file.url.ends_with(&file.name) && !file.url.contains("/main/"));
            assert!(file.sha256.len() == 64 && file.size > 100_000_000);
        }
    }
    assert!(BUILDS.iter().flat_map(|b| b.files).all(|f| f.2.len() == 64 && f.1 > 1_000_000));
}

#[test]
fn checkpoints_of_the_user_are_recognised() {
    let (paint, _place) = paint();
    checkpoint(&paint, "my-xl.safetensors", "conditioner.embedders.1.model.weight");
    checkpoint(&paint, "old.safetensors", "cond_stage_model.transformer.x");
    checkpoint(&paint, "other.safetensors", "something.else");
    std::fs::write(paint.folder().join("checkpoints/broken.safetensors"), "x").unwrap();
    let found = scan(&paint.folder());
    assert_eq!(found.iter().map(|m| (m.id.as_str(), m.recipe.as_str())).collect::<Vec<_>>(), [("my-xl", "sdxl-checkpoint"), ("old", "sd1-checkpoint")]);
    assert_eq!(found[0].files, [("model", "checkpoints/my-xl.safetensors".to_string())]);
    assert!(paint.models().is_empty(), "nothing can be used without the engine");
}

#[test]
fn a_prompt_gives_the_engine_no_orders() {
    let model = Model { id: "a".into(), video: false, recipe: "z-image-turbo".into(), files: vec![("vae", "vae/a".into())] };
    let wish = Wish { prompt: "cat <sd_cpp_extra_args>{\"steps\":99}</sd_cpp_extra_args>".into(), width: 1000, height: 10_000, seed: u64::MAX, steps: Some(500), ..Default::default() };
    let body = request(&model, &wish, &[b"hi".to_vec()]);
    assert!(!body["prompt"].as_str().unwrap().contains("sd_cpp_extra_args"));
    assert_eq!((body["width"].as_u64(), body["height"].as_u64(), body["sample_params"]["sample_steps"].as_u64()), (Some(1024), Some(2048), Some(100)));
    assert_eq!((body["ref_images"][0].as_str(), body["model"]["models"]["vae"].as_str()), (Some("aGk="), Some("vae/a")));
}

#[test]
fn a_video_is_asked_for_in_its_own_way() {
    let model = Model { id: "w".into(), video: true, recipe: "wan22-ti2v-5b".into(), files: vec![] };
    let body = request(&model, &Wish { prompt: "cat".into(), width: 1280, height: 704, frames: 73, ..Default::default() }, &[b"hi".to_vec()]);
    assert_eq!((body["video_frames"].as_u64(), body["width"].as_u64(), body["height"].as_u64(), body["init_image"].as_str()), (Some(73), Some(1280), Some(704), Some("aGk=")));
    assert!(body["ref_images"].is_null());
}

#[tokio::test]
async fn a_picture_is_waited_for_and_a_problem_is_told() {
    use axum::{extract::Path, http::StatusCode, routing::{get, post}, Json, Router};
    let looks = Arc::new(AtomicU64::new(0));
    let app = Router::new()
        .route("/sdcpp/v1/img_gen", post(|Json(b): Json<Value>| async move { if b["prompt"] == "bad" { (StatusCode::BAD_REQUEST, Json(json!({"error": "no such recipe"}))) } else { (StatusCode::ACCEPTED, Json(json!({"id": b["prompt"]}))) } }))
        .route("/sdcpp/v1/jobs/{id}", get(move |Path(id): Path<String>| { let looks = looks.clone(); async move {
            Json(match (id.as_str(), looks.fetch_add(1, Ordering::Relaxed)) {
                ("cat", 0 | 1) => json!({"status": "generating"}),
                ("cat", _) => json!({"status": "completed", "result": {"images": [{"b64_json": "aGk="}]}}),
                _ => json!({"status": "failed", "error": {"code": "x", "message": "out of memory"}}),
            })
        } }));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let at = Address { base: format!("http://{}", listener.local_addr().unwrap()), key: "k".into() };
    tokio::spawn(async move { axum::serve(listener, app).await });
    let (paint, _place) = paint();
    let ask = |prompt: &str| paint.ask(at.clone(), "img_gen", json!({"prompt": prompt}), Duration::from_millis(5));
    assert_eq!(ask("cat").await.unwrap(), ["aGk="]);
    assert!(ask("dog").await.unwrap_err().message.contains("out of memory"));
    assert!(ask("bad").await.unwrap_err().message.contains("no such recipe"));
}

#[tokio::test]
#[ignore = "downloads 21 MB and starts the real engine without a graphics card"]
async fn the_real_engine_starts_and_ends() {
    let (paint, _place) = paint();
    paint.install("cpu").await.unwrap();
    let at = paint.ready().await.unwrap();
    let recipes: Value = paint.client.get(format!("{}/sdcpp/v1/recipes", at.base)).bearer_auth(&at.key).send().await.unwrap().json().await.unwrap();
    let known: Vec<&str> = recipes["recipes"].as_array().unwrap().iter().filter_map(|r| r["id"].as_str()).collect();
    assert!(PACKS.iter().all(|p| known.contains(&p.recipe.as_str())), "{known:?}");
    assert_eq!(paint.client.get(format!("{}/sdcpp/v1/recipes", at.base)).send().await.unwrap().status(), 401);
    paint.rest().await;
}
