use std::collections::HashSet;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

use crate::git::run_git_write;
use crate::model::{LineKind, RawHunk};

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

/// Stage a batch of relative paths (files or directories) in `repo_path`.
pub fn stage_paths(repo_path: &Path, paths: &[String]) -> Result<(), String> {
    if paths.is_empty() {
        return Ok(());
    }
    let mut args: Vec<&str> = Vec::with_capacity(paths.len() + 3);
    args.extend_from_slice(&["add", "-A", "--"]);
    for p in paths {
        args.push(p.as_str());
    }
    let out = run_git_write(repo_path, &args).map_err(|e| format!("git add failed: {e}"))?;
    if out.status.success() {
        Ok(())
    } else {
        Err(format_git_error("git add", &out.stderr, &out.stdout))
    }
}

/// Unstage a batch of relative paths (files or directories) in `repo_path`.
pub fn unstage_paths(repo_path: &Path, paths: &[String]) -> Result<(), String> {
    if paths.is_empty() {
        return Ok(());
    }
    let mut reset_args: Vec<&str> = Vec::with_capacity(paths.len() + 4);
    reset_args.extend_from_slice(&["reset", "-q", "HEAD", "--"]);
    for p in paths {
        reset_args.push(p.as_str());
    }
    let out =
        run_git_write(repo_path, &reset_args).map_err(|e| format!("git reset failed: {e}"))?;
    if out.status.success() {
        return Ok(());
    }

    let mut rm_args: Vec<&str> = Vec::with_capacity(paths.len() + 6);
    rm_args.extend_from_slice(&["rm", "--cached", "-r", "-f", "-q", "--"]);
    for p in paths {
        rm_args.push(p.as_str());
    }
    let rm_out = run_git_write(repo_path, &rm_args).map_err(|e| format!("git rm failed: {e}"))?;
    if rm_out.status.success() {
        Ok(())
    } else {
        Err(format_git_error("git reset", &out.stderr, &out.stdout))
    }
}

/// Move a file or directory to macOS Trash using native `/usr/bin/trash`,
/// falling back to direct removal only if `/usr/bin/trash` is unavailable.
pub fn move_to_trash(path: &Path) -> Result<(), String> {
    if !path.exists() && path.symlink_metadata().is_err() {
        return Ok(());
    }
    #[cfg(target_os = "macos")]
    {
        let out = Command::new("/usr/bin/trash").arg(path).output();
        match out {
            Ok(o) if o.status.success() => return Ok(()),
            Ok(o) => {
                let err = String::from_utf8_lossy(&o.stderr).trim().to_string();
                return Err(if err.is_empty() {
                    format!("Failed to move {} to Trash", path.display())
                } else {
                    format!("trash: {err}")
                });
            }
            Err(_) => {}
        }
    }
    if path.is_dir() {
        std::fs::remove_dir_all(path).map_err(|e| format!("remove_dir_all failed: {e}"))
    } else {
        std::fs::remove_file(path).map_err(|e| format!("remove_file failed: {e}"))
    }
}

#[derive(Debug, Clone)]
pub struct DiscardTargetFile {
    pub rel_path: String,
    pub old_path: Option<String>,
    pub is_untracked: bool,
    pub is_staged: bool,
}

