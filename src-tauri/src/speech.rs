//! Voices and hearing on this computer: Kokoro, Piper and Supertonic speak, Parakeet and Whisper hear. All run on
//! ONNX Runtime in a small program of their own (helper.rs); nothing of them is inside the Hub.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, OnceLock};

use base64::Engine;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::downloads::{Get, What};
use crate::engine::{self, Package};
use crate::helper::Helper;
use crate::sound::Sound;
use crate::store::Store;
use crate::tools::Tools;
use crate::upstream::{Failover, OfferedModel, UpstreamError};

/// The ids of their presets.
pub const ENGINES: [&str; 5] = ["kokoro", "piper", "supertonic", "parakeet", "whisper"];
/// What they need is taken as it was on this day.
const AS_OF: &str = "2026-12-29T00:00:00Z";
const SCRIPT: &str = include_str!("speech_here.py");
const KOKORO_FILES: &str = "https://github.com/thewh1teagle/kokoro-onnx/releases/download/model-files-v1.1";
const PIPER_FILES: &str = "https://huggingface.co/rhasspy/piper-voices/resolve/b35e8d70c72a6e090b48d2886a80bce91d8a9593";
const PARAKEET_FILES: &str = "https://huggingface.co/istupakov/parakeet-tdt-0.6b-v3-onnx/resolve/14bad591109f9512ad41f964d38c55b3c5d4a67e";
const WHISPER_FILES: &str = "https://huggingface.co/onnx-community/whisper-large-v3-turbo/resolve/20ccdf3fb3c2a33b7f66a4da0ce50b4b1c2db0c0";
const SUPERTONIC_FILES: &str = "https://huggingface.co/Supertone/supertonic-3/resolve/3cadd1ee6394adea1bd021217a0e650ede09a323";
/// Every voice of Supertonic speaks all of them.
const SUPERTONIC_LANGUAGES: &str = "ar bg cs da de el en es et fi fr hi hr hu id it ja ko lt lv nl pl pt ro ru sk sl sv tr uk vi";
const PARAKEET_LANGUAGES: &str = "bg cs da de el en es et fi fr hr hu it lt lv mt nl pl pt ro ru sk sl sv uk";
/// Public domain, so it can be the first one for everybody.
const PIPER_FIRST: &str = "en_US-ljspeech-medium";
/// Japanese and Chinese are left out: they need another way of reading letters.
const KOKORO_VOICES: &str = "af_heart af_alloy af_aoede af_bella af_jessica af_kore af_nicole af_nova af_river af_sarah af_sky am_adam am_echo am_eric am_fenrir am_liam \
    am_michael am_onyx am_puck am_santa bf_alice bf_emma bf_isabella bf_lily bm_daniel bm_fable bm_george bm_lewis ef_dora em_alex em_santa ff_siwis hf_alpha hf_beta \
    hm_omega hm_psi if_sara im_nicola pf_dora pm_alex pm_santa";

/// A voice of Piper (piper_voices.json, made from their own list).
#[derive(Deserialize)]
struct PiperVoice {
    id: String,
    file: String,
    size: u64,
    sha256: String,
    settings: u64,
    settings_sha256: String,
    /// "" = free for everything; else what to know.
    note: String,
}

fn piper_voices() -> &'static [PiperVoice] {
    static LIST: OnceLock<Vec<PiperVoice>> = OnceLock::new();
    LIST.get_or_init(|| serde_json::from_str(include_str!("../piper_voices.json")).expect("piper_voices.json"))
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Device {
    id: &'static str,
    name: &'static str,
    note: &'static str,
}

/// Where they can run on this computer.
pub fn devices(nvidia: bool) -> Vec<Device> {
    let mut list = vec![Device { id: "cpu", name: "Processor", note: "Works everywhere and leaves the graphics card to other models. Fast enough for all but Whisper, which needs some seconds." }];
    if cfg!(all(target_arch = "x86_64", any(windows, target_os = "linux"))) {
        if nvidia {
            list.push(Device { id: "cuda", name: "NVIDIA (CUDA)", note: "The fastest for Kokoro and for hearing. Downloads about 0.8 GB more, and takes memory of the graphics card." });
        }
        let note = if cfg!(windows) { "AMD, Intel or NVIDIA, through Direct3D 12." } else { "AMD, Intel or NVIDIA, through Vulkan." };
        list.push(Device { id: "gpu", name: "Any graphics card", note });
    }
    list
}

