//! Turns a working directory into the project it belongs to, so that every
//! worktree of a repository shares one light colour.

use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
};

pub struct Resolver {
    home: PathBuf,
    cache: HashMap<String, String>,
}

impl Resolver {
    pub fn new(home: PathBuf) -> Self {
        Self { home, cache: HashMap::new() }
    }

    pub fn name_for(&mut self, cwd: &str) -> String {
        if let Some(name) = self.cache.get(cwd) {
            return name.clone();
        }
        let name = resolve(Path::new(cwd), &self.home);
        self.cache.insert(cwd.to_owned(), name.clone());
        name
    }
}

fn resolve(cwd: &Path, home: &Path) -> String {
    if cwd == home {
        return "home".into();
    }
    for dir in cwd.ancestors() {
        if dir == home {
            break;
        }
        let git = dir.join(".git");
        if git.is_dir() {
            return leaf(dir);
        }
        // In a linked worktree `.git` is a file pointing at
        // `<main repo>/.git/worktrees/<name>`.
        if let Ok(text) = fs::read_to_string(&git)
            && let Some(target) = text.trim().strip_prefix("gitdir:")
        {
            return main_repo(target.trim()).unwrap_or_else(|| leaf(dir));
        }
    }
    by_convention(cwd).unwrap_or_else(|| leaf(cwd))
}

/// A deleted worktree has no `.git` left to ask, but its path usually still
/// names the repository: `workspaces/<repo>/<name>` or `<repo>/.claude/worktrees`.
fn by_convention(cwd: &Path) -> Option<String> {
    let parts: Vec<_> = cwd.iter().map(|p| p.to_string_lossy()).collect();
    if let Some(i) = parts.iter().position(|p| p == "workspaces") {
        return parts.get(i + 1).map(|p| p.to_string());
    }
    let i = parts.iter().position(|p| p == ".claude")?;
    parts.get(i.checked_sub(1)?).map(|p| p.to_string())
}

fn main_repo(gitdir: &str) -> Option<String> {
    let (repo, _) = gitdir.split_once("/.git/worktrees/").or_else(|| {
        // Bare clones keep worktrees directly under `<repo>.git/worktrees`.
        gitdir.split_once("/worktrees/")
    })?;
    Some(leaf(Path::new(repo)).trim_end_matches(".git").to_owned())
}

fn leaf(path: &Path) -> String {
    path.file_name()
        .map_or_else(|| "unknown".into(), |n| n.to_string_lossy().into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn worktrees_resolve_to_their_main_repository() {
        assert_eq!(main_repo("/a/loupe/.git/worktrees/fix-1").as_deref(), Some("loupe"));
        assert_eq!(main_repo("/a/loupe.git/worktrees/fix-1").as_deref(), Some("loupe"));
        assert_eq!(main_repo("/a/plain"), None);
    }

    #[test]
    fn deleted_worktrees_still_name_their_repository() {
        let home = Path::new("/h");
        assert_eq!(resolve(Path::new("/h/orca/workspaces/terrier/gone/src"), home), "terrier");
        assert_eq!(resolve(Path::new("/h/code/web/.claude/worktrees/x"), home), "web");
    }

    #[test]
    fn home_and_plain_folders_have_readable_names() {
        let home = Path::new("/nonexistent-home/pat");
        assert_eq!(resolve(home, home), "home");
        assert_eq!(resolve(&home.join("notes"), home), "notes");
    }
}