/// Discard changes for a batch of files within a single repository.
///
/// - When `reset_staged == false`: restores working-tree changes from index (`git checkout --`).
///   Untracked files are only moved to macOS Trash if `include_untracked == true`.
/// - When `reset_staged == true`: also unstages staged edits before restoring from `HEAD`.
///   Files that were newly added in index (not present in `HEAD`) are unstaged and moved to Trash
///   when `include_untracked == true` (or when it is a single explicit file discard).
pub fn discard_files(
    repo_path: &Path,
    files: &[DiscardTargetFile],
    reset_staged: bool,
    include_untracked: bool,
) -> Result<(), String> {
    if files.is_empty() {
        return Ok(());
    }

    let mut untracked_to_trash: Vec<String> = Vec::new();
    let mut tracked_paths: Vec<String> = Vec::new();
    let mut staged_paths: Vec<String> = Vec::new();

    for f in files {
        if f.is_untracked {
            if include_untracked {
                untracked_to_trash.push(f.rel_path.clone());
            }
            continue;
        }
        if reset_staged && f.is_staged {
            if let Some(old) = &f.old_path {
                staged_paths.push(old.clone());
            }
            staged_paths.push(f.rel_path.clone());
        }
        if let Some(old) = &f.old_path {
            tracked_paths.push(old.clone());
        }
        tracked_paths.push(f.rel_path.clone());
    }

    if !staged_paths.is_empty() {
        unstage_paths(repo_path, &staged_paths)?;
    }

    if !tracked_paths.is_empty() {
        // Restore each tracked path that exists in index (or HEAD after unstaging).
        // Paths that were newly added to index and didn't exist in HEAD are no longer tracked
        // after `unstage_paths`; handle them safely without failing the whole batch.
        let mut restorable: Vec<&str> = Vec::new();
        let mut newly_untracked: Vec<String> = Vec::new();
        for p in &tracked_paths {
            let exists_in_index = run_git_write(repo_path, &["ls-files", "--error-unmatch", "--", p])
                .map(|o| o.status.success())
                .unwrap_or(false);
            if exists_in_index {
                restorable.push(p.as_str());
            } else if reset_staged && include_untracked {
                newly_untracked.push(p.clone());
            }
        }
        if !restorable.is_empty() {
            let mut args: Vec<&str> = Vec::with_capacity(restorable.len() + 2);
            args.extend_from_slice(&["checkout", "--"]);
            args.extend(restorable);
            let out = run_git_write(repo_path, &args)
                .map_err(|e| format!("git checkout failed: {e}"))?;
            if !out.status.success() {
                return Err(format_git_error("git checkout", &out.stderr, &out.stdout));
            }
        }
        untracked_to_trash.extend(newly_untracked);
    }

    for rel in untracked_to_trash {
        move_to_trash(&repo_path.join(&rel))?;
    }

    Ok(())
}

/// Build a valid unified diff patch targeting a whole `RawHunk` (`selected == None`) or a
/// subset of changed line indices (`selected == Some(...)`).
///
/// - `reverse == false`: forward patch (e.g. `git apply --cached` to stage selected lines).
///   Unselected deletions become context lines; unselected additions are omitted.
/// - `reverse == true`: reverse patch (e.g. `git apply -R` to discard or `git apply --cached -R`
///   to unstage selected lines). Unselected additions become context lines; unselected deletions
///   are omitted so the patch matches the current post-image byte-for-byte.
pub fn build_partial_patch(
    rel_path: &str,
    hunk: &RawHunk,
    selected: Option<&HashSet<usize>>,
    reverse: bool,
) -> Option<String> {
    let mut body_lines: Vec<String> = Vec::with_capacity(hunk.lines.len() + 2);
    let mut old_count = 0usize;
    let mut new_count = 0usize;
    let mut has_change = false;

    for (idx, line) in hunk.lines.iter().enumerate() {
        let is_selected = selected.map(|s| s.contains(&idx)).unwrap_or(true);
        let emit_prefix: Option<char> = match line.kind {
            LineKind::Context => {
                old_count += 1;
                new_count += 1;
                Some(' ')
            }
            LineKind::Deleted => {
                if is_selected {
                    has_change = true;
                    old_count += 1;
                    Some('-')
                } else if !reverse {
                    // Forward apply: unselected deletion stays present in both old and new.
                    old_count += 1;
                    new_count += 1;
                    Some(' ')
                } else {
                    // Reverse apply: unselected deletion is absent from current post-image -> omit.
                    None
                }
            }
            LineKind::Added => {
                if is_selected {
                    has_change = true;
                    new_count += 1;
                    Some('+')
                } else if reverse {
                    // Reverse apply: unselected addition is present in current post-image -> context.
                    old_count += 1;
                    new_count += 1;
                    Some(' ')
                } else {
                    // Forward apply: unselected addition is not yet in index -> omit.
                    None
                }
            }
        };

        if let Some(prefix) = emit_prefix {
            let mut s = String::with_capacity(line.content.len() + 2);
            s.push(prefix);
            s.push_str(&line.content);
            s.push('\n');
            body_lines.push(s);
            if line.no_newline {
                body_lines.push("\\ No newline at end of file\n".to_string());
            }
        }
    }

    if !has_change {
        return None;
    }

    let old_start = if old_count == 0 {
        hunk.old_start
    } else {
        hunk.old_start.max(1)
    };
    let new_start = if new_count == 0 {
        hunk.new_start
    } else {
        hunk.new_start.max(1)
    };

    let mut patch = String::with_capacity(256 + body_lines.len() * 48);
    patch.push_str(&format!("diff --git a/{rel_path} b/{rel_path}\n"));
    patch.push_str(&format!("--- a/{rel_path}\n"));
    patch.push_str(&format!("+++ b/{rel_path}\n"));
    patch.push_str(&format!(
        "@@ -{old_start},{old_count} +{new_start},{new_count} @@\n"
    ));
    for l in body_lines {
        patch.push_str(&l);
    }
    Some(patch)
}

