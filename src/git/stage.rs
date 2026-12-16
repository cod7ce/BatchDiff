use std::path::Path;

use crate::git::run_git_write;

fn format_git_error(action: &str, stderr: &[u8], stdout: &[u8]) -> String {
    let err = String::from_utf8_lossy(stderr).trim().to_string();
    if !err.is_empty() {
        return format!("{action}: {err}");
    }
    let out = String::from_utf8_lossy(stdout).trim().to_string();
    if !out.is_empty() {
        return format!("{action}: {out}");
    }
    format!("{action} failed")
}

/// Stage a single changed/untracked/deleted/renamed file in `repo_path`.
pub fn stage_file(repo_path: &Path, rel_path: &str, old_path: Option<&str>) -> Result<(), String> {
    let mut args: Vec<&str> = vec!["add", "-A", "--"];
    if let Some(old) = old_path {
        args.push(old);
    }
    args.push(rel_path);

    let out = run_git_write(repo_path, &args).map_err(|e| format!("git add failed: {e}"))?;
    if out.status.success() {
        Ok(())
    } else {
        Err(format_git_error("git add", &out.stderr, &out.stdout))
    }
}

/// Unstage a single staged file in `repo_path` (preserving working-tree edits).
/// Handles both normal repositories and repositories with an unborn HEAD.
pub fn unstage_file(
    repo_path: &Path,
    rel_path: &str,
    old_path: Option<&str>,
) -> Result<(), String> {
    let mut reset_args: Vec<&str> = vec!["reset", "-q", "HEAD", "--"];
    if let Some(old) = old_path {
        reset_args.push(old);
    }
    reset_args.push(rel_path);

    let out =
        run_git_write(repo_path, &reset_args).map_err(|e| format!("git reset failed: {e}"))?;
    if out.status.success() {
        return Ok(());
    }

    // Fallback for unborn HEAD (initial commit hasn't been created yet).
    let mut rm_args: Vec<&str> = vec!["rm", "--cached", "-f", "-q", "--"];
    if let Some(old) = old_path {
        rm_args.push(old);
    }
    rm_args.push(rel_path);
    let rm_out = run_git_write(repo_path, &rm_args).map_err(|e| format!("git rm failed: {e}"))?;
    if rm_out.status.success() {
        Ok(())
    } else {
        Err(format_git_error("git reset", &out.stderr, &out.stdout))
    }
}

/// Stage all unstaged and untracked changes in `repo_path`.
pub fn stage_repo(repo_path: &Path) -> Result<(), String> {
    let out = run_git_write(repo_path, &["add", "-A"])
        .map_err(|e| format!("git add -A failed: {e}"))?;
    if out.status.success() {
        Ok(())
    } else {
        Err(format_git_error("git add -A", &out.stderr, &out.stdout))
    }
}

/// Unstage all staged changes in `repo_path` (preserving working-tree files).
pub fn unstage_repo(repo_path: &Path) -> Result<(), String> {
    let out = run_git_write(repo_path, &["reset", "-q", "HEAD"])
        .map_err(|e| format!("git reset failed: {e}"))?;
    if out.status.success() {
        return Ok(());
    }

    let rm_out = run_git_write(repo_path, &["rm", "--cached", "-r", "-f", "-q", "."])
        .map_err(|e| format!("git rm --cached failed: {e}"))?;
    if rm_out.status.success() {
        Ok(())
    } else {
        Err(format_git_error("git reset", &out.stderr, &out.stdout))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::diff::load_file_diff;
    use crate::git::status::inspect_repo;
    use crate::model::DiffScope;
    use std::fs;
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn make_temp_repo(prefix: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("batchdiff-{prefix}-{nanos}"));
        fs::create_dir_all(&dir).unwrap();
        let init = run_git_write(&dir, &["init"]).unwrap();
        assert!(init.status.success());
        let _ = run_git_write(&dir, &["config", "user.email", "test@batchdiff.local"]);
        let _ = run_git_write(&dir, &["config", "user.name", "BatchDiff Test"]);
        dir
    }

    #[test]
    fn stage_and_unstage_round_trip_on_normal_and_unborn_repo() {
        let dir = make_temp_repo("stage-rt");
        fs::write(dir.join("hello.txt"), "line1\n").unwrap();

        // Unborn HEAD: stage untracked file -> appears in Staged scope
        stage_file(&dir, "hello.txt", None).unwrap();
        let repo = inspect_repo("r".into(), "w".into(), dir.clone());
        assert_eq!(repo.files.len(), 1);
        assert!(repo.files[0].is_staged);
        assert!(!repo.files[0].is_unstaged);
        assert!(repo.files[0].matches_scope(DiffScope::Staged));
        let diff = load_file_diff(&repo.files[0], DiffScope::Staged, 3, false);
        assert_eq!(diff.additions, 1);

        // Unborn HEAD: unstage -> back to untracked / unstaged
        unstage_file(&dir, "hello.txt", None).unwrap();
        let repo = inspect_repo("r".into(), "w".into(), dir.clone());
        assert_eq!(repo.files.len(), 1);
        assert!(!repo.files[0].is_staged);
        assert!(repo.files[0].is_untracked);
        assert!(repo.files[0].matches_scope(DiffScope::Unstaged));

        // Commit, then modify, stage, verify staged diff, unstage
        stage_repo(&dir).unwrap();
        let commit = run_git_write(&dir, &["commit", "-m", "init"]).unwrap();
        assert!(commit.status.success());

        fs::write(dir.join("hello.txt"), "line1\nline2\n").unwrap();
        stage_file(&dir, "hello.txt", None).unwrap();
        let repo = inspect_repo("r".into(), "w".into(), dir.clone());
        assert_eq!(repo.files.len(), 1);
        assert!(repo.files[0].is_staged);
        assert_eq!(repo.files[0].stats_for_scope(DiffScope::Staged), (1, 0));

        unstage_repo(&dir).unwrap();
        let repo = inspect_repo("r".into(), "w".into(), dir.clone());
        assert_eq!(repo.files.len(), 1);
        assert!(!repo.files[0].is_staged);
        assert!(repo.files[0].is_unstaged);
        assert_eq!(repo.files[0].stats_for_scope(DiffScope::Unstaged), (1, 0));

        let _ = fs::remove_dir_all(&dir);
    }
}
