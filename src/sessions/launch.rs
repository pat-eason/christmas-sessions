//! Opening a session somewhere you can type into it: its Orca tab, Claude
//! Desktop, or a Terminal window.

use super::{Session, State};
use anyhow::{Context, Result, bail};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

/// What the other apps know about sessions, looked up now and then rather
/// than on every scan: the folders Orca manages, and the sessions Claude
/// Desktop owns.
#[derive(Default)]
pub struct Places {
    orca_roots: Vec<PathBuf>,
    /// Claude Desktop's `local_…` id, by the CLI session id it runs.
    desktop: HashMap<String, String>,
    checked: Option<Instant>,
}

impl Places {
    const EVERY: Duration = Duration::from_secs(20);

    pub fn refresh(&mut self, home: &Path) {
        if self.checked.is_some_and(|t| t.elapsed() < Self::EVERY) {
            return;
        }
        self.checked = Some(Instant::now());
        // Keep the last good answer when Orca is closed or slow.
        if let Some(roots) = orca_worktrees() {
            self.orca_roots = roots;
        }
        self.desktop = desktop_sessions(&home.join("Library/Application Support/Claude/claude-code-sessions"));
    }

    /// The folder lies inside a worktree Orca manages, so Orca can open a tab there.
    pub fn in_orca(&self, cwd: &str) -> bool {
        !cwd.is_empty() && self.orca_roots.iter().any(|root| Path::new(cwd).starts_with(root))
    }

    pub fn desktop_id(&self, cli_session: &str) -> Option<String> {
        self.desktop.get(cli_session).cloned()
    }
}

/// Paths of Orca's worktrees, or `None` when Orca would not say.
fn orca_worktrees() -> Option<Vec<PathBuf>> {
    let out = run_briefly(Command::new(orca_cli()?).args(["worktree", "list", "--json"]), Duration::from_secs(3))?;
    let list: serde_json::Value = serde_json::from_slice(&out).ok()?;
    let worktrees = list["result"]["worktrees"].as_array()?;
    Some(
        worktrees
            .iter()
            .filter(|w| w["isArchived"] != true)
            .filter_map(|w| w["path"].as_str())
            .map(PathBuf::from)
            .collect(),
    )
}

/// Runs a command for its output, giving up after `limit` so a wedged app
/// cannot stall the scanner.
fn run_briefly(cmd: &mut Command, limit: Duration) -> Option<Vec<u8>> {
    use std::io::Read;
    let mut child = cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
    let mut stdout = child.stdout.take()?;
    let reader = std::thread::spawn(move || {
        let mut buf = Vec::new();
        stdout.read_to_end(&mut buf).map(|_| buf)
    });
    let start = Instant::now();
    loop {
        match child.try_wait().ok()? {
            Some(status) if status.success() => return reader.join().ok()?.ok(),
            Some(_) => return None,
            None if start.elapsed() > limit => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
            None => std::thread::sleep(Duration::from_millis(25)),
        }
    }
}

/// Claude Desktop keeps one record per session, at
/// `<account>/<org>/local_<id>.json`, naming every CLI session it has run.
fn desktop_sessions(dir: &Path) -> HashMap<String, String> {
    let mut out = HashMap::new();
    let records = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .flat_map(|account| std::fs::read_dir(account.path()).into_iter().flatten().flatten())
        .flat_map(|org| std::fs::read_dir(org.path()).into_iter().flatten().flatten())
        .map(|f| f.path())
        .filter(|p| p.extension().is_some_and(|e| e == "json") && p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("local_")));
    for path in records {
        let Some(record) = std::fs::read(&path).ok().and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok()) else { continue };
        let Some(local) = record["sessionId"].as_str().filter(|id| is_desktop_id(id)) else { continue };
        let previous = record["previousCliSessionIds"].as_array().into_iter().flatten();
        for cli in std::iter::once(&record["cliSessionId"]).chain(previous).filter_map(|v| v.as_str()) {
            out.insert(cli.to_owned(), local.to_owned());
        }
    }
    out
}

