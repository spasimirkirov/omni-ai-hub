//! A small Python program beside the Hub, run by our `uv` and spoken to in lines of JSON. It starts
//! at the first question and stays; its libraries are downloaded then and are no part of the Hub.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use base64::Engine;
use bytes::Bytes;
use serde_json::Value;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, Lines};
use tokio::process::{ChildStdin, ChildStdout};
use tokio::sync::mpsc::unbounded_channel;

use crate::sound::Parts;
use crate::tools::{First, Process, Tools, Watch};

/// The first time Python and the libraries are downloaded.
const FIRST: Duration = Duration::from_secs(20 * 60);
const LATER: Duration = Duration::from_secs(120);

struct Talk {
    input: ChildStdin,
    output: Lines<BufReader<ChildStdout>>,
    _process: Process,
}

impl Talk {
    async fn say(&mut self, line: &str) -> Option<()> {
        self.input.write_all(format!("{line}\n").as_bytes()).await.ok()?;
        self.input.flush().await.ok()
    }

    async fn hear(&mut self) -> Option<String> {
        self.output.next_line().await.ok()?
    }
}

pub struct Helper {
    tools: Arc<Tools>,
    /// For the log file and for what the user reads.
    name: &'static str,
    title: &'static str,
    talk: tokio::sync::Mutex<Option<Talk>>,
    asked: Mutex<Instant>,
    watch: Mutex<Watch>,
}

impl Helper {
    pub fn new(tools: Arc<Tools>, name: &'static str, title: &'static str) -> Helper {
        Helper { tools, name, title, talk: Default::default(), asked: Mutex::new(Instant::now()), watch: Default::default() }
    }

    async fn start(&self, args: &[&str]) -> Result<Talk, String> {
        let mut process = self.tools.with_uv(args, self.name).await?;
        *self.watch.lock().unwrap() = process.watch();
        let (Some(input), Some(output)) = (process.child.stdin.take(), process.child.stdout.take()) else { return Err("it cannot be spoken to".into()) };
        Ok(Talk { input, output: BufReader::new(output).lines(), _process: process })
    }

    fn first(&self, args: &[&str]) -> Option<First> {
        let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
        let kind = if matches!(self.name, "parakeet" | "whisper" | "cohere-nano") { "hearing" } else { "voice" };
        self.tools.first(self.name, self.title, kind, &args)
    }

    /// One at a time; `args` start it when it does not run. While it answers it is out of its place:
    /// a request that is given up ends it, so that nobody hears the answer to another one.
    pub async fn ask(&self, args: &[&str], what: &Value) -> Result<Value, String> {
        let title = self.title;
        let mut place = self.talk.lock().await;
        let mut first = None;
        let (mut talk, wait) = match place.take() {
            Some(talk) => (talk, LATER),
            None => {
                first = self.first(args);
                (self.start(args).await.map_err(|e| format!("{title} did not start: {e}"))?, FIRST)
            }
        };
        let said = tokio::time::timeout(wait, async {
            talk.say(&what.to_string()).await?;
            talk.hear().await
        });
        let said = said.await.map_err(|_| format!("{title} did not answer in time."))?;
        let said = said.ok_or_else(|| format!("{title} ended.\n{}", self.tools.log_end(self.name)))?;
        if let Some(first) = first.take() {
            self.tools.ran(first, &Ok(()));
        }
        *place = Some(talk);
        *self.asked.lock().unwrap() = Instant::now();
        let answer: Value = serde_json::from_str(&said).map_err(|_| format!("{title} said something else."))?;
        match answer["error"].as_str() {
            Some(why) => Err(format!("{title}: {}", why.chars().take(400).collect::<String>())),
            None => Ok(answer),
        }
    }

    /// Sound as it is made: {"part": base64} after {"part": …}, then {"done": true} or {"error": …}. After
    /// each part it hears whether to go on. Who stops listening stops the voice, and it stays in memory.
    pub fn parts(self: &Arc<Self>, args: Vec<String>, what: Value) -> Parts {
        let (to, parts) = unbounded_channel();
        let helper = self.clone();
        tokio::spawn(async move {
            if let Err(why) = helper.tell(&args, &what, |part| to.send(Ok(part)).is_ok()).await {
                let _ = to.send(Err(why));
            }
        });
        parts
    }

    async fn tell(&self, args: &[String], what: &Value, go_on: impl Fn(Bytes) -> bool) -> Result<(), String> {
        let title = self.title;
        let mut place = self.talk.lock().await;
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let mut first = None;
        let (mut talk, mut wait) = match place.take() {
            Some(talk) => (talk, LATER),
            None => {
                first = self.first(&args);
                (self.start(&args).await.map_err(|e| format!("{title} did not start: {e}"))?, FIRST)
            }
        };
        let mut next = what.to_string();
        loop {
            let said = tokio::time::timeout(wait, async {
                talk.say(&next).await?;
                talk.hear().await
            });
            let said = said.await.map_err(|_| format!("{title} did not answer in time."))?;
            let said = said.ok_or_else(|| format!("{title} ended.\n{}", self.tools.log_end(self.name)))?;
            if let Some(first) = first.take() {
                self.tools.ran(first, &Ok(()));
            }
            let said: Value = serde_json::from_str(&said).map_err(|_| format!("{title} said something else."))?;
            if let Some(part) = said["part"].as_str() {
                let part = base64::engine::general_purpose::STANDARD.decode(part).map_err(|_| format!("{title} said something else."))?;
                next = serde_json::json!({"go": go_on(part.into())}).to_string();
                wait = LATER;
                continue;
            }
            *place = Some(talk);
            *self.asked.lock().unwrap() = Instant::now();
            return match said["error"].as_str() {
                Some(why) => Err(format!("{title}: {}", why.chars().take(400).collect::<String>())),
                None => Ok(()),
            };
        }
    }

    /// Gives its memory back when nobody has asked for so long and it answers nobody now. True: it has left.
    pub fn rest_after(&self, idle: Duration) -> bool {
        if self.asked.lock().unwrap().elapsed() < idle {
            return false;
        }
        self.talk.try_lock().is_ok_and(|mut talk| talk.take().is_some())
    }

    pub fn history(&self) -> &crate::downloads::History {
        &self.tools.history
    }

    pub fn title(&self) -> &'static str {
        self.title
    }

    pub fn pids(&self) -> Vec<u32> {
        self.watch.lock().unwrap().pids()
    }

    /// It is in memory; also while it answers.
    pub fn is_up(&self) -> bool {
        self.talk.try_lock().map_or(true, |talk| talk.is_some())
    }

    /// At once, unless it is answering.
    pub fn end(&self) {
        if let Ok(mut talk) = self.talk.try_lock() {
            talk.take();
        }
    }

    /// After what it is saying now.
    pub async fn stop(&self) {
        self.talk.lock().await.take();
    }
}