fn run_git_apply_patch(repo_path: &Path, args: &[&str], patch: &str) -> Result<(), String> {
    let mut child = Command::new("git")
        .env("LC_ALL", "C")
        .arg("-C")
        .arg(repo_path)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("git apply failed to start: {e}"))?;

    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(patch.as_bytes())
            .map_err(|e| format!("failed to write patch to git apply: {e}"))?;
    }
    let out = child
        .wait_with_output()
        .map_err(|e| format!("git apply failed: {e}"))?;
    if out.status.success() {
        Ok(())
    } else {
        Err(format_git_error("git apply", &out.stderr, &out.stdout))
    }
}

/// Stage a whole hunk (`selected == None`) or selected lines within a hunk into the Git index.
pub fn stage_hunk_or_lines(
    repo_path: &Path,
    rel_path: &str,
    hunk: &RawHunk,
    selected: Option<&HashSet<usize>>,
) -> Result<(), String> {
    let patch = build_partial_patch(rel_path, hunk, selected, false)
        .ok_or_else(|| "No changed lines selected".to_string())?;
    run_git_apply_patch(
        repo_path,
        &["apply", "--cached", "--recount", "--unidiff-zero", "-"],
        &patch,
    )
}

/// Unstage a whole hunk (`selected == None`) or selected lines from the Git index.
pub fn unstage_hunk_or_lines(
    repo_path: &Path,
    rel_path: &str,
    hunk: &RawHunk,
    selected: Option<&HashSet<usize>>,
) -> Result<(), String> {
    let patch = build_partial_patch(rel_path, hunk, selected, true)
        .ok_or_else(|| "No changed lines selected".to_string())?;
    run_git_apply_patch(
        repo_path,
        &["apply", "--cached", "-R", "--recount", "--unidiff-zero", "-"],
        &patch,
    )
}

