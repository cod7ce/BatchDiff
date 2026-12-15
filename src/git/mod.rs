pub mod diff;
pub mod discovery;
pub mod stage;
pub mod status;

use std::path::Path;
use std::process::{Command, Output};

/// Run `git` in `repo_path` with `GIT_OPTIONAL_LOCKS=0` so read-only inspection
/// never contends with IDEs or AI agents running concurrent git operations.
pub fn run_git(repo_path: &Path, args: &[&str]) -> std::io::Result<Output> {
    Command::new("git")
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env("LC_ALL", "C")
        .arg("-C")
        .arg(repo_path)
        .args(args)
        .output()
}

/// Run a mutating `git` command (e.g. `add`, `reset`) with standard index locking.
pub fn run_git_write(repo_path: &Path, args: &[&str]) -> std::io::Result<Output> {
    Command::new("git")
        .env("LC_ALL", "C")
        .arg("-C")
        .arg(repo_path)
        .args(args)
        .output()
}

/// Split a relative file path into `(dir_with_trailing_slash, file_name)`.
pub fn split_rel_path(rel_path: &str) -> (String, String) {
    match rel_path.rsplit_once('/') {
        Some((dir, name)) => (format!("{dir}/"), name.to_string()),
        None => (String::new(), rel_path.to_string()),
    }
}
