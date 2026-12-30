//! The voices of "Read aloud" in Microsoft Edge, spoken by edge-tts (LGPL-3.0). It is not a part of
//! the Hub: our `uv` downloads it when the user adds these voices, and it runs as a program of its own.

use std::sync::Arc;
use std::time::Duration;

use base64::Engine;
use bytes::Bytes;
use serde_json::{json, Value};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, Lines};
use tokio::process::{ChildStdin, ChildStdout};

use crate::tools::{Process, Tools};
use crate::upstream::{Failover, OfferedModel, UpstreamError};

pub const PRESET: &str = "edge";
const LIBRARY: &str = "edge-tts==7.4.3";
/// What it needs is taken as it was on this day.
const AS_OF: &str = "2026-12-28T00:00:00Z";
const SCRIPT: &str = include_str!("edge_voices.py");
const DEFAULT_VOICE: &str = "en-US-AvaMultilingualNeural";
/// The first time Python and the library are downloaded.
const FIRST: Duration = Duration::from_secs(300);
const LATER: Duration = Duration::from_secs(120);

struct Speaker {
    input: ChildStdin,
    output: Lines<BufReader<ChildStdout>>,
    _process: Process,
}

pub struct Edge {
    tools: Arc<Tools>,
    speaker: tokio::sync::Mutex<Option<Speaker>>,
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
        Edge { tools, speaker: Default::default(), voices: Default::default() }
    }

    async fn start(&self) -> Result<Speaker, String> {
        let args = ["run", "--no-project", "--python", "3.12", "--exclude-newer", AS_OF, "--with", LIBRARY, "python", "-c", SCRIPT];
        let mut process = self.tools.with_uv(&args, "edge").await?;
        let (Some(input), Some(output)) = (process.child.stdin.take(), process.child.stdout.take()) else { return Err("It cannot be spoken to".into()) };
        Ok(Speaker { input, output: BufReader::new(output).lines(), _process: process })
    }

    /// One at a time. While it answers it is out of its place: a request that is given up ends it,
    /// so that nobody hears the answer to another one.
    async fn ask(&self, what: Value) -> Result<Value, UpstreamError> {
        let mut place = self.speaker.lock().await;
        let (mut speaker, wait) = match place.take() {
            Some(speaker) => (speaker, LATER),
            None => (self.start().await.map_err(|e| failed(format!("The Edge voices did not start: {e}")))?, FIRST),
        };
        let line = format!("{what}\n");
        let said = tokio::time::timeout(wait, async {
            speaker.input.write_all(line.as_bytes()).await.ok()?;
            speaker.input.flush().await.ok()?;
            speaker.output.next_line().await.ok()?
        });
        let said = said.await.map_err(|_| failed("The Edge voices did not answer in time."))?;
        let said = said.ok_or_else(|| failed(format!("The Edge voices ended.\n{}", self.tools.log_end("edge"))))?;
        *place = Some(speaker);
        let answer: Value = serde_json::from_str(&said).map_err(|_| failed("The Edge voices said something else."))?;
        match answer["error"].as_str() {
            Some(why) => Err(failed(format!("Microsoft's service did not speak: {}", why.chars().take(300).collect::<String>()))),
            None => Ok(answer),
        }
    }

    /// mp3 of the whole text; the library cuts a long one itself.
    pub async fn speech(&self, text: &str, voice: &str, speed: Option<f64>) -> Result<Bytes, UpstreamError> {
        let voice = if voice.is_empty() { DEFAULT_VOICE } else { voice };
        let answer = self.ask(json!({"text": text, "voice": voice, "rate": rate(speed)})).await?;
        let audio = answer["audio"].as_str().and_then(|a| base64::engine::general_purpose::STANDARD.decode(a).ok()).unwrap_or_default();
        if audio.is_empty() { Err(failed("Microsoft's service sent no sound.")) } else { Ok(audio.into()) }
    }

    pub async fn voices(&self) -> Result<Vec<Value>, UpstreamError> {
        let list = self.voices.get_or_try_init(|| async {
            let answer = self.ask(json!({"voices": true})).await?;
            Ok::<_, UpstreamError>(answer["voices"].as_array().into_iter().flatten().filter_map(voice).collect())
        });
        list.await.cloned()
    }

    pub fn end(&self) {
        if let Ok(mut speaker) = self.speaker.try_lock() {
            speaker.take();
        }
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
        let edge = Edge::new(Arc::new(Tools::new(home.join("tools"), store)));
        for n in 0..3 {
            let began = std::time::Instant::now();
            let audio = edge.speech("Здравей! Аз съм гласът на Хъба.", "bg-BG-KalinaNeural", None).await.unwrap_or_else(|e| panic!("{}", e.message));
            println!("{n}: {} bytes after {:?}", audio.len(), began.elapsed());
            std::fs::write(home.join("hello.mp3"), &audio).unwrap();
        }
        let voices = edge.voices().await.unwrap_or_else(|e| panic!("{}", e.message));
        println!("{} voices, Bulgarian: {:?}", voices.len(), voices.iter().filter(|v| v["language"] == "bg-BG").collect::<Vec<_>>());
        println!("a wrong voice: {}", edge.speech("x", "alloy", None).await.unwrap_err().message);
        assert!(edge.speech("again", "", Some(1.5)).await.is_ok(), "it goes on after a mistake");
    }
}