/// What the program needs, for uv.
fn header(engine: &str, device: &str) -> String {
    let runtime = match device {
        "cuda" => "onnxruntime-gpu[cuda,cudnn]==1.32.0",
        "gpu" => "onnxruntime-webgpu==1.27.0",
        _ => "onnxruntime==1.32.0",
    };
    let library = match engine {
        "kokoro" => "kokoro-onnx==0.7.0",
        "piper" => "piper-tts==1.9.3",
        "supertonic" => "supertonic==1.3.1",
        _ => "onnx-asr==0.13.0",
    };
    // The libraries ask for the plain runtime, which would lie over the chosen one.
    let instead = if device == "cpu" { "" } else { "# override-dependencies = [\"onnxruntime; sys_platform == 'never'\"]\n" };
    format!("# /// script\n# requires-python = \"==3.12.*\"\n# dependencies = [\"{library}\", \"{runtime}\", \"soundfile==0.14.0\", \"av==19.1.0\"]\n# [tool.uv]\n# exclude-newer = \"{AS_OF}\"\n{instead}# ///\n")
}

/// (name on the disk, where it comes from)
fn files(engine: &str, device: &str, voice: &str) -> Vec<(String, Package)> {
    let package = |url: String, size: u64, sha256: &str| Package { url, size, sha256: sha256.into() };
    let from = |base: &str, list: &[(&str, u64, &str)]| list.iter().map(|(name, size, sha)| (name.to_string(), package(format!("{base}/{name}"), *size, sha))).collect::<Vec<_>>();
    match engine {
        "kokoro" => from(KOKORO_FILES, &[
            ("kokoro-v1.0.onnx", 325_505_369, "beb0d1848dee9a49da392cc3df26958d46cfa35d321edf434f52949153f0df3a"),
            ("voices-v1.0.bin", 28_214_398, "bca610b8308e8d99f32e6fe4197e7ec01679264efed0cac9140fe9c29f1fbf7d"),
        ]),
        "piper" => piper_voices().iter().filter(|v| v.id == voice).flat_map(|v| {
            let url = format!("{PIPER_FILES}/{}", v.file);
            [(format!("{voice}.onnx.json"), package(format!("{url}.json"), v.settings, &v.settings_sha256)), (format!("{voice}.onnx"), package(url, v.size, &v.sha256))]
        }).collect(),
        "supertonic" => from(SUPERTONIC_FILES, &[
            ("onnx/tts.json", 8253, "42078d3aef1cd43ab43021f3c54f47d2d75ceb4e75f627f118890128b06a0d09"),
            ("onnx/unicode_indexer.json", 277_676, "9bf7346e43883a81f8645c81224f786d43c5b57f3641f6e7671a7d6c493cb24f"),
            ("onnx/duration_predictor.onnx", 3_700_147, "c3eb91414d5ff8a7a239b7fe9e34e7e2bf8a8140d8375ffb14718b1c639325db"),
            ("onnx/text_encoder.onnx", 36_416_150, "c7befd5ea8c3119769e8a6c1486c4edc6a3bc8365c67621c881bbb774b9902ff"),
            ("onnx/vector_estimator.onnx", 256_534_781, "883ac868ea0275ef0e991524dc64f16b3c0376efd7c320af6b53f5b780d7c61c"),
            ("onnx/vocoder.onnx", 101_424_195, "085de76dd8e8d5836d6ca66826601f615939218f90e519f70ee8a36ed2a4c4ba"),
            ("voice_styles/F1.json", 292_046, "bbdec6ee00231c2c742ad05483df5334cab3b52fda3ba38e6a07059c4563dbc2"),
            ("voice_styles/F2.json", 292_423, "7c722c6a72707b1a77f035d67f0d1351ba187738e06f7683e8c72b1df3477fc6"),
            ("voice_styles/F3.json", 290_794, "12f6ef2573baa2defa1128069cb59f203e3ab67c92af77b42df8a0e3a2f7c6ab"),
            ("voice_styles/F4.json", 291_808, "c2fa764c1225a76dfc3e2c73e8aa4f70d9ee48793860eb34c295fff01c2e032b"),
            ("voice_styles/F5.json", 291_479, "45966e73316415626cf41a7d1c6f3b4c70dbc1ba2bee5c1978ef0ce33244fc8d"),
            ("voice_styles/M1.json", 291_748, "e35604687f5d23694b8e91593a93eec0e4eca6c0b02bb8ed69139ab2ea6b0a5b"),
            ("voice_styles/M2.json", 292_055, "b76cbf62bac707c710cf0ae5aba5e31eea1a6339a9734bfae33ab98499534a50"),
            ("voice_styles/M3.json", 290_198, "ea1ac35ccb91b0d7ecad533a2fbd0eec10c91513d8951e3b25fbba99954e159b"),
            ("voice_styles/M4.json", 291_522, "ca8eefad4fcd989c9379032ff3e50738adc547eeb5e221b82593a6d7b3bac303"),
            ("voice_styles/M5.json", 291_469, "dd22b92740314321f8ae11c5e87f8dd60d060f15dd3a632b5adf77f471f77af2"),
        ]),
        "whisper" => {
            let mut list = from(WHISPER_FILES, &[
                ("config.json", 1332, "35cd83669f75bc2867f3b3a4461850392d5e308cd6ea951c3700539883c28df1"),
                ("vocab.json", 1_036_558, "e2aa043ef015641d363d8288e7c241c85e36a5c761fb303598e0710233344387"),
                ("added_tokens.json", 34_648, "3c51f66c4c21f9e126970078f11ae77a78c74aee8df606ee9daba86e467108e0"),
            ]);
            list.extend(from(WHISPER_FILES, if device == "cpu" {
                &[
                    ("onnx/decoder_model_merged_int8.onnx", 439_936_716, "61481bd3be3a445d5a4b9070e8f8b2c6cc4fbbbbdc9f0e7ed048a132b8b84e0d"),
                    ("onnx/encoder_model_int8.onnx", 644_822_094, "e44c0d5cfcc6ad283011602a738fa28dfa1ad7f7540c9503205479072a9cc1ef"),
                ]
            } else {
                &[
                    ("onnx/decoder_model_merged_fp16.onnx", 344_227_339, "fdf10afca73a0c7bf87286cfb96cf7028a9edbc9bb02512509a526f95b126c9d"),
                    ("onnx/encoder_model_fp16.onnx", 1_274_342_603, "fdadc70836e6b028fd5e580417c312208dad073d2d01e509e2d127c1373399d8"),
                ]
            }));
            list
        }
        _ => {
            let mut list = from(PARAKEET_FILES, &[
                ("config.json", 221, "eaab520009b972fb278a2ecdadb80661031aac7d14cda8b23b6a89eefe1ddd1c"),
                ("vocab.txt", 93_939, "d58544679ea4bc6ac563d1f545eb7d474bd6cfa467f0a6e2c1dc1c7d37e3c35d"),
                ("nemo128.onnx", 138_778, "52a876971ab68a567d3654ae5790234601146ca2808381204e00fdc5b99a3c07"),
            ]);
            list.extend(from(PARAKEET_FILES, if device == "cpu" {
                &[
                    ("decoder_joint-model.int8.onnx", 23_543_873, "4a4a463225c6fb65618ce2d26b4a38e825a372a170b7dcbc1cd23a3e6d6dc5b0"),
                    ("encoder-model.int8.onnx", 636_386_400, "9aae7296cc0207f48dab8f983a8a359ec21cf7bdc224d0e70af1a817681cc441"),
                ]
            } else {
                &[
                    ("decoder_joint-model.fp16.onnx", 72_520_894, "71908bef686a06e9be1c75479cc9137bd577709ad1384bd197e432c1dc1da583"),
                    ("encoder-model.fp16.onnx", 1_393_389_769, "ad144c3745d9f87b6832e8e6cff0dc39f38d6f46e75989cc4c1229e8df235bd9"),
                ]
            }));
            list
        }
    }
}