/// Discard a whole unstaged hunk (`selected == None`) or selected unstaged lines in the working tree.
pub fn discard_hunk_or_lines(
    repo_path: &Path,
    rel_path: &str,
    hunk: &RawHunk,
    selected: Option<&HashSet<usize>>,
) -> Result<(), String> {
    let patch = build_partial_patch(rel_path, hunk, selected, true)
        .ok_or_else(|| "No changed lines selected".to_string())?;
    run_git_apply_patch(
        repo_path,
        &["apply", "-R", "--recount", "--unidiff-zero", "-"],
        &patch,
    )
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

    #[test]
    fn partial_line_and_hunk_stage_unstage_discard_round_trip() {
        let dir = make_temp_repo("partial-patch");
        let file_path = dir.join("app.py");
        fs::write(&file_path, "a = 1\nb = 2\nc = 3\nd = 4\ne = 5\n").unwrap();
        stage_repo(&dir).unwrap();
        assert!(run_git_write(&dir, &["commit", "-m", "init"]).unwrap().status.success());

        // Modify b -> b2, add x & debug lines
        fs::write(
            &file_path,
            "a = 1\nb = 20\nx = 99\nprint('DEBUG')\nc = 3\nd = 4\ne = 5\n",
        )
        .unwrap();

        let repo = inspect_repo("r".into(), "w".into(), dir.clone());
        let diff = load_file_diff(&repo.files[0], DiffScope::Unstaged, 3, false);
        assert_eq!(diff.hunks.len(), 1);
        let hunk = &diff.hunks[0];

        // 1. Discard ONLY the `print('DEBUG')` added line
        let debug_idx = hunk
            .lines
            .iter()
            .position(|l| l.kind == LineKind::Added && l.content.contains("DEBUG"))
            .expect("should find DEBUG line");
        let sel: HashSet<usize> = [debug_idx].into_iter().collect();
        discard_hunk_or_lines(&dir, "app.py", hunk, Some(&sel)).unwrap();

        let after_discard = fs::read_to_string(&file_path).unwrap();
        assert!(!after_discard.contains("DEBUG"));
        assert!(after_discard.contains("b = 20"));
        assert!(after_discard.contains("x = 99"));

        // 2. Stage ONLY `b = 2` -> `b = 20` (keep `x = 99` unstaged)
        let repo = inspect_repo("r".into(), "w".into(), dir.clone());
        let diff = load_file_diff(&repo.files[0], DiffScope::Unstaged, 3, false);
        let hunk = &diff.hunks[0];
        let mut stage_sel = HashSet::new();
        for (i, l) in hunk.lines.iter().enumerate() {
            if (l.kind == LineKind::Deleted && l.content == "b = 2")
                || (l.kind == LineKind::Added && l.content == "b = 20")
            {
                stage_sel.insert(i);
            }
        }
        stage_hunk_or_lines(&dir, "app.py", hunk, Some(&stage_sel)).unwrap();

        let repo = inspect_repo("r".into(), "w".into(), dir.clone());
        assert!(repo.files[0].is_staged);
        assert!(repo.files[0].is_unstaged);

        let staged_diff = load_file_diff(&repo.files[0], DiffScope::Staged, 3, false);
        assert_eq!(staged_diff.additions, 1);
        assert_eq!(staged_diff.deletions, 1);
        let unstaged_diff = load_file_diff(&repo.files[0], DiffScope::Unstaged, 3, false);
        assert_eq!(unstaged_diff.additions, 1);
        assert_eq!(unstaged_diff.deletions, 0);

        // 3. Unstage the staged hunk
        unstage_hunk_or_lines(&dir, "app.py", &staged_diff.hunks[0], None).unwrap();
        let repo = inspect_repo("r".into(), "w".into(), dir.clone());
        assert!(!repo.files[0].is_staged);
        assert!(repo.files[0].is_unstaged);

        // 4. Discard whole remaining hunk
        let unstaged_diff = load_file_diff(&repo.files[0], DiffScope::Unstaged, 3, false);
        discard_hunk_or_lines(&dir, "app.py", &unstaged_diff.hunks[0], None).unwrap();
        assert_eq!(
            fs::read_to_string(&file_path).unwrap(),
            "a = 1\nb = 2\nc = 3\nd = 4\ne = 5\n"
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn batch_folder_stage_unstage_and_discard_respects_untracked_flag() {
        let dir = make_temp_repo("batch-folder");
        fs::create_dir_all(dir.join("pkg")).unwrap();
        fs::write(dir.join("pkg/a.rs"), "fn a() {}\n").unwrap();
        fs::write(dir.join("pkg/b.rs"), "fn b() {}\n").unwrap();
        fs::write(dir.join("root.rs"), "fn root() {}\n").unwrap();
        stage_repo(&dir).unwrap();
        assert!(run_git_write(&dir, &["commit", "-m", "init"]).unwrap().status.success());

        // Modify pkg/a.rs, pkg/b.rs, root.rs and add untracked pkg/tmp.rs
        fs::write(dir.join("pkg/a.rs"), "fn a() { 1 }\n").unwrap();
        fs::write(dir.join("pkg/b.rs"), "fn b() { 2 }\n").unwrap();
        fs::write(dir.join("pkg/tmp.rs"), "// untracked\n").unwrap();
        fs::write(dir.join("root.rs"), "fn root() { 9 }\n").unwrap();

        // Stage only pkg/
        stage_paths(&dir, &["pkg/a.rs".into(), "pkg/b.rs".into()]).unwrap();
        let repo = inspect_repo("r".into(), "w".into(), dir.clone());
        assert!(repo.files.iter().find(|f| f.key.rel_path == "pkg/a.rs").unwrap().is_staged);
        assert!(!repo.files.iter().find(|f| f.key.rel_path == "root.rs").unwrap().is_staged);

        // Unstage pkg/
        unstage_paths(&dir, &["pkg/a.rs".into(), "pkg/b.rs".into()]).unwrap();

        // Discard pkg/ WITHOUT untracked -> tracked files restored, tmp.rs preserved, root.rs untouched
        let targets = vec![
            DiscardTargetFile {
                rel_path: "pkg/a.rs".into(),
                old_path: None,
                is_untracked: false,
                is_staged: false,
            },
            DiscardTargetFile {
                rel_path: "pkg/b.rs".into(),
                old_path: None,
                is_untracked: false,
                is_staged: false,
            },
            DiscardTargetFile {
                rel_path: "pkg/tmp.rs".into(),
                old_path: None,
                is_untracked: true,
                is_staged: false,
            },
        ];
        discard_files(&dir, &targets, false, false).unwrap();
        assert_eq!(fs::read_to_string(dir.join("pkg/a.rs")).unwrap(), "fn a() {}\n");
        assert_eq!(fs::read_to_string(dir.join("pkg/b.rs")).unwrap(), "fn b() {}\n");
        assert!(dir.join("pkg/tmp.rs").exists(), "untracked file should be preserved by default");
        assert_eq!(fs::read_to_string(dir.join("root.rs")).unwrap(), "fn root() { 9 }\n");

        let _ = fs::remove_dir_all(&dir);
    }
}