/// The shapes Claude Desktop's deep links accept; anything else is refused there.
fn is_desktop_id(id: &str) -> bool {
    id.strip_prefix("local_").is_some_and(|r| (1..=64).contains(&r.len()) && r.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'))
}

fn is_uuid(id: &str) -> bool {
    let groups: Vec<&str> = id.split('-').collect();
    groups.iter().map(|g| g.len()).eq([8, 4, 4, 4, 12]) && groups.iter().all(|g| g.bytes().all(|b| b.is_ascii_hexdigit()))
}

fn claude_app() -> Option<PathBuf> {
    let home = std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Applications/Claude.app"));
    [PathBuf::from("/Applications/Claude.app")].into_iter().chain(home).find(|p| p.is_dir())
}

#[derive(Clone, Debug, PartialEq)]
pub struct OrcaPane {
    pub handle: String,
    pub tab: Option<String>,
}

/// Orca hands every terminal its handle through the environment, so a
/// session's own process says which tab it is in.
pub fn orca_pane(pid: i32) -> Option<OrcaPane> {
    let env = environment(pid)?;
    let get = |key: &str| env.iter().find_map(|v| v.strip_prefix(key)?.strip_prefix('=')).map(str::to_owned);
    Some(OrcaPane { handle: get("ORCA_TERMINAL_HANDLE")?, tab: get("ORCA_TAB_ID") })
}

/// Another process's environment, read the way `ps eww` does. Only the two
/// variables above are ever kept; the rest is dropped without being parsed.
#[cfg(target_os = "macos")]
fn environment(pid: i32) -> Option<Vec<String>> {
    let mut size = 0usize;
    let mut mib = [libc::CTL_KERN, libc::KERN_PROCARGS2, pid];
    // SAFETY: a size query; the kernel writes only `size`.
    if unsafe { libc::sysctl(mib.as_mut_ptr(), 3, std::ptr::null_mut(), &mut size, std::ptr::null_mut(), 0) } != 0 {
        return None;
    }
    let mut buf = vec![0u8; size];
    // SAFETY: `buf` holds `size` bytes, which the kernel will not exceed.
    if unsafe { libc::sysctl(mib.as_mut_ptr(), 3, buf.as_mut_ptr().cast(), &mut size, std::ptr::null_mut(), 0) } != 0 {
        return None;
    }
    buf.truncate(size);
    // Layout: argc, executable path, padding, argv strings, environment strings.
    let argc = i32::from_ne_bytes(buf.get(..4)?.try_into().ok()?) as usize;
    let mut parts = buf[4..].split(|b| *b == 0).filter(|s| !s.is_empty());
    parts.next()?;
    Some(
        parts
            .skip(argc)
            .filter(|s| s.starts_with(b"ORCA_TERMINAL_HANDLE=") || s.starts_with(b"ORCA_TAB_ID="))
            .map(|s| String::from_utf8_lossy(s).into_owned())
            .collect(),
    )
}

#[cfg(not(target_os = "macos"))]
fn environment(pid: i32) -> Option<Vec<String>> {
    let raw = std::fs::read(format!("/proc/{pid}/environ")).ok()?;
    Some(raw.split(|b| *b == 0).filter(|s| s.starts_with(b"ORCA_TERMINAL_HANDLE=") || s.starts_with(b"ORCA_TAB_ID=")).map(|s| String::from_utf8_lossy(s).into_owned()).collect())
}

/// The Orca command line tool, wherever the installer put it. Apps launched
/// from Finder do not inherit the shell's PATH, so look in the usual places.
pub fn orca_cli() -> Option<PathBuf> {
    let candidates = [
        "/usr/local/bin/orca",
        "/opt/homebrew/bin/orca",
        "/Applications/Orca.app/Contents/Resources/bin/orca",
    ];
    let home = std::env::var_os("HOME").map(PathBuf::from);
    candidates
        .iter()
        .map(PathBuf::from)
        .chain(home.map(|h| h.join("Applications/Orca.app/Contents/Resources/bin/orca")))
        .find(|p| p.is_file())
}

/// What the Orca button would do for this session, if anything.
pub fn orca_action(s: &Session) -> Option<&'static str> {
    orca_cli()?;
    match s.host.as_ref().and_then(|h| h.orca.as_ref()) {
        Some(_) => Some("Open in Orca"),
        // A closed session can be picked up again, if Orca manages its folder.
        None if s.state == State::Ended && s.in_orca_worktree => Some("Resume in Orca"),
        None => None,
    }
}

/// Label and explanation for the Claude Desktop button, if it has one.
pub fn claude_action(s: &Session) -> Option<(&'static str, &'static str)> {
    claude_app()?;
    if s.desktop_id.is_some() {
        return Some(("Open in Claude", "Shows it in Claude Desktop, where it was started."));
    }
    // A live terminal session would end up running twice, so only closed ones move over.
    (s.host.is_none() && is_uuid(&s.id)).then_some(("Resume in Claude", "Brings it into Claude Desktop and carries on there."))
}

