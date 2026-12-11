//! Incremental reader for a session transcript (`<id>.jsonl`).
//!
//! Transcripts are append-only and can reach tens of megabytes, so each refresh
//! parses only what was added, and a cheap substring test skips the many record
//! types that carry nothing we show.

use super::{BackgroundTask, TaskKind};
use chrono::DateTime;
use serde_json::Value;
use std::{
    collections::HashMap,
    fs::File,
    io::{BufRead, BufReader, Seek, SeekFrom},
    path::PathBuf,
};

#[derive(Clone, Debug)]
struct Launch {
    kind: TaskKind,
    description: String,
    at: u64,
    expires: Option<u64>,
}

#[derive(Clone, Debug, Default)]
pub struct Transcript {
    path: PathBuf,
    offset: u64,
    custom_title: Option<String>,
    ai_title: Option<String>,
    pub cwd: Option<String>,
    pub branch: Option<String>,
    pub model: Option<String>,
    pub entrypoint: Option<String>,
    pub last_prompt: Option<String>,
    pub last_action: Option<String>,
    pub pending_question: Option<String>,
    pub pr_url: Option<String>,
    pub wakeup_at: Option<u64>,
    pub ended_in_error: bool,
    pub is_sidechain: bool,
    pub turns: u32,
    pub output_tokens: u64,
    pub context_tokens: u64,
    pub first_at: u64,
    pub last_at: u64,
    question_id: Option<String>,
    last_message_id: Option<String>,
    /// Tool calls that may turn out to be background launches, by tool-use id.
    candidates: HashMap<String, Launch>,
    tasks: HashMap<String, Launch>,
}

impl Transcript {
    pub fn at(path: PathBuf) -> Self {
        Self { path, ..Default::default() }
    }

    pub fn title(&self) -> Option<String> {
        self.custom_title.clone().or_else(|| self.ai_title.clone())
    }

    /// Background work that should still be going. Tasks die with their process,
    /// so anything launched before this process started is gone.
    pub fn live_tasks(&self, process_started: u64, now: u64) -> Vec<BackgroundTask> {
        let mut live: Vec<&Launch> = self
            .tasks
            .values()
            .filter(|t| t.at + 1000 >= process_started && t.expires.is_none_or(|e| e > now))
            .collect();
        live.sort_by_key(|t| t.at);
        live.into_iter()
            .map(|t| BackgroundTask { kind: t.kind, description: t.description.clone() })
            .collect()
    }

    pub fn refresh(&mut self) {
        let Ok(mut file) = File::open(&self.path) else { return };
        let len = file.metadata().map_or(0, |m| m.len());
        if len < self.offset {
            *self = Self::at(std::mem::take(&mut self.path));
        }
        if len == self.offset || file.seek(SeekFrom::Start(self.offset)).is_err() {
            return;
        }
        let mut reader = BufReader::with_capacity(1 << 18, file);
        let mut line = Vec::new();
        loop {
            line.clear();
            match reader.read_until(b'\n', &mut line) {
                // A partial last line is still being written; pick it up next time.
                Ok(n) if n > 0 && line.ends_with(b"\n") => {
                    self.offset += n as u64;
                    self.ingest(&line);
                }
                _ => break,
            }
        }
    }

    fn ingest(&mut self, line: &[u8]) {
        // `data-flow-records` and `api-request*` lines are the bulk of the file.
        let head = &line[..line.len().min(60)];
        if contains(head, b"\"type\":\"api-request") || contains(head, b"\"type\":\"data-flow") {
            return;
        }
        let Ok(v) = serde_json::from_slice::<Value>(line) else { return };
        if let Some(at) = v["timestamp"].as_str().and_then(parse_ms) {
            if self.first_at == 0 {
                self.first_at = at;
            }
            self.last_at = self.last_at.max(at);
        }
        match v["type"].as_str().unwrap_or_default() {
            "custom-title" => set(&mut self.custom_title, &v["customTitle"]),
            "ai-title" => set(&mut self.ai_title, &v["aiTitle"]),
            "last-prompt" => {
                if let Some(p) = v["lastPrompt"].as_str() {
                    self.last_prompt = Some(tidy(p, 280));
                }
            }
            "pr-link" => set(&mut self.pr_url, &v["prUrl"]),
            "queue-operation" => self.finish_tasks(v["content"].as_str().unwrap_or_default()),
            "attachment" => self.finish_tasks(v["attachment"]["prompt"].as_str().unwrap_or_default()),
            "assistant" => self.assistant(&v),
            "user" => self.user(&v),
            _ => {}
        }
    }

    fn common(&mut self, v: &Value) {
        set(&mut self.cwd, &v["cwd"]);
        set(&mut self.entrypoint, &v["entrypoint"]);
        if let Some(b) = v["gitBranch"].as_str() {
            self.branch = (!b.is_empty() && b != "HEAD").then(|| b.to_owned());
        }
        self.is_sidechain = v["isSidechain"].as_bool().unwrap_or(false);
    }

