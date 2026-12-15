use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::git::{run_git, split_rel_path};
use crate::model::{BranchRemoteInfo, ChangedFile, FileKey, FileStatus, WorktreeRepo};

const MAX_UNTRACKED_COUNT_BYTES: u64 = 2 * 1024 * 1024;

/// Inspect a single worktree repository: branch, status entries, and line stats.
pub fn inspect_repo(repo_name: String, worktree_name: String, path: PathBuf) -> WorktreeRepo {
    let status_out = match run_git(
        &path,
        &["status", "--porcelain=v2", "--branch", "-uall", "-z"],
    ) {
        Ok(out) if out.status.success() => out.stdout,
        Ok(out) => {
            let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
            return WorktreeRepo {
                repo_name,
                worktree_name,
                path,
                branch: "?".to_string(),
                remote: BranchRemoteInfo::default(),
                files: Vec::new(),
                error: Some(if err.is_empty() {
                    "git status failed".to_string()
                } else {
                    err
                }),
            };
        }
        Err(e) => {
            return WorktreeRepo {
                repo_name,
                worktree_name,
                path,
                branch: "?".to_string(),
                remote: BranchRemoteInfo::default(),
                files: Vec::new(),
                error: Some(e.to_string()),
            };
        }
    };

    let (branch, remote, mut files) = parse_porcelain_v2_z(&status_out, &repo_name, &path);

    // Fetch numstat for unstaged and staged diffs so each scope shows accurate +add -del badges.
    if !files.is_empty() {
        let unstaged_stats = read_numstat(&path, &["diff", "--numstat", "-z"]);
        let staged_stats = read_numstat(&path, &["diff", "--cached", "--numstat", "-z"]);
        let needs_head_stats = files.iter().any(|f| f.is_staged && f.is_unstaged);
        let head_stats = if needs_head_stats {
            read_numstat(&path, &["diff", "HEAD", "--numstat", "-z"])
        } else {
            HashMap::new()
        };

        for file in &mut files {
            if file.is_untracked {
                let lines = count_untracked_lines(&path.join(&file.key.rel_path));
                file.additions = lines;
                file.deletions = 0;
                file.head_additions = lines;
                file.head_deletions = 0;
            } else {
                let (ua, ud) = unstaged_stats
                    .get(&file.key.rel_path)
                    .copied()
                    .unwrap_or((0, 0));
                let (sa, sd) = staged_stats
                    .get(&file.key.rel_path)
                    .copied()
                    .unwrap_or((0, 0));
                file.additions = ua;
                file.deletions = ud;
                file.staged_additions = sa;
                file.staged_deletions = sd;
                if file.is_staged && file.is_unstaged {
                    let (ha, hd) = head_stats
                        .get(&file.key.rel_path)
                        .copied()
                        .unwrap_or((sa + ua, sd + ud));
                    file.head_additions = ha;
                    file.head_deletions = hd;
                } else if file.is_staged {
                    file.head_additions = sa;
                    file.head_deletions = sd;
                } else {
                    file.head_additions = ua;
                    file.head_deletions = ud;
                }
            }
        }
    }

    // Sort files by directory then filename for clean tree grouping.
    files.sort_by(|a, b| {
        a.dir
            .cmp(&b.dir)
            .then_with(|| a.file_name.cmp(&b.file_name))
    });

    WorktreeRepo {
        repo_name,
        worktree_name,
        path,
        branch,
        remote,
        files,
        error: None,
    }
}

/// Fetch remote tracking refs for `repo_path` in non-interactive read-only mode
/// (never modifies working tree or local branches, never hangs on credential prompts).
pub fn fetch_repo(repo_path: &Path) -> Result<(), String> {
    let out = Command::new("git")
        .env("LC_ALL", "C")
        .env("GIT_TERMINAL_PROMPT", "0")
        .arg("-C")
        .arg(repo_path)
        .args([
            "-c",
            "credential.interactive=never",
            "fetch",
            "--no-tags",
            "--quiet",
        ])
        .output()
        .map_err(|e| format!("git fetch failed: {e}"))?;

    if out.status.success() {
        Ok(())
    } else {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        Err(if err.is_empty() {
            "git fetch failed".to_string()
        } else {
            err
        })
    }
}