pub fn open_in_claude(s: &Session) -> Result<&'static str> {
    claude_app().context("Claude Desktop is not installed")?;
    let (url, said) = match &s.desktop_id {
        Some(local) if is_desktop_id(local) => (format!("claude://code/continue?session={local}"), "Opened it in Claude."),
        Some(_) => bail!("Claude Desktop's id for it looks wrong"),
        None if s.host.is_none() && is_uuid(&s.id) => (format!("claude://resume?session={}", s.id), "Resuming it in Claude."),
        None => bail!("it is running outside Claude Desktop"),
    };
    if !Command::new("open").arg(&url).status()?.success() {
        bail!("Claude Desktop would not open");
    }
    Ok(said)
}

/// Label, and an explanation when it matters, for the Terminal button.
pub fn terminal_action(s: &Session) -> (&'static str, Option<&'static str>) {
    match &s.host {
        None => ("Resume in Terminal", None),
        Some(h) if h.job.is_some() => ("Open in Terminal", Some("Attaches to the background session; it keeps running when you close the window.")),
        Some(_) => ("Open a copy in Terminal", Some("It is still running elsewhere, so this starts a fork with its own id rather than typing into the same conversation twice.")),
    }
}

pub fn open_in_orca(s: &Session) -> Result<&'static str> {
    let cli = orca_cli().context("Orca's command line tool is not installed")?;
    let run = |args: &[&str]| -> Result<String> {
        let out = Command::new(&cli).args(args).output().context("could not run orca")?;
        if !out.status.success() {
            bail!("{}", String::from_utf8_lossy(&out.stderr).lines().next().unwrap_or("orca failed").to_owned());
        }
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    };
    if let Some(pane) = s.host.as_ref().and_then(|h| h.orca.clone()) {
        // Handles change when Orca restarts; the tab id survives, so fall back to it.
        let list: serde_json::Value = serde_json::from_str(&run(&["terminal", "list", "--json"])?)?;
        let terminals = list["result"]["terminals"].as_array().cloned().unwrap_or_default();
        let handle = terminals
            .iter()
            .find(|t| t["handle"] == pane.handle.as_str())
            .or_else(|| terminals.iter().find(|t| pane.tab.as_deref().is_some_and(|tab| t["tabId"] == tab)))
            .and_then(|t| t["handle"].as_str())
            .context("its Orca tab has closed")?
            .to_owned();
        run(&["terminal", "switch", "--terminal", &handle, "--json"])?;
        activate("Orca");
        return Ok("Switched to its tab in Orca.");
    }
    let command = format!("claude --resume {}", s.id);
    run(&["terminal", "create", "--worktree", &format!("path:{}", s.cwd), "--title", &s.title, "--command", &command, "--focus", "--json"])
        .context("Orca does not manage that folder")?;
    activate("Orca");
    Ok("Resumed in a new Orca tab.")
}

pub fn open_in_terminal(s: &Session) -> Result<&'static str> {
    if !Path::new(&s.cwd).is_dir() {
        bail!("its folder no longer exists");
    }
    let script = terminal_script(s);
    let dir = std::env::temp_dir().join("christmas-sessions");
    std::fs::create_dir_all(&dir)?;
    let path = dir.join(format!("{}.command", s.id.chars().filter(char::is_ascii_alphanumeric).collect::<String>()));
    std::fs::write(&path, script)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700))?;
    }
    let ok = Command::new("open").args(["-a", "Terminal"]).arg(&path).status()?.success();
    if !ok {
        bail!("Terminal would not open");
    }
    Ok(match &s.host {
        None => "Resuming in Terminal.",
        Some(h) if h.job.is_some() => "Attached in Terminal.",
        Some(_) => "Opened a copy in Terminal.",
    })
}

/// Shell script Terminal runs: it deletes itself, then hands over to `claude`.
/// A login shell picks up the user's PATH, which an app from Finder lacks.
fn terminal_script(s: &Session) -> String {
    let q = |v: &str| format!("'{}'", v.replace('\'', "'\\''"));
    let run = match &s.host {
        None => format!("claude --resume {}", q(&s.id)),
        Some(h) => match &h.job {
            Some(job) => format!("claude attach {}", q(job)),
            None => format!("claude --resume {} --fork-session", q(&s.id)),
        },
    };
    format!("#!/bin/zsh -l\nrm -f -- \"$0\"\ncd {} || exit 1\nprintf '\\e]0;%s\\a' {}\nexec {run}\n", q(&s.cwd), q(&s.title))
}

