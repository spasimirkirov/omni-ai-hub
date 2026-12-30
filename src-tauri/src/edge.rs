//! The voices of "Read aloud" in Microsoft Edge, spoken by edge-tts (LGPL-3.0). It is not a part of
//! the Hub: our `uv` downloads it when the user adds these voices, and it runs as a program of its own.

use std::sync::Arc;

use serde_json::{json, Value};

use crate::helper::Helper;
use crate::sound::Sound;
use crate::tools::Tools;
use crate::upstream::{Failover, OfferedModel, UpstreamError};

pub const PRESET: &str = "edge";
const LIBRARY: &str = "edge-tts==7.4.3";
/// What it needs is taken as it was on this day.
const AS_OF: &str = "2026-12-28T00:00:00Z";
const SCRIPT: &str = include_str!("edge_voices.py");
const DEFAULT_VOICE: &str = "en-US-AvaMultilingualNeural";

const RUN: [&str; 10] = ["run", "--no-project", "--python", "3.12", "--exclude-newer", AS_OF, "--with", LIBRARY, "python", "-c"];

fn args() -> Vec<String> {
    RUN.iter().chain([&SCRIPT]).map(|a| a.to_string()).collect()
}

pub struct Edge {
    helper: Arc<Helper>,
    voices: tokio::sync::OnceCell<Vec<Value>>,
}

fn failed(message: impl Into<String>) -> UpstreamError {
    UpstreamError::new(502, message, "edge_voices_failed", "api_error").failover(Failover::Safe)
}

/// The service has no list of models: its voices are one.
pub fn models() -> Vec<OfferedModel> {
    vec![OfferedModel { id: "edge".into(), services: vec!["tts".into()], recommended: true, ..Default::default() }]
}

/// 1.25 is "+25%".
fn rate(speed: Option<f64>) -> String {
    format!("{:+.0}%", (speed.unwrap_or(1.0).clamp(0.5, 2.0) - 1.0) * 100.0)
}

/// Theirs: {"ShortName": "bg-BG-KalinaNeural", "Gender": "Female", "Locale": "bg-BG", …}
fn voice(theirs: &Value) -> Option<Value> {
    let (id, locale) = (theirs["ShortName"].as_str()?, theirs["Locale"].as_str().unwrap_or_default());
    let name = id.strip_prefix(locale).unwrap_or(id).trim_start_matches('-');
    let name = name.strip_suffix("Neural").unwrap_or(name).replace("Multilingual", " (many languages)");
    Some(json!({"id": id, "name": name, "language": locale, "gender": theirs["Gender"].as_str().unwrap_or_default().to_lowercase()}))
}

impl Edge {
    pub fn new(tools: Arc<Tools>) -> Edge {
        Edge { helper: Arc::new(Helper::new(tools, "edge", "The Edge voices")), voices: Default::default() }
    }

    /// mp3 of the whole text; the library cuts a long one itself.
    pub async fn speech(&self, text: &str, voice: &str, speed: Option<f64>) -> Result<Sound, UpstreamError> {
        let voice = if voice.is_empty() { DEFAULT_VOICE } else { voice };
        Sound::begin(self.helper.parts(args(), json!({"text": text, "voice": voice, "rate": rate(speed)}))).await.map_err(failed)
    }

    pub async fn voices(&self) -> Result<Vec<Value>, UpstreamError> {
        let list = self.voices.get_or_try_init(|| async {
            let args = args();
            let args: Vec<&str> = args.iter().map(String::as_str).collect();
            let answer = self.helper.ask(&args, &json!({"voices": true})).await.map_err(failed)?;
            Ok::<_, UpstreamError>(answer["voices"].as_array().into_iter().flatten().filter_map(voice).collect())
        });
        list.await.cloned()
    }

    pub fn end(&self) {
        self.helper.end();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn speeds_and_voices_are_said_their_way() {
        assert_eq!([None, Some(1.25), Some(0.8), Some(9.0)].map(rate), ["+0%", "+25%", "-20%", "+100%"]);
        let theirs = json!({"ShortName": "bg-BG-KalinaNeural", "Gender": "Female", "Locale": "bg-BG"});
        assert_eq!(voice(&theirs).unwrap(), json!({"id": "bg-BG-KalinaNeural", "name": "Kalina", "language": "bg-BG", "gender": "female"}));
        assert_eq!(voice(&json!({"ShortName": "en-US-AvaMultilingualNeural", "Locale": "en-US"})).unwrap()["name"], "Ava (many languages)");
        assert_eq!(voice(&json!({})), None);
    }

    /// The real service, by hand: cargo test edge -- --ignored --nocapture
    #[tokio::test]
    #[ignore = "downloads Python and edge-tts, and asks Microsoft"]
    async fn the_real_voices_speak_bulgarian() {
        let home = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../.local/edge");
        let store = Arc::new(crate::store::Store::new(Arc::new(crate::vault::MemoryVault::default()), home.join("config.json"), vec![]));
        let edge = Edge::new(Arc::new(Tools::new(home.join("tools"), store, Default::default())));
        for n in 0..3 {
            let began = std::time::Instant::now();
            let audio = edge.speech("Здравей! Аз съм гласът на Хъба.", "bg-BG-KalinaNeural", None).await.unwrap_or_else(|e| panic!("{}", e.message));
            let first = began.elapsed();
            let audio = audio.all().await.unwrap();
            println!("{n}: {} bytes, the first after {first:?}, all after {:?}", audio.len(), began.elapsed());
            std::fs::write(home.join("hello.mp3"), &audio).unwrap();
        }
        let voices = edge.voices().await.unwrap_or_else(|e| panic!("{}", e.message));
        println!("{} voices, Bulgarian: {:?}", voices.len(), voices.iter().filter(|v| v["language"] == "bg-BG").collect::<Vec<_>>());
        println!("a wrong voice: {}", edge.speech("x", "alloy", None).await.err().unwrap().message);
        assert!(edge.speech("again", "", Some(1.5)).await.is_ok(), "it goes on after a mistake");
    }
}