pub fn models(engine: &str) -> Vec<OfferedModel> {
    let (id, service) = match engine {
        "kokoro" => ("kokoro-82m", "tts"),
        "piper" => ("piper", "tts"),
        "supertonic" => ("supertonic-3", "tts"),
        "whisper" => ("whisper-large-v3-turbo", "stt"),
        _ => ("parakeet-tdt-0.6b-v3", "stt"),
    };
    vec![OfferedModel { id: id.into(), services: vec![service.into()], recommended: true, ..Default::default() }]
}

/// "af_heart" is an American woman named Heart.
fn kokoro_voice(id: &str) -> Value {
    let language = match &id[..1] {
        "a" => "en-US",
        "b" => "en-GB",
        "e" => "es-ES",
        "f" => "fr-FR",
        "h" => "hi-IN",
        "i" => "it-IT",
        _ => "pt-BR",
    };
    let name = &id[3..];
    json!({"id": id, "name": format!("{}{}", name[..1].to_uppercase(), &name[1..]), "language": language, "gender": if &id[1..2] == "f" { "female" } else { "male" }})
}

/// "bg_BG-dimitar-medium"
fn piper_voice(voice: &PiperVoice) -> Value {
    let mut parts = voice.id.splitn(2, '-');
    let language = parts.next().unwrap_or_default().replace('_', "-");
    let (name, quality) = parts.next().unwrap_or_default().rsplit_once('-').unwrap_or_default();
    let note = if voice.note.is_empty() { String::new() } else { format!(", {}", voice.note) };
    let mut made = json!({"id": voice.id, "name": format!("{} ({quality}{note})", name.replace('_', " ")), "language": language});
    if !voice.note.is_empty() {
        made["note"] = json!(voice.note);
    }
    made
}