fn activate(app: &str) {
    let _ = Command::new("open").args(["-a", app]).status();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sessions::{Host, demo_sessions};

    fn session(host: Option<Host>) -> Session {
        let mut s = demo_sessions().remove(0);
        s.cwd = "/tmp/it's here".into();
        s.host = host;
        s
    }

    #[test]
    fn running_sessions_are_never_resumed_in_place() {
        let live = Host { pid: 1, job: None, orca: None };
        assert!(terminal_script(&session(Some(live))).contains("--fork-session"));
        let bg = Host { pid: 1, job: Some("ab12".into()), orca: None };
        assert!(terminal_script(&session(Some(bg))).contains("exec claude attach 'ab12'"));
        let closed = terminal_script(&session(None));
        assert!(closed.contains("exec claude --resume 'demo-00'\n"));
        assert!(closed.contains("cd '/tmp/it'\\''s here'"), "quotes survive: {closed}");
    }

    #[test]
    fn the_script_runs_the_command_it_names() {
        // Run it for real with a stand-in `claude` that just reports its arguments.
        let dir = std::env::temp_dir().join(format!("cs-launch-{}", std::process::id()));
        let bin = dir.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::create_dir_all(dir.join("it's here")).unwrap();
        std::fs::write(bin.join("claude"), "#!/bin/sh\necho \"$PWD|$*\"\n").unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(bin.join("claude"), std::fs::Permissions::from_mode(0o755)).unwrap();
        let script = dir.join("s.command");
        let mut s = session(None);
        s.cwd = dir.join("it's here").to_string_lossy().into_owned();
        // Skip the login shell so the test does not depend on the user's profile.
        std::fs::write(&script, terminal_script(&s).replacen("#!/bin/zsh -l", "#!/bin/zsh", 1)).unwrap();
        let out = Command::new("/bin/zsh").arg(&script).env("PATH", format!("{}:/usr/bin:/bin", bin.display())).output().unwrap();
        let text = String::from_utf8_lossy(&out.stdout);
        assert!(text.ends_with("it's here|--resume demo-00\n"), "{text:?} {}", String::from_utf8_lossy(&out.stderr));
        assert!(!script.exists(), "the script removes itself");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn orca_resume_needs_a_folder_orca_manages() {
        let mut s = session(None);
        s.state = State::Ended;
        s.in_orca_worktree = false;
        let places = Places { orca_roots: vec!["/h/orca/terrier".into()], ..Places::default() };
        assert!(places.in_orca("/h/orca/terrier/src"));
        assert!(!places.in_orca("/h/orca/terrier-old"), "a sibling with the same prefix is not inside");
        assert!(!places.in_orca(""));
        if orca_cli().is_some() {
            assert_eq!(orca_action(&s), None);
            s.in_orca_worktree = true;
            assert_eq!(orca_action(&s), Some("Resume in Orca"));
        }
    }

    #[test]
    fn desktop_records_map_every_cli_id_to_the_desktop_session() {
        let dir = std::env::temp_dir().join(format!("cs-desktop-{}", std::process::id()));
        let org = dir.join("acct/org");
        std::fs::create_dir_all(&org).unwrap();
        std::fs::write(org.join("local_abc-1.json"), r#"{"sessionId":"local_abc-1","cliSessionId":"new","previousCliSessionIds":["old"]}"#).unwrap();
        std::fs::write(org.join("local_bad.json"), r#"{"sessionId":"local_x?y","cliSessionId":"evil"}"#).unwrap();
        std::fs::write(org.join("notes.json"), r#"{"sessionId":"local_z","cliSessionId":"skip"}"#).unwrap();
        let map = desktop_sessions(&dir);
        assert_eq!(map.get("new").map(String::as_str), Some("local_abc-1"));
        assert_eq!(map.get("old").map(String::as_str), Some("local_abc-1"));
        assert_eq!(map.len(), 2, "{map:?}");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn only_closed_terminal_sessions_move_into_claude() {
        if claude_app().is_none() {
            return;
        }
        let uuid = "af428613-0d9f-481f-a036-dd0a299e02df";
        let mut s = session(None);
        s.id = uuid.into();
        assert_eq!(claude_action(&s).map(|a| a.0), Some("Resume in Claude"));
        s.host = Some(Host { pid: 1, job: None, orca: None });
        assert_eq!(claude_action(&s), None, "a live terminal session is not copied");
        s.desktop_id = Some("local_8d48".into());
        assert_eq!(claude_action(&s).map(|a| a.0), Some("Open in Claude"));
        assert!(is_uuid(uuid) && !is_uuid("demo-00") && !is_uuid("af428613-0d9f-481f-a036-dd0a299e02dz"));
    }

    #[test]
    fn our_own_environment_is_readable_and_filtered() {
        // This test process is not in Orca; the point is that reading works
        // and that nothing but the two variables comes back.
        let env = environment(std::process::id() as i32).expect("own environment");
        assert!(env.iter().all(|v| v.starts_with("ORCA_TERMINAL_HANDLE=") || v.starts_with("ORCA_TAB_ID=")));
    }
}