    fn assistant(&mut self, v: &Value) {
        self.common(v);
        let m = &v["message"];
        self.ended_in_error = v["isApiErrorMessage"].as_bool().unwrap_or(false);
        if let Some(model) = m["model"].as_str().filter(|m| !m.starts_with('<')) {
            self.model = Some(model.to_owned());
        }
        // One message spans several records, each repeating its usage.
        let id = m["id"].as_str().map(str::to_owned);
        if id.is_some() && id != self.last_message_id {
            let u = &m["usage"];
            let n = |k: &str| u[k].as_u64().unwrap_or(0);
            self.output_tokens += n("output_tokens");
            self.context_tokens = n("input_tokens")
                + n("cache_read_input_tokens")
                + n("cache_creation_input_tokens");
            self.last_message_id = id;
        }
        let at = self.last_at;
        for block in m["content"].as_array().into_iter().flatten() {
            if block["type"] != "tool_use" {
                continue;
            }
            let (Some(id), Some(name)) = (block["id"].as_str(), block["name"].as_str()) else {
                continue;
            };
            let input = &block["input"];
            let text = |k: &str| input[k].as_str().map(|s| tidy(s, 110));
            let description = text("description")
                .or_else(|| text("command"))
                .or_else(|| text("file_path"))
                .or_else(|| text("skill"));
            let friendly = name.rsplit("__").next().unwrap_or(name);
            self.last_action = Some(match &description {
                Some(d) => format!("{friendly}: {d}"),
                None => friendly.to_owned(),
            });
            let kind = match name {
                "Monitor" => TaskKind::Monitor,
                "Agent" | "Task" => TaskKind::Agent,
                "Bash" => TaskKind::Shell,
                "AskUserQuestion" => {
                    self.pending_question = input["questions"][0]["question"]
                        .as_str()
                        .map(|q| tidy(q, 260));
                    self.question_id = Some(id.to_owned());
                    continue;
                }
                _ => continue,
            };
            self.candidates.insert(
                id.to_owned(),
                Launch {
                    kind,
                    description: description.unwrap_or_else(|| friendly.to_owned()),
                    at,
                    expires: None,
                },
            );
        }
    }

    fn user(&mut self, v: &Value) {
        self.common(v);
        self.ended_in_error = false;
        let content = &v["message"]["content"];
        if let Some(text) = content.as_str() {
            if text.contains("<task-notification>") {
                self.finish_tasks(text);
            } else if v["isMeta"] != true {
                self.turns += 1;
                self.wakeup_at = None;
            }
            return;
        }
        let result = &v["toolUseResult"];
        if let Some(at) = result["scheduledFor"].as_u64() {
            self.wakeup_at = Some(at);
        }
        if let Some(id) = result["task_id"].as_str() {
            self.tasks.remove(id);
        }
        let mut typed = false;
        for block in content.as_array().into_iter().flatten() {
            match block["type"].as_str() {
                Some("tool_result") => {
                    let id = block["tool_use_id"].as_str().unwrap_or_default();
                    if self.question_id.as_deref() == Some(id) {
                        self.pending_question = None;
                        self.question_id = None;
                    }
                    self.settle_launch(id, result);
                }
                Some("text") => {
                    let text = block["text"].as_str().unwrap_or_default();
                    if text.contains("<task-notification>") {
                        self.finish_tasks(text);
                    } else {
                        typed = true;
                    }
                }
                Some("image") => typed = true,
                _ => {}
            }
        }
        if typed && v["isMeta"] != true {
            self.turns += 1;
            self.wakeup_at = None;
        }
    }

    /// The tool result says whether a call really went to the background, and
    /// under which task id its completion will be reported.
    fn settle_launch(&mut self, tool_use_id: &str, result: &Value) {
        let Some(mut launch) = self.candidates.remove(tool_use_id) else { return };
        let task_id = match launch.kind {
            TaskKind::Shell => result["backgroundTaskId"].as_str(),
            TaskKind::Monitor => result["taskId"].as_str(),
            TaskKind::Agent => result["agentId"].as_str().filter(|_| result["isAsync"] == true),
        };
        let Some(task_id) = task_id else { return };
        if launch.kind == TaskKind::Monitor && result["persistent"] != true {
            launch.expires = result["timeoutMs"].as_u64().map(|t| launch.at + t);
        }
        self.tasks.insert(task_id.to_owned(), launch);
    }

    /// A notification without a `<status>` is a monitor event, not an ending.
    fn finish_tasks(&mut self, text: &str) {
        for part in text.split("<task-notification>").skip(1) {
            if let (Some(id), Some(_)) = (tag(part, "task-id"), tag(part, "status")) {
                self.tasks.remove(id);
            }
        }
    }
}

