//! How far ComfyUI is with a job: it says so over its own WebSocket, to the one who sent the job
//! (`progress` = step x of y of the node that works, `executing` = which node works now).
//! Without it everything is still made, only nobody knows how far it is.

use std::time::{Duration, Instant};

use futures_util::StreamExt;
use serde_json::Value;
use tokio::net::TcpStream;
use tokio_tungstenite::{connect_async, tungstenite::Message, MaybeTlsStream, WebSocketStream};

use crate::doings::Progress;

pub struct Listener {
    socket: WebSocketStream<MaybeTlsStream<TcpStream>>,
    /// Goes with the job, so that ComfyUI knows whom to tell.
    pub client: String,
}

/// None when it cannot be reached this way, for example behind https.
pub async fn listen(base: &str) -> Option<Listener> {
    let client = format!("omni-ai-hub-{:032x}", rand::random::<u128>());
    let url = format!("{}/ws?clientId={client}", base.replacen("http://", "ws://", 1));
    if !url.starts_with("ws://") {
        return None;
    }
    let (socket, _) = tokio::time::timeout(Duration::from_secs(2), connect_async(url)).await.ok()?.ok()?;
    Some(Listener { socket, client })
}

impl Listener {
    /// Never ready: it goes on beside the waiting for the job.
    pub async fn tell(mut self, id: &str, graph: &Value) {
        let mut so_far = SoFar::new(graph);
        while let Some(Ok(message)) = self.socket.next().await {
            // The small pictures come as bytes: not needed.
            let Message::Text(text) = message else { continue };
            let Ok(said) = serde_json::from_str::<Value>(text.as_str()) else { continue };
            if said["data"]["prompt_id"] == id {
                if let Some(now) = so_far.hear(&said, Instant::now()) {
                    crate::doings::progress(now);
                }
            }
        }
        std::future::pending::<()>().await;
    }
}

struct SoFar {
    /// The nodes that do the long work, one part each.
    makers: Vec<String>,
    begun: Vec<String>,
    /// When the part that goes on now said its first step, and which one it was.
    first: Option<(Instant, u32)>,
    step: u32,
    steps: u32,
}

impl SoFar {
    fn new(graph: &Value) -> SoFar {
        let works = |class: &str| class.contains("KSampler") && !class.contains("Select") || class.contains("SamplerCustom") || class.contains("UltimateSDUpscale");
        let makers = graph.as_object().into_iter().flatten().filter(|(_, n)| n["class_type"].as_str().is_some_and(works)).map(|(id, _)| id.clone()).collect();
        SoFar { makers, begun: vec![], first: None, step: 0, steps: 0 }
    }

    fn hear(&mut self, said: &Value, at: Instant) -> Option<Progress> {
        let node = said["data"]["node"].as_str()?;
        let maker = self.makers.iter().any(|m| m == node);
        match said["type"].as_str()? {
            "executing" if maker => self.begin(node),
            "executing" => self.first = None,
            "progress" if maker => {
                self.begin(node);
                (self.step, self.steps) = (said["data"]["value"].as_f64()? as u32, said["data"]["max"].as_f64()? as u32);
                if self.first.is_none() {
                    self.first = Some((at, self.step));
                }
            }
            _ => return None,
        }
        Some(self.now(maker, at))
    }

    fn begin(&mut self, node: &str) {
        if self.begun.last().is_none_or(|n| n != node) {
            self.begun.push(node.into());
            (self.first, self.step, self.steps) = (None, 0, 0);
        }
    }

    fn now(&self, making: bool, at: Instant) -> Progress {
        let parts = self.makers.len().max(self.begun.len()).max(1) as u32;
        let part = self.begun.len() as u32;
        let steps = self.steps.max(1);
        // Between two parts the one before is over.
        let done = if making { f64::from(part.max(1) - 1) + f64::from(self.step) / f64::from(steps) } else { f64::from(part) };
        // The first step also loads things, so it is measured from the end of it.
        let left_ms = self.first.filter(|(_, first)| making && self.step > *first).map(|(began, first)| {
            let one = at.duration_since(began).as_millis() as u64 / u64::from(self.step - first);
            one * u64::from(self.steps.saturating_sub(self.step) + (parts - part) * self.steps)
        });
        let stage = if part == 0 || making && self.steps == 0 { "loading" } else if !making && part >= parts { "finishing" } else if making { "making" } else { "loading" };
        // The last bit is for putting it together.
        Progress { stage, percent: ((done / f64::from(parts)) * 97.0).round().min(97.0) as u32, step: self.step, steps: self.steps, part: part.max(1), parts, left_ms, said: at }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn both_models_of_a_video_count_as_one_work() {
        let graph = json!({"1": {"class_type": "UNETLoader"}, "2": {"class_type": "KSamplerAdvanced"}, "3": {"class_type": "KSamplerAdvanced"}, "4": {"class_type": "KSamplerSelect"}, "5": {"class_type": "VAEDecode"}});
        let mut so_far = SoFar::new(&graph);
        let start = Instant::now();
        let mut hear = |kind: &str, node: &str, value: u32, after: u64| {
            so_far.hear(&json!({"type": kind, "data": {"node": node, "value": value, "max": 10, "prompt_id": "x"}}), start + Duration::from_secs(after)).map(|p| (p.stage, p.percent, p.step, p.part, p.parts, p.left_ms))
        };
        assert_eq!(hear("executing", "1", 0, 0), Some(("loading", 0, 0, 1, 2, None)));
        assert_eq!(hear("executing", "2", 0, 5), Some(("loading", 0, 0, 1, 2, None)));
        assert_eq!(hear("progress", "2", 1, 30), Some(("making", 5, 1, 1, 2, None)));
        // Two seconds a step: eight more here and ten in the next part.
        assert_eq!(hear("progress", "2", 2, 32), Some(("making", 10, 2, 1, 2, Some(36_000))));
        assert_eq!(hear("progress", "2", 10, 48).unwrap().5, Some(20_000));
        assert_eq!(hear("executing", "1", 0, 49), Some(("loading", 49, 10, 1, 2, None)));
        assert_eq!(hear("progress", "3", 5, 60), Some(("making", 73, 5, 2, 2, None)));
        assert_eq!(hear("progress", "5", 1, 70), None);
        assert_eq!(hear("executing", "5", 0, 70), Some(("finishing", 97, 5, 2, 2, None)));
    }
}