/// Bytes to download before it runs on the processor, without the libraries.
pub fn size(engine: &str) -> u64 {
    files(engine, "cpu", PIPER_FIRST).iter().map(|(_, p)| p.size).sum()
}

pub fn voices(engine: &str) -> Vec<Value> {
    match engine {
        "kokoro" => KOKORO_VOICES.split_whitespace().map(kokoro_voice).collect(),
        "piper" => piper_voices().iter().map(piper_voice).collect(),
        "supertonic" => {
            let languages: Vec<&str> = SUPERTONIC_LANGUAGES.split(' ').collect();
            let voice = |(kind, gender): (&str, &str), n: u8| json!({"id": format!("{kind}{n}"), "name": format!("{kind}{n}"), "languages": languages, "gender": gender});
            [("F", "female"), ("M", "male")].into_iter().flat_map(|kind| (1..=5).map(move |n| (kind, n))).map(|(kind, n)| voice(kind, n)).collect()
        }
        _ => vec![],
    }
}

/// What it speaks or hears; None = nearly everything.
pub fn languages(engine: &str) -> Option<Vec<String>> {
    match engine {
        "whisper" => None,
        "parakeet" => Some(PARAKEET_LANGUAGES.split(' ').map(String::from).collect()),
        _ => Some(crate::media::spoken_in(&voices(engine))),
    }
}

fn wrong(message: impl Into<String>) -> UpstreamError {
    UpstreamError::new(400, message, "invalid_voice", "invalid_request_error")
}

fn failed(message: String) -> UpstreamError {
    UpstreamError::new(502, message, "local_speech_failed", "api_error").failover(Failover::Safe)
}

/// How far a download is; an empty note = nothing goes on.
#[derive(Debug, Clone, Default, Serialize)]
pub struct Progress {
    note: String,
    done: u64,
    size: u64,
}

#[derive(Serialize)]
pub struct View {
    runs_on: String,
    /// What people speak there, "" = found out from the recording. None: it takes no such advice.
    language: Option<String>,
    devices: Vec<Device>,
    progress: Progress,
}

struct One {
    id: &'static str,
    helper: Arc<Helper>,
    progress: Mutex<Progress>,
    /// One download of its files at a time.
    getting: tokio::sync::Mutex<()>,
}

pub struct Speech {
    dir: PathBuf,
    store: Arc<Store>,
    client: reqwest::Client,
    engines: [One; ENGINES.len()],
}

impl Speech {
    pub fn new(tools: Arc<Tools>, store: Arc<Store>, dir: PathBuf) -> Speech {
        let one = |id: &'static str, title| One { id, helper: Arc::new(Helper::new(tools.clone(), id, title)), progress: Default::default(), getting: Default::default() };
        Speech { dir, store, client: engine::client(), engines: [one("kokoro", "Kokoro"), one("piper", "Piper"), one("supertonic", "Supertonic"), one("parakeet", "Parakeet"), one("whisper", "Whisper")] }
    }