/// Parse `git status --porcelain=v2 --branch -uall -z` output.
pub fn parse_porcelain_v2_z(
    bytes: &[u8],
    repo_name: &str,
    repo_path: &Path,
) -> (String, BranchRemoteInfo, Vec<ChangedFile>) {
    let mut branch = "HEAD".to_string();
    let mut remote = BranchRemoteInfo::default();
    let mut files = Vec::new();
    let mut parts = bytes.split(|&b| b == 0);

    while let Some(rec) = parts.next() {
        if rec.is_empty() {
            continue;
        }
        let line = String::from_utf8_lossy(rec);
        if let Some(rest) = line.strip_prefix("# branch.head ") {
            branch = rest.trim().to_string();
        } else if let Some(rest) = line.strip_prefix("# branch.upstream ") {
            let up = rest.trim();
            if !up.is_empty() {
                remote.upstream = Some(up.to_string());
            }
        } else if let Some(rest) = line.strip_prefix("# branch.ab ") {
            for token in rest.split_whitespace() {
                if let Some(a) = token.strip_prefix('+') {
                    remote.ahead = a.parse::<usize>().unwrap_or(0);
                } else if let Some(b) = token.strip_prefix('-') {
                    remote.behind = b.parse::<usize>().unwrap_or(0);
                }
            }
        } else if let Some(rest) = line.strip_prefix("1 ") {
            // Format: 1 <XY> <sub> <mH> <mI> <mW> <hH> <hI> <path>
            let mut fields = rest.splitn(8, ' ');
            let Some(xy) = fields.next() else { continue };
            for _ in 0..6 {
                let _ = fields.next();
            }
            let Some(path_str) = fields.next() else {
                continue;
            };
            push_tracked_entry(&mut files, repo_name, repo_path, xy, path_str, None);
        } else if let Some(rest) = line.strip_prefix("2 ") {
            // Format: 2 <XY> <sub> <mH> <mI> <mW> <hH> <hI> <X><score> <path>\0<origPath>\0
            let mut fields = rest.splitn(9, ' ');
            let Some(xy) = fields.next() else { continue };
            for _ in 0..7 {
                let _ = fields.next();
            }
            let Some(path_str) = fields.next() else {
                continue;
            };
            let orig_path = parts.next().map(|b| String::from_utf8_lossy(b).to_string());
            push_tracked_entry(&mut files, repo_name, repo_path, xy, path_str, orig_path);
        } else if let Some(rest) = line.strip_prefix("u ") {
            // Unmerged entry: u <XY> <sub> <m1> <m2> <m3> <mW> <h1> <h2> <h3> <path>
            let mut fields = rest.splitn(10, ' ');
            let _xy = fields.next();
            for _ in 0..8 {
                let _ = fields.next();
            }
            let Some(path_str) = fields.next() else {
                continue;
            };
            let (dir, file_name) = split_rel_path(path_str);
            files.push(ChangedFile {
                key: FileKey::new(repo_name, path_str),
                repo_path: repo_path.to_path_buf(),
                dir,
                file_name,
                status: FileStatus::Unmerged,
                staged_status: Some(FileStatus::Unmerged),
                unstaged_status: Some(FileStatus::Unmerged),
                is_staged: true,
                is_unstaged: true,
                is_untracked: false,
                additions: 0,
                deletions: 0,
                staged_additions: 0,
                staged_deletions: 0,
                head_additions: 0,
                head_deletions: 0,
                old_path: None,
            });
        } else if let Some(path_str) = line.strip_prefix("? ") {
            let (dir, file_name) = split_rel_path(path_str);
            files.push(ChangedFile {
                key: FileKey::new(repo_name, path_str),
                repo_path: repo_path.to_path_buf(),
                dir,
                file_name,
                status: FileStatus::Untracked,
                staged_status: None,
                unstaged_status: Some(FileStatus::Untracked),
                is_staged: false,
                is_unstaged: false,
                is_untracked: true,
                additions: 0,
                deletions: 0,
                staged_additions: 0,
                staged_deletions: 0,
                head_additions: 0,
                head_deletions: 0,
                old_path: None,
            });
        }
    }

    (branch, remote, files)
}

fn push_tracked_entry(
    files: &mut Vec<ChangedFile>,
    repo_name: &str,
    repo_path: &Path,
    xy: &str,
    path_str: &str,
    old_path: Option<String>,
) {
    let mut chars = xy.chars();
    let x = chars.next().unwrap_or('.');
    let y = chars.next().unwrap_or('.');

    let is_staged = x != '.';
    let is_unstaged = y != '.';

    let status_from_char = |ch: char| -> Option<FileStatus> {
        match ch {
            '.' => None,
            'D' => Some(FileStatus::Deleted),
            'R' => Some(FileStatus::Renamed),
            'C' => Some(FileStatus::Copied),
            'A' => Some(FileStatus::Added),
            _ => Some(FileStatus::Modified),
        }
    };
    let staged_status = status_from_char(x);
    let unstaged_status = status_from_char(y);

    let status = match (x, y) {
        (_, 'D') | ('D', _) => FileStatus::Deleted,
        ('R', _) | (_, 'R') => FileStatus::Renamed,
        ('C', _) | (_, 'C') => FileStatus::Copied,
        ('A', _) => FileStatus::Added,
        _ => FileStatus::Modified,
    };

    let (dir, file_name) = split_rel_path(path_str);
    files.push(ChangedFile {
        key: FileKey::new(repo_name, path_str),
        repo_path: repo_path.to_path_buf(),
        dir,
        file_name,
        status,
        staged_status,
        unstaged_status,
        is_staged,
        is_unstaged,
        is_untracked: false,
        additions: 0,
        deletions: 0,
        staged_additions: 0,
        staged_deletions: 0,
        head_additions: 0,
        head_deletions: 0,
        old_path,
    });
}