fn contains(hay: &[u8], needle: &[u8]) -> bool {
    hay.windows(needle.len()).any(|w| w == needle)
}

fn set(slot: &mut Option<String>, v: &Value) {
    if let Some(s) = v.as_str().filter(|s| !s.is_empty()) {
        *slot = Some(s.to_owned());
    }
}

fn tag<'a>(text: &'a str, name: &str) -> Option<&'a str> {
    let start = text.find(&format!("<{name}>"))? + name.len() + 2;
    let end = text[start..].find(&format!("</{name}>"))? + start;
    Some(&text[start..end])
}

fn parse_ms(s: &str) -> Option<u64> {
    u64::try_from(DateTime::parse_from_rfc3339(s).ok()?.timestamp_millis()).ok()
}

/// Collapses whitespace and shortens to `max` characters.
fn tidy(s: &str, max: usize) -> String {
    let flat = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() <= max {
        return flat;
    }
    let cut: String = flat.chars().take(max - 1).collect();
    format!("{}…", cut.trim_end())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const T0: &str = "2026-12-11T10:00:00.000Z";

    fn feed(t: &mut Transcript, v: Value) {
        t.ingest(v.to_string().as_bytes());
    }

    fn call(t: &mut Transcript, id: &str, name: &str, input: Value) {
        feed(t, json!({"type":"assistant","timestamp":T0,"message":{"content":[
            {"type":"tool_use","id":id,"name":name,"input":input}]}}));
    }

    fn result(t: &mut Transcript, id: &str, r: Value) {
        feed(t, json!({"type":"user","timestamp":T0,"toolUseResult":r,"message":{"content":[
            {"type":"tool_result","tool_use_id":id}]}}));
    }

    #[test]
    fn background_shell_lives_until_its_notification() {
        let mut t = Transcript::default();
        call(&mut t, "a", "Bash", json!({"description":"build","run_in_background":true}));
        assert!(t.live_tasks(0, 0).is_empty(), "not background until the result says so");
        result(&mut t, "a", json!({"backgroundTaskId":"b1"}));
        assert_eq!(t.live_tasks(0, 0)[0].description, "build");
        feed(&mut t, json!({"type":"queue-operation","content":
            "<task-notification><task-id>b1</task-id><status>completed</status></task-notification>"}));
        assert!(t.live_tasks(0, 0).is_empty());
    }

    #[test]
    fn foreground_shell_is_never_a_task() {
        let mut t = Transcript::default();
        call(&mut t, "a", "Bash", json!({"command":"ls"}));
        result(&mut t, "a", json!({"stdout":""}));
        assert!(t.live_tasks(0, 0).is_empty());
    }

    #[test]
    fn monitor_survives_events_but_not_its_timeout() {
        let mut t = Transcript::default();
        call(&mut t, "m", "Monitor", json!({"description":"CI"}));
        result(&mut t, "m", json!({"taskId":"m1","timeoutMs":60_000,"persistent":false}));
        feed(&mut t, json!({"type":"queue-operation","content":
            "<task-notification><task-id>m1</task-id><event>tick</event></task-notification>"}));
        let start = parse_ms(T0).unwrap();
        assert_eq!(t.live_tasks(0, start + 1).len(), 1);
        assert!(t.live_tasks(0, start + 60_001).is_empty());
    }

    #[test]
    fn tasks_do_not_outlive_their_process() {
        let mut t = Transcript::default();
        call(&mut t, "a", "Bash", json!({"description":"build"}));
        result(&mut t, "a", json!({"backgroundTaskId":"b1"}));
        assert!(t.live_tasks(parse_ms(T0).unwrap() + 5_000, 0).is_empty());
    }

    #[test]
    fn a_question_is_pending_until_answered() {
        let mut t = Transcript::default();
        call(&mut t, "q", "AskUserQuestion", json!({"questions":[{"question":"Ship it?"}]}));
        assert_eq!(t.pending_question.as_deref(), Some("Ship it?"));
        result(&mut t, "q", json!({"answers":{}}));
        assert_eq!(t.pending_question, None);
    }

    #[test]
    fn usage_is_counted_once_per_message() {
        let mut t = Transcript::default();
        for _ in 0..3 {
            feed(&mut t, json!({"type":"assistant","timestamp":T0,"message":{"id":"m","model":"claude-x",
                "usage":{"output_tokens":10,"input_tokens":1,"cache_read_input_tokens":5},"content":[]}}));
        }
        assert_eq!((t.output_tokens, t.context_tokens), (10, 6));
    }

    #[test]
    fn long_text_is_shortened_on_a_character_boundary() {
        assert_eq!(tidy("a\n  b", 10), "a b");
        assert_eq!(tidy("ééééé", 3), "éé…");
    }
}