    fn one(&self, engine: &str) -> &One {
        self.engines.iter().find(|e| e.id == engine).expect("one of ENGINES")
    }

    fn runs_on(&self, engine: &str) -> String {
        self.store.config().runs_on.get(engine).cloned().unwrap_or_else(|| "cpu".into())
    }

    pub fn view(&self, engine: &str, nvidia: bool) -> View {
        let language = (engine == "whisper").then(|| self.store.config().hearing_language.clone());
        View { runs_on: self.runs_on(engine), language, devices: devices(nvidia), progress: self.one(engine).progress.lock().unwrap().clone() }
    }

    async fn get(&self, one: &One, device: &str, voice: &str) -> Result<PathBuf, String> {
        let folder = self.dir.join(one.id);
        let _one_at_a_time = one.getting.lock().await;
        let missing: Vec<_> = files(one.id, device, voice).into_iter().filter(|(name, _)| !folder.join(name).is_file()).collect();
        if missing.is_empty() {
            return Ok(folder);
        }
        let size = missing.iter().map(|(_, p)| p.size).sum();
        let cancel = Arc::new(AtomicBool::new(false));
        let name = if one.id == "piper" { format!("Piper, voice {voice}") } else { one.helper.title().to_string() };
        let kind = if matches!(one.id, "parakeet" | "whisper") { "hearing" } else { "voice" };
        let get = one.helper.history().begin(What { name, key: format!("speech/{}", one.id), kind, from: &missing[0].1.url, folder: Some(&folder), size, cancel: Some(cancel.clone()) });
        let result = self.fetch(one, &folder, &missing, size, &cancel, &get).await;
        get.end(&result);
        result.map(|_| folder)
    }

    /// The files of this voice are here.
    pub fn has(&self, engine: &str, voice: &str) -> bool {
        files(engine, &self.runs_on(engine), voice).iter().all(|(name, _)| self.dir.join(engine).join(name).is_file())
    }

    /// Downloads a voice without speaking.
    pub async fn fetch_voice(&self, engine: &str, voice: &str) -> Result<(), String> {
        let one = self.one(engine);
        let done = self.get(one, &self.runs_on(engine), voice).await.map(drop);
        *one.progress.lock().unwrap() = Progress::default();
        done
    }

    async fn fetch(&self, one: &One, folder: &Path, missing: &[(String, Package)], size: u64, cancel: &AtomicBool, get: &Get) -> Result<(), String> {
        let mut before = 0;
        for (name, package) in missing {
            let part = folder.join(format!("{name}.part"));
            std::fs::create_dir_all(part.parent().unwrap_or(folder)).map_err(|e| e.to_string())?;
            let seen = |got: u64| {
                *one.progress.lock().unwrap() = Progress { note: "Downloading the model".into(), done: before + got, size };
                get.seen(before + got);
            };
            engine::download(&self.client, package, &part, cancel, seen).await?;
            std::fs::rename(&part, folder.join(name)).map_err(|e| e.to_string())?;
            before += package.size;
        }
        Ok(())
    }

    async fn ask(&self, engine: &str, voice: &str, what: Value) -> Result<Value, UpstreamError> {
        let (one, device) = (self.one(engine), self.runs_on(engine));
        let done = async {
            let args = self.starts(one, &device, voice).await?;
            one.helper.ask(&args.iter().map(String::as_str).collect::<Vec<_>>(), &what).await
        };
        let done = done.await;
        *one.progress.lock().unwrap() = Progress::default();
        done.map_err(failed)
    }

    /// Its files are there, and this starts it.
    async fn starts(&self, one: &One, device: &str, voice: &str) -> Result<Vec<String>, String> {
        let folder = self.get(one, device, voice).await?;
        let script = self.dir.join(format!("{}-{device}.py", one.id));
        let text = format!("{}{SCRIPT}", header(one.id, device));
        if std::fs::read_to_string(&script).ok().as_ref() != Some(&text) {
            std::fs::write(&script, text).map_err(|e| e.to_string())?;
        }
        *one.progress.lock().unwrap() = Progress { note: "Starting. The first time what it runs on is downloaded too".into(), ..Default::default() };
        let path = |p: &Path| p.to_string_lossy().into_owned();
        Ok(vec!["run".into(), "--script".into(), path(&script), one.id.into(), device.into(), path(&folder)])
    }

