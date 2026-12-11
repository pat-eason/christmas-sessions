//! Live view of the Claude Code sessions on this machine.
//!
//! Everything here is read-only and local: the registry in `~/.claude/sessions`
//! says which sessions are alive and what they are doing, and each session's
//! transcript supplies the details shown in the popup.

mod demo;
pub mod launch;
mod project;
mod registry;
mod transcript;

pub use demo::demo_sessions;

use std::{
    collections::HashMap,
    path::PathBuf,
    sync::mpsc::{Receiver, Sender, channel},
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use transcript::Transcript;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum State {
    /// Blocked on the user: a question, a permission prompt or an open dialog.
    Waiting,
    /// Mid-turn.
    Running,
    /// Turn is over but a monitor, wake-up or schedule will bring it back.
    Monitoring,
    /// Turn is over but shells or agents it launched are still working.
    Background,
    /// Last turn ended in an API error.
    Error,
    /// Turn finished; the session is open and ready.
    Done,
    /// The process has exited.
    Ended,
}

impl State {
    pub const ALL: [State; 7] = [
        State::Waiting,
        State::Running,
        State::Monitoring,
        State::Background,
        State::Error,
        State::Done,
        State::Ended,
    ];

    pub fn label(self) -> &'static str {
        match self {
            State::Waiting => "Waiting for you",
            State::Running => "Running",
            State::Monitoring => "Monitoring",
            State::Background => "Background work",
            State::Error => "Hit an error",
            State::Done => "Done",
            State::Ended => "Closed",
        }
    }

    pub fn light_behaviour(self) -> &'static str {
        match self {
            State::Waiting => "blinks brightly",
            State::Running => "twinkles",
            State::Monitoring => "breathes slowly",
            State::Background => "chases along the string",
            State::Error => "flickers",
            State::Done => "glows steadily",
            State::Ended => "dim embers",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct BackgroundTask {
    pub kind: TaskKind,
    pub description: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TaskKind {
    Shell,
    Agent,
    Monitor,
}

#[derive(Clone, Debug)]
pub struct Session {
    pub id: String,
    pub title: String,
    pub project: String,
    pub cwd: String,
    pub branch: Option<String>,
    pub state: State,
    /// What it is waiting on, when `state` is `Waiting`.
    pub waiting_for: Option<String>,
    pub model: Option<String>,
    pub entrypoint: String,
    pub last_prompt: Option<String>,
    pub last_action: Option<String>,
    pub background: Vec<BackgroundTask>,
    pub pr_url: Option<String>,
    pub turns: u32,
    pub output_tokens: u64,
    pub context_tokens: u64,
    /// Unix milliseconds.
    pub started_at: u64,
    pub state_since: u64,
    /// Where the session lives, when it is still running.
    pub host: Option<Host>,
    /// Its folder is inside a worktree Orca manages.
    pub in_orca_worktree: bool,
    /// Claude Desktop's own id for it (`local_…`), when Desktop runs it.
    pub desktop_id: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Host {
    pub pid: i32,
    /// Background session, reachable with `claude attach`.
    pub job: Option<String>,
    /// Running in an Orca terminal.
    pub orca: Option<launch::OrcaPane>,
}

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

/// Sessions that closed within this window still hang on the tree, dimmed.
const RECENTLY_CLOSED: Duration = Duration::from_secs(6 * 3600);
const MAX_SESSIONS: usize = 48;

struct Scanner {
    claude_dir: PathBuf,
    transcripts: HashMap<String, Transcript>,
    projects: project::Resolver,
    /// Orca panes by process; a process never moves between panes.
    panes: HashMap<i32, Option<launch::OrcaPane>>,
    places: launch::Places,
    home: PathBuf,
}

impl Scanner {
    fn scan(&mut self) -> Vec<Session> {
        let now = now_ms();
        self.places.refresh(&self.home);
        let mut out: Vec<Session> = Vec::new();
        for entry in registry::live(&self.claude_dir.join("sessions")) {
            // One session can be resumed in two processes; the newest one wins.
            if let Some(prev) = out.iter_mut().find(|s| s.id == entry.session_id) {
                if prev.state_since >= entry.status_since() {
                    continue;
                }
                let id = entry.session_id.clone();
                out.retain(|s| s.id != id);
            }
            let session = self.session_from(&entry, now);
            out.push(session);
        }
        let closed = registry::recently_closed(
            &self.claude_dir.join("projects"),
            RECENTLY_CLOSED,
            |id| out.iter().any(|s| s.id == id),
        );
        for path in closed {
            let Some(id) = path.file_stem().map(|s| s.to_string_lossy().into_owned()) else {
                continue;
            };
            let t = self
                .transcripts
                .entry(id.clone())
                .or_insert_with(|| Transcript::at(path));
            t.refresh();
            // Untitled leftovers are headless `claude -p` runs, not sessions.
            if t.turns == 0 || t.is_sidechain || t.title().is_none() {
                continue;
            }
            let facts = t.clone();
            let cwd = facts.cwd.clone().unwrap_or_default();
            out.push(Session {
                title: facts.title().unwrap_or_else(|| "Untitled session".into()),
                project: self.projects.name_for(&cwd),
                branch: facts.branch.clone(),
                state: State::Ended,
                waiting_for: None,
                model: facts.model.clone(),
                entrypoint: facts.entrypoint.clone().unwrap_or_default(),
                last_prompt: facts.last_prompt.clone(),
                last_action: facts.last_action.clone(),
                background: Vec::new(),
                pr_url: facts.pr_url.clone(),
                turns: facts.turns,
                output_tokens: facts.output_tokens,
                context_tokens: facts.context_tokens,
                started_at: facts.first_at,
                state_since: facts.last_at,
                host: None,
                in_orca_worktree: self.places.in_orca(&cwd),
                desktop_id: self.places.desktop_id(&id),
                cwd,
                id,
            });
        }
        out.sort_by(|a, b| {
            (a.state == State::Ended)
                .cmp(&(b.state == State::Ended))
                .then(b.state_since.cmp(&a.state_since))
        });
        out.truncate(MAX_SESSIONS);
        // Stable order keeps each session on the same bulbs while it lives.
        out.sort_by(|a, b| a.started_at.cmp(&b.started_at).then(a.id.cmp(&b.id)));
        let ids: std::collections::HashSet<&str> = out.iter().map(|s| s.id.as_str()).collect();
        self.transcripts.retain(|id, _| ids.contains(id.as_str()));
        out
    }

    fn session_from(&mut self, e: &registry::Entry, now: u64) -> Session {
        let id = e.session_id.clone();
        if !self.transcripts.contains_key(&id)
            && let Some(path) = registry::transcript_path(&self.claude_dir.join("projects"), &id)
        {
            self.transcripts
                .insert(id.clone(), Transcript::at(path));
        }
        let facts = match self.transcripts.get_mut(&id) {
            Some(t) => {
                t.refresh();
                t.clone()
            }
            None => Transcript::default(),
        };
        let background = facts.live_tasks(e.started_at, now);
        let state = classify(e.status.as_deref(), &facts, &background, now);
        let waiting_for = (state == State::Waiting).then(|| {
            facts
                .pending_question
                .clone()
                .or_else(|| e.waiting_for.clone())
                .unwrap_or_else(|| "your reply".into())
        });
        Session {
            title: e
                .name
                .clone()
                .filter(|_| e.name_source.as_deref() == Some("user"))
                .or_else(|| facts.title())
                .or_else(|| e.name.clone())
                .unwrap_or_else(|| "Untitled session".into()),
            project: self.projects.name_for(&e.cwd),
            cwd: e.cwd.clone(),
            branch: facts.branch.clone(),
            state,
            waiting_for,
            model: facts.model.clone(),
            entrypoint: e.entrypoint.clone().unwrap_or_default(),
            last_prompt: facts.last_prompt.clone(),
            last_action: facts.last_action.clone(),
            background,
            pr_url: facts.pr_url.clone(),
            turns: facts.turns,
            output_tokens: facts.output_tokens,
            context_tokens: facts.context_tokens,
            // The registry restarts the clock on every resume.
            started_at: if facts.first_at > 0 { facts.first_at.min(e.started_at) } else { e.started_at },
            state_since: e.status_since(),
            host: Some(Host {
                pid: e.pid,
                job: e.job_id.clone().filter(|_| e.kind.as_deref() == Some("bg")),
                orca: self.panes.entry(e.pid).or_insert_with(|| launch::orca_pane(e.pid)).clone(),
            }),
            in_orca_worktree: self.places.in_orca(&e.cwd),
            desktop_id: self.places.desktop_id(&id),
            id,
        }
    }
}

/// The registry's own status is authoritative; the transcript only refines an
/// otherwise idle session into "something is still going on out there".
fn classify(
    status: Option<&str>,
    facts: &Transcript,
    tasks: &[BackgroundTask],
    now: u64,
) -> State {
    let monitoring = tasks.iter().any(|t| t.kind == TaskKind::Monitor)
        || facts.wakeup_at.is_some_and(|at| at > now);
    match status {
        Some("waiting") => State::Waiting,
        Some("busy") if facts.pending_question.is_some() => State::Waiting,
        Some("busy") => State::Running,
        _ if facts.ended_in_error => State::Error,
        _ if monitoring => State::Monitoring,
        Some("shell") => State::Background,
        _ if !tasks.is_empty() => State::Background,
        _ => State::Done,
    }
}

/// Polls in the background and hands over a fresh list whenever it has one.
pub struct Watcher {
    rx: Receiver<Vec<Session>>,
}

impl Watcher {
    pub fn spawn(wake: impl Fn() + Send + 'static) -> Self {
        let (tx, rx): (Sender<Vec<Session>>, _) = channel();
        std::thread::Builder::new()
            .name("sessions".into())
            .spawn(move || {
                let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
                let claude_dir = std::env::var_os("CLAUDE_CONFIG_DIR")
                    .map_or_else(|| home.join(".claude"), PathBuf::from);
                let mut scanner = Scanner {
                    claude_dir,
                    transcripts: HashMap::new(),
                    projects: project::Resolver::new(home.clone()),
                    panes: HashMap::new(),
                    places: launch::Places::default(),
                    home,
                };
                while tx.send(scanner.scan()).is_ok() {
                    wake();
                    std::thread::sleep(Duration::from_millis(1500));
                }
            })
            .expect("spawn session watcher");
        Self { rx }
    }

    pub fn latest(&self) -> Option<Vec<Session>> {
        self.rx.try_iter().last()
    }

    /// Blocks for the first scan. Used by `--list-sessions` and `--shot`.
    pub fn wait(&self) -> Vec<Session> {
        self.rx.recv().unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn task(kind: TaskKind) -> BackgroundTask {
        BackgroundTask { kind, description: String::new() }
    }

    #[test]
    fn registry_status_wins_over_leftover_tasks() {
        let t = Transcript::default();
        let tasks = [task(TaskKind::Monitor)];
        assert_eq!(classify(Some("busy"), &t, &tasks, 0), State::Running);
        assert_eq!(classify(Some("waiting"), &t, &tasks, 0), State::Waiting);
    }

    #[test]
    fn idle_is_refined_by_outstanding_work() {
        let t = Transcript::default();
        assert_eq!(classify(Some("idle"), &t, &[], 0), State::Done);
        assert_eq!(classify(Some("idle"), &t, &[task(TaskKind::Monitor)], 0), State::Monitoring);
        assert_eq!(classify(Some("shell"), &t, &[], 0), State::Background);
        assert_eq!(classify(Some("idle"), &t, &[task(TaskKind::Agent)], 0), State::Background);
    }

    #[test]
    fn a_future_wakeup_counts_as_monitoring_until_it_fires() {
        let mut t = Transcript::default();
        t.wakeup_at = Some(1_000);
        assert_eq!(classify(Some("idle"), &t, &[], 999), State::Monitoring);
        assert_eq!(classify(Some("idle"), &t, &[], 1_001), State::Done);
    }
}