fn read_numstat(repo_path: &Path, args: &[&str]) -> HashMap<String, (usize, usize)> {
    let mut map = HashMap::new();
    let Ok(out) = run_git(repo_path, args) else {
        return map;
    };
    if !out.status.success() {
        return map;
    }

    let mut parts = out.stdout.split(|&b| b == 0);
    while let Some(rec) = parts.next() {
        if rec.is_empty() {
            continue;
        }
        let s = String::from_utf8_lossy(rec);
        let mut fields = s.splitn(3, '\t');
        let Some(add_s) = fields.next() else { continue };
        let Some(del_s) = fields.next() else { continue };
        let Some(path_s) = fields.next() else { continue };

        let add = add_s.parse::<usize>().unwrap_or(0);
        let del = del_s.parse::<usize>().unwrap_or(0);

        if path_s.is_empty() {
            // Rename record in `-z`: `<add>\t<del>\t\0<old>\0<new>\0`
            let _old = parts.next();
            if let Some(new_b) = parts.next() {
                let new_p = String::from_utf8_lossy(new_b).to_string();
                map.insert(new_p, (add, del));
            }
        } else {
            map.insert(path_s.to_string(), (add, del));
        }
    }
    map
}

fn count_untracked_lines(full_path: &Path) -> usize {
    let Ok(meta) = fs::metadata(full_path) else {
        return 0;
    };
    if !meta.is_file() || meta.len() > MAX_UNTRACKED_COUNT_BYTES {
        return 0;
    }
    let Ok(bytes) = fs::read(full_path) else {
        return 0;
    };
    // Quick binary check on first 8KB
    let probe_len = bytes.len().min(8192);
    if bytes[..probe_len].contains(&0) {
        return 0;
    }
    if bytes.is_empty() {
        return 0;
    }
    let newlines = bytes.iter().filter(|&&b| b == b'\n').count();
    if bytes.last() == Some(&b'\n') {
        newlines
    } else {
        newlines + 1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_porcelain_v2_with_cjk_and_untracked() {
        let sample = concat!(
            "# branch.oid 1ed01003\0",
            "# branch.head P5056\0",
            "1 .M N... 100644 100644 100644 aaa bbb app/workitem/resource.go\0",
            "1 .D N... 100644 100644 000000 aaa bbb template/tasks_任务.yaml\0",
            "? app/workitem/resource_i18n.go\0"
        );
        let (branch, remote, files) =
            parse_porcelain_v2_z(sample.as_bytes(), "ones-project-api", Path::new("/tmp"));
        assert_eq!(branch, "P5056");
        assert!(remote.is_unpublished(&branch));
        assert!(!remote.has_diff());
        assert_eq!(files.len(), 3);
        assert_eq!(files[0].status, FileStatus::Modified);
        assert!(files[0].is_unstaged);
        assert_eq!(files[1].file_name, "tasks_任务.yaml");
        assert_eq!(files[1].status, FileStatus::Deleted);
        assert_eq!(files[2].status, FileStatus::Untracked);
        assert!(files[2].is_untracked);
    }

    #[test]
    fn parses_upstream_and_ahead_behind_counts() {
        let diverged = concat!(
            "# branch.oid 1ed01003\0",
            "# branch.head p5056\0",
            "# branch.upstream origin/p5056\0",
            "# branch.ab +2 -3\0"
        );
        let (branch, remote, files) =
            parse_porcelain_v2_z(diverged.as_bytes(), "ones-core-web", Path::new("/tmp"));
        assert_eq!(branch, "p5056");
        assert_eq!(remote.upstream.as_deref(), Some("origin/p5056"));
        assert_eq!(remote.ahead, 2);
        assert_eq!(remote.behind, 3);
        assert!(remote.has_diff());
        assert!(!remote.is_unpublished(&branch));
        assert!(files.is_empty());

        let detached = concat!("# branch.oid 1ed01003\0", "# branch.head (detached)\0");
        let (branch, remote, _) =
            parse_porcelain_v2_z(detached.as_bytes(), "ones-core-web", Path::new("/tmp"));
        assert!(!remote.is_unpublished(&branch));
        assert!(!remote.has_diff());
    }
}