    /// Downloads what is missing and tries it.
    pub async fn check(&self, engine: &str) -> Result<(), UpstreamError> {
        match engine {
            "parakeet" | "whisper" => self.ask(engine, "", json!({"check": true})).await.map(drop),
            _ => self.speech(engine, "Hello!", "", Some("en"), None, "mp3").await?.all().await.map(drop).map_err(failed),
        }
    }

    /// "bg", or "" to find it out from the recording. Whisper understands better when it knows.
    pub fn set_language(&self, language: &str) -> Result<(), String> {
        if language.len() > 8 || !language.chars().all(|c| c.is_ascii_lowercase()) {
            return Err("This is not the code of a language".into());
        }
        self.store.update(|config| {
            config.hearing_language = language.into();
            Ok(())
        })
    }

    /// Runs it on something else from now on, if it can; else it stays as it was.
    pub async fn run_on(&self, engine: &str, device: &str) -> Result<(), String> {
        if !ENGINES.contains(&engine) || !devices(true).iter().any(|d| d.id == device) {
            return Err("It cannot run on this".into());
        }
        let set = |device: &str| {
            self.store.update(|config| {
                config.runs_on.insert(engine.into(), device.into());
                Ok(())
            })
        };
        let before = self.runs_on(engine);
        set(device)?;
        self.one(engine).helper.stop().await;
        if let Err(problem) = self.check(engine).await {
            set(&before)?;
            self.one(engine).helper.stop().await;
            return Err(problem.message);
        }
        Ok(())
    }

    pub async fn speech(&self, engine: &str, text: &str, voice: &str, language: Option<&str>, speed: Option<f64>, format: &str) -> Result<Sound, UpstreamError> {
        if format == "aac" {
            return Err(UpstreamError::new(400, "These voices come as mp3, wav, opus, flac or pcm.", "invalid_format", "invalid_request_error"));
        }
        let voice = match voice {
            "" if engine == "kokoro" => "af_heart",
            "" if engine == "supertonic" => "F1",
            "" => PIPER_FIRST,
            named => named,
        };
        if !voices(engine).iter().any(|v| v["id"] == voice) {
            return Err(wrong(format!("There is no voice \"{voice}\" here. GET /v1/audio/voices lists them.")));
        }
        let speed = speed.unwrap_or(1.0).clamp(0.5, 2.0);
        // The voices of the others know their one language.
        let language = language.map(crate::language::short).filter(|l| SUPERTONIC_LANGUAGES.split(' ').any(|known| known == l)).unwrap_or_default();
        let (one, device) = (self.one(engine), self.runs_on(engine));
        let begun = async {
            let args = self.starts(one, &device, voice).await?;
            Sound::begin(one.helper.parts(args, json!({"text": text, "voice": voice, "speed": speed, "format": format, "language": language}))).await
        };
        let begun = begun.await;
        *one.progress.lock().unwrap() = Progress::default();
        begun.map_err(failed)
    }

    /// `language`: what the program says; else what is set here.
    pub async fn hear(&self, engine: &str, recording: &[u8], language: Option<&str>) -> Result<String, UpstreamError> {
        let set = self.store.config();
        let language = language.unwrap_or(&set.hearing_language);
        let answer = self.ask(engine, "", json!({"recording": base64::engine::general_purpose::STANDARD.encode(recording), "language": language})).await?;
        Ok(answer["text"].as_str().unwrap_or_default().to_string())
    }

    pub fn rest_when_idle(&self, minutes: u64) {
        self.engines.iter().for_each(|e| e.helper.rest_when_idle(minutes));
    }

    /// The engines that are in memory, with where they run ("cpu", "cuda", …) and their processes.
    pub fn up(&self) -> Vec<(&'static str, &'static str, String, Vec<u32>)> {
        self.engines.iter().filter(|e| e.helper.is_up()).map(|e| (e.id, e.helper.title(), self.runs_on(e.id), e.helper.pids())).collect()
    }

    /// After what it is saying now.
    pub async fn unload(&self, engine: &str) {
        if let Some(one) = self.engines.iter().find(|e| e.id == engine) {
            one.helper.stop().await;
        }
    }

    pub fn end(&self) {
        self.engines.iter().for_each(|e| e.helper.end());
    }
}

