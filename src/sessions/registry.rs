//! Reads `~/.claude/sessions/<pid>.json`, the registry Claude Code keeps of its
//! own running processes.

use serde::Deserialize;
use std::{
    fs,
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub pid: i32,
    pub session_id: String,
    #[serde(default)]
    pub cwd: String,
    #[serde(default)]
    pub started_at: u64,
    pub name: Option<String>,
    pub name_source: Option<String>,
    /// `busy`, `idle`, `waiting` or `shell`.
    pub status: Option<String>,
    pub waiting_for: Option<String>,
    pub status_updated_at: Option<u64>,
    pub updated_at: Option<u64>,
    pub entrypoint: Option<String>,
    /// `interactive` or `bg`.
    pub kind: Option<String>,
    /// Short id of a background session, for `claude attach`.
    pub job_id: Option<String>,
}

impl Entry {
    pub fn status_since(&self) -> u64 {
        self.status_updated_at.or(self.updated_at).unwrap_or(self.started_at)
    }
}

pub fn live(dir: &Path) -> Vec<Entry> {
    let Ok(files) = fs::read_dir(dir) else { return Vec::new() };
    files
        .flatten()
        .map(|f| f.path())
        // The folder also holds `.key` files. Those are secrets; never open them.
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .filter_map(|p| serde_json::from_slice::<Entry>(&fs::read(p).ok()?).ok())
        .filter(|e| is_alive(e.pid))
        .collect()
}

fn is_alive(pid: i32) -> bool {
    // Signal 0 checks for existence without touching the process. EPERM still
    // means it exists.
    pid > 0
        && (unsafe { libc::kill(pid, 0) } == 0
            || std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM))
}

pub fn transcript_path(projects: &Path, id: &str) -> Option<PathBuf> {
    let name = format!("{id}.jsonl");
    fs::read_dir(projects)
        .ok()?
        .flatten()
        .map(|d| d.path().join(&name))
        .filter(|p| p.is_file())
        // A relocated session can leave a stale copy behind.
        .max_by_key(|p| p.metadata().and_then(|m| m.modified()).ok())
}

pub fn recently_closed(
    projects: &Path,
    window: Duration,
    is_live: impl Fn(&str) -> bool,
) -> Vec<PathBuf> {
    let Ok(dirs) = fs::read_dir(projects) else { return Vec::new() };
    let cutoff = SystemTime::now() - window;
    let mut found: Vec<(SystemTime, PathBuf)> = dirs
        .flatten()
        .filter_map(|d| fs::read_dir(d.path()).ok())
        .flat_map(|d| d.flatten())
        .filter_map(|f| {
            let path = f.path();
            if path.extension()? != "jsonl" {
                return None;
            }
            let modified = f.metadata().ok()?.modified().ok()?;
            let live = is_live(&path.file_stem()?.to_string_lossy());
            (modified > cutoff && !live).then_some((modified, path))
        })
        .collect();
    found.sort_by(|a, b| b.0.cmp(&a.0));
    found.truncate(12);
    found.into_iter().map(|(_, p)| p).collect()
}
