//! Opening a session somewhere you can type into it: its Orca tab, or a
//! Terminal window.

use super::{Session, State};
use anyhow::{Context, Result, bail};
use std::{path::{Path, PathBuf}, process::Command};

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
        // A closed session can be picked up again in its own worktree.
        None if s.state == State::Ended => Some("Resume in Orca"),
        None => None,
    }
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
    fn our_own_environment_is_readable_and_filtered() {
        // This test process is not in Orca; the point is that reading works
        // and that nothing but the two variables comes back.
        let env = environment(std::process::id() as i32).expect("own environment");
        assert!(env.iter().all(|v| v.starts_with("ORCA_TERMINAL_HANDLE=") || v.starts_with("ORCA_TAB_ID=")));
    }
}