/// What is chosen for each engine, as the setup keeps it.
pub type RunsOn = BTreeMap<String, String>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_file_is_one_exact_file() {
        for (engine, device, voice, count) in [("kokoro", "cpu", "", 2), ("piper", "cpu", "bg_BG-dimitar-medium", 2), ("piper", "cpu", "no", 0), ("supertonic", "cpu", "", 16), ("parakeet", "cpu", "", 5), ("parakeet", "gpu", "", 5), ("whisper", "cpu", "", 5), ("whisper", "cuda", "", 5)] {
            let files = files(engine, device, voice);
            assert_eq!(files.len(), count, "{engine}");
            assert!(files.iter().all(|(_, p)| p.url.starts_with("https://") && p.size > 0 && p.sha256.len() == 64));
        }
        assert!(piper_voices().len() > 150 && piper_voices().iter().all(|v| v.sha256.len() == 64 && !v.id.contains(['/', '\\', '.'])));
        assert_eq!(piper_voices().iter().find(|v| v.id == PIPER_FIRST).unwrap().note, "");
    }

    #[test]
    fn only_one_runtime_is_installed() {
        assert!(!header("kokoro", "cpu").contains("override"));
        for device in ["cuda", "gpu"] {
            let text = header("piper", device);
            assert!(text.contains("override-dependencies") && text.lines().all(|l| l.starts_with('#')));
        }
        assert_eq!(devices(false).iter().filter(|d| d.id == "cuda").count(), 0);
        assert_eq!(devices(true)[0].id, "cpu");
    }

    #[test]
    fn voices_say_their_language() {
        assert_eq!(kokoro_voice("bm_george"), json!({"id": "bm_george", "name": "George", "language": "en-GB", "gender": "male"}));
        assert_eq!(voices("piper").iter().find(|v| v["id"] == "bg_BG-dimitar-medium").unwrap(), &json!({"id": "bg_BG-dimitar-medium", "name": "dimitar (medium)", "language": "bg-BG"}));
        assert_eq!(voices("kokoro").len(), 41);
    }

    /// By hand: SPEECH_ON=cpu cargo test real_supertonic -- --ignored --nocapture
    #[tokio::test]
    #[ignore = "downloads Python, the libraries and the models, about 1 GB"]
    async fn real_supertonic_speaks_many_languages() {
        let home = Path::new(env!("CARGO_MANIFEST_DIR")).join("../.local/speech/home");
        let store = Arc::new(Store::new(Arc::new(crate::vault::MemoryVault::default()), home.join("config.json"), vec![]));
        let speech = Speech::new(Arc::new(Tools::new(home.join("tools"), store.clone(), Default::default())), store, home.join("speech"));
        let device = std::env::var("SPEECH_ON").unwrap_or_else(|_| "cpu".into());
        let began = std::time::Instant::now();
        speech.run_on("supertonic", &device).await.unwrap();
        println!("ready after {:.1?}", began.elapsed());
        for (voice, language, format, text) in [
            ("F1", "bg", "mp3", "Днес времето е хубаво, затова отиваме на разходка в парка. Кучето идва с нас. После ще пием кафе край реката и ще четем книга. 😀𝕏"),
            ("F1", "bg", "wav", "Срещата е на 30.12.2026 г. в 14:35 часа, в зала 7, и билетът струва 25,50 лева."),
            ("F1", "bg", "mp3", "Отвори Google Chrome, после натисни Settings и избери Dark mode, за да не ти светят очите."),
            ("F1", "bg", "mp3", "Добре. That sounds great! Хайде тогава, let's go."),
            ("M2", "en", "wav", "The weather is nice today, so we go for a walk."),
            ("F3", "de", "opus", "Das Wetter ist heute schön."),
            ("F1", "zz", "pcm", "Днес времето е хубаво."),
        ] {
            let began = std::time::Instant::now();
            let sound = speech.speech("supertonic", text, voice, Some(language), None, format).await.unwrap_or_else(|e| panic!("{}", e.message));
            let first = began.elapsed();
            let audio = sound.all().await.unwrap();
            println!("{voice} {language} {format}: the first after {first:.2?}, all {} bytes after {:.2?}", audio.len(), began.elapsed());
            if format != "pcm" {
                println!("  {}", speech.hear("parakeet", &audio, None).await.unwrap_or_else(|e| panic!("{}", e.message)));
            }
        }
    }

    /// By hand: SPEECH_ON=cpu cargo test real_speech -- --ignored --nocapture
    #[tokio::test]
    #[ignore = "downloads Python, the libraries and the models, up to 3 GB"]
    async fn real_speech_is_made_and_understood() {
        let home = Path::new(env!("CARGO_MANIFEST_DIR")).join("../.local/speech/home");
        let store = Arc::new(Store::new(Arc::new(crate::vault::MemoryVault::default()), home.join("config.json"), vec![]));
        let speech = Speech::new(Arc::new(Tools::new(home.join("tools"), store.clone(), Default::default())), store, home.join("speech"));
        let device = std::env::var("SPEECH_ON").unwrap_or_else(|_| "cpu".into());
        let mut failures = 0;
        for engine in ENGINES {
            let began = std::time::Instant::now();
            let tried = speech.run_on(engine, &device).await;
            println!("{engine} on {device}: {tried:?} after {:.1?}", began.elapsed());
            failures += tried.is_err() as u32;
        }
        for (engine, voice, text) in [("kokoro", "", "The weather is nice today."), ("piper", "bg_BG-dimitar-medium", "Днес времето е хубаво.")] {
            for format in ["mp3", "wav", "opus", "flac", "pcm"] {
                let began = std::time::Instant::now();
                let audio = speech.speech(engine, text, voice, Some("bg"), Some(1.1), format).await.unwrap_or_else(|e| panic!("{}", e.message));
                let first = began.elapsed();
                let audio = audio.all().await.unwrap();
                println!("{engine} {format}: {} bytes, the first after {first:.2?}, all after {:.2?}", audio.len(), began.elapsed());
                assert!(audio.len() > 1000);
                // Raw sound does not say what it is.
                for ears in ["parakeet", "whisper"].iter().filter(|_| format != "pcm") {
                    let began = std::time::Instant::now();
                    let heard = speech.hear(ears, &audio, Some(if engine == "piper" { "bg" } else { "en" })).await.unwrap_or_else(|e| panic!("{}", e.message));
                    println!("  {ears} in {:.2?}: {heard}", began.elapsed());
                    // One short Bulgarian sentence of this voice is misheard now and then: read it.
                    failures += (engine == "kokoro" && heard.to_lowercase().trim_end_matches('.') != text.to_lowercase().trim_end_matches('.')) as u32;
                }
            }
        }
        let long = "The weather is nice today, so we go for a walk. The dog comes with us. Later we drink coffee by the river. In the evening we read a good book.";
        for engine in ["kokoro", "piper"] {
            for format in ["mp3", "pcm"] {
                let began = std::time::Instant::now();
                let sound = speech.speech(engine, long, "", None, None, format).await.unwrap_or_else(|e| panic!("{}", e.message));
                let first = began.elapsed();
                let audio = sound.all().await.unwrap();
                println!("{engine} long {format}: the first after {first:.2?}, all {} bytes after {:.2?}", audio.len(), began.elapsed());
                assert!(first < began.elapsed() / 2, "it begins long before the end");
                if format == "mp3" {
                    let heard = speech.hear("parakeet", &audio, None).await.unwrap_or_else(|e| panic!("{}", e.message));
                    println!("  {heard}");
                    failures += (!heard.contains("walk") || !heard.contains("river") || !heard.contains("book")) as u32;
                }
            }
            // Interrupted: the voice stops soon and stays in memory.
            drop(speech.speech(engine, &long.repeat(20), "", None, None, "mp3").await.unwrap_or_else(|e| panic!("{}", e.message)));
            let began = std::time::Instant::now();
            speech.speech(engine, "Yes?", "", None, None, "mp3").await.unwrap_or_else(|e| panic!("{}", e.message)).all().await.unwrap();
            println!("{engine} speaks again {:.2?} after it was interrupted", began.elapsed());
            assert!(speech.one(engine).helper.is_up() && began.elapsed().as_secs() < 8);
        }
        println!("{}", speech.speech("kokoro", "x", "alloy", None, None, "mp3").await.err().unwrap().message);
        println!("{}", speech.hear("parakeet", b"not a recording", None).await.unwrap_err().message);
        assert_eq!(failures, 0);
    }
}
