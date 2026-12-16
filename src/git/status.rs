use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::git::{run_git, split_rel_path};
use crate::model::{
    BranchRemoteInfo, ChangedFile, CommitEntry, FileKey, FileStatus, WorktreeRepo,
};

const MAX_UNTRACKED_COUNT_BYTES: u64 = 2 * 1024 * 1024;
const MAX_UNPUSHED_COMMITS: usize = 50;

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
                committed_base_label: None,
                commits: Vec::new(),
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
                committed_base_label: None,
                commits: Vec::new(),
                files: Vec::new(),
                error: Some(e.to_string()),
            };
        }
    };

    let (branch, mut remote, mut files) = parse_porcelain_v2_z(&status_out, &repo_name, &path);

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

    // Inspect committed-but-unpushed changes (`@{u}..HEAD` or `merge-base(origin/default, HEAD)..HEAD`).
    let (committed_base_label, commits) =
        inspect_unpushed_commits(&path, &repo_name, &branch, &mut remote, &mut files);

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
        committed_base_label,
        commits,
        files,
        error: None,
    }
}

fn resolve_committed_base(
    repo_path: &Path,
    branch: &str,
    remote: &BranchRemoteInfo,
) -> Option<(String, String)> {
    if let Some(ref upstream) = remote.upstream {
        if remote.ahead > 0 {
            return Some((upstream.clone(), upstream.clone()));
        }
        return None;
    }

    if !remote.is_unpublished(branch) {
        return None;
    }

    let default_ref = detect_default_remote_ref(repo_path)?;
    let mb_out = run_git(repo_path, &["merge-base", &default_ref, "HEAD"]).ok()?;
    if !mb_out.status.success() {
        return None;
    }
    let base_sha = String::from_utf8_lossy(&mb_out.stdout).trim().to_string();
    if base_sha.is_empty() {
        return None;
    }

    let range = format!("{base_sha}..HEAD");
    let cnt_out = run_git(repo_path, &["rev-list", "--count", "--max-count=1", &range]).ok()?;
    let cnt = String::from_utf8_lossy(&cnt_out.stdout)
        .trim()
        .parse::<usize>()
        .unwrap_or(0);
    if cnt == 0 {
        return None;
    }

    Some((base_sha, format!("{default_ref} (base)")))
}

fn detect_default_remote_ref(repo_path: &Path) -> Option<String> {
    if let Ok(out) = run_git(repo_path, &["symbolic-ref", "--short", "refs/remotes/origin/HEAD"])
        && out.status.success()
    {
        let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if !s.is_empty() {
            return Some(s);
        }
    }
    for candidate in ["origin/main", "origin/master"] {
        if let Ok(out) = run_git(repo_path, &["rev-parse", "--verify", "--quiet", candidate])
            && out.status.success()
        {
            return Some(candidate.to_string());
        }
    }
    None
}

fn inspect_unpushed_commits(
    repo_path: &Path,
    repo_name: &str,
    branch: &str,
    remote: &mut BranchRemoteInfo,
    files: &mut Vec<ChangedFile>,
) -> (Option<String>, Vec<CommitEntry>) {
    let Some((base_ref, base_label)) = resolve_committed_base(repo_path, branch, remote) else {
        return (None, Vec::new());
    };

    let range = format!("{base_ref}..HEAD");
    let commits = load_commit_entries(repo_path, repo_name, &base_ref, &range);
    if remote.upstream.is_none() && !commits.is_empty() {
        remote.ahead = commits.len();
    }

    // Load merged `base_ref..HEAD` file statuses and numstats
    let committed_entries = read_name_status(
        repo_path,
        &["diff", "--name-status", "-M", "-z", &range],
    );
    let committed_stats = read_numstat(repo_path, &["diff", "--numstat", "-M", "-z", &range]);

    let mut index_by_path: HashMap<String, usize> = files
        .iter()
        .enumerate()
        .map(|(ix, f)| (f.key.rel_path.clone(), ix))
        .collect();

    for (rel_path, status, old_path) in committed_entries {
        let (ca, cd) = committed_stats.get(&rel_path).copied().unwrap_or((0, 0));
        if let Some(&ix) = index_by_path.get(&rel_path) {
            let f = &mut files[ix];
            f.is_committed = true;
            f.committed_status = Some(status);
            f.committed_additions = ca;
            f.committed_deletions = cd;
            if f.old_path.is_none() {
                f.old_path = old_path;
            }
            f.diff_base = Some(base_ref.clone());
        } else {
            let (dir, file_name) = split_rel_path(&rel_path);
            let ix = files.len();
            files.push(ChangedFile {
                key: FileKey::new(repo_name, &rel_path),
                repo_path: repo_path.to_path_buf(),
                dir,
                file_name,
                status,
                staged_status: None,
                unstaged_status: None,
                committed_status: Some(status),
                is_staged: false,
                is_unstaged: false,
                is_untracked: false,
                is_committed: true,
                additions: 0,
                deletions: 0,
                staged_additions: 0,
                staged_deletions: 0,
                committed_additions: ca,
                committed_deletions: cd,
                head_additions: ca,
                head_deletions: cd,
                old_path,
                diff_base: Some(base_ref.clone()),
                commit_hash: None,
            });
            index_by_path.insert(rel_path, ix);
        }
    }

    // Update `head_additions` / `head_deletions` & `diff_base` for DiffScope::All (`base -> Working Tree`)
    let all_stats = read_numstat(repo_path, &["diff", &base_ref, "--numstat", "-M", "-z"]);
    for file in files.iter_mut() {
        file.diff_base = Some(base_ref.clone());
        if !file.is_untracked {
            if let Some(&(aa, ad)) = all_stats.get(&file.key.rel_path) {
                file.head_additions = aa;
                file.head_deletions = ad;
            } else if file.is_committed && !file.is_staged && !file.is_unstaged {
                file.head_additions = file.committed_additions;
                file.head_deletions = file.committed_deletions;
            }
        }
    }

    (Some(base_label), commits)
}

fn load_commit_entries(
    repo_path: &Path,
    repo_name: &str,
    base_ref: &str,
    range: &str,
) -> Vec<CommitEntry> {
    let max_arg = format!("--max-count={MAX_UNPUSHED_COMMITS}");
    let Ok(out) = run_git(
        repo_path,
        &[
            "log",
            &max_arg,
            "--format=%H%x1f%h%x1f%s%x1f%an%x1f%ar",
            range,
        ],
    ) else {
        return Vec::new();
    };
    if !out.status.success() {
        return Vec::new();
    }

    let text = String::from_utf8_lossy(&out.stdout);
    let mut commits = Vec::new();
    for line in text.lines() {
        if line.trim().is_empty() {
            continue;
        }
        let mut fields = line.split('\x1f');
        let Some(hash) = fields.next().map(str::to_string) else {
            continue;
        };
        let Some(short_hash) = fields.next().map(str::to_string) else {
            continue;
        };
        let subject = fields.next().unwrap_or("").to_string();
        let author = fields.next().unwrap_or("").to_string();
        let relative_time = fields.next().unwrap_or("").to_string();

        let entries = read_name_status(
            repo_path,
            &["diff-tree", "--no-commit-id", "-r", "--root", "-M", "--name-status", "-z", &hash],
        );
        let stats = read_numstat(
            repo_path,
            &["diff-tree", "--no-commit-id", "-r", "--root", "-M", "--numstat", "-z", &hash],
        );

        let mut c_files: Vec<ChangedFile> = entries
            .into_iter()
            .map(|(rel_path, status, old_path)| {
                let (add, del) = stats.get(&rel_path).copied().unwrap_or((0, 0));
                let (dir, file_name) = split_rel_path(&rel_path);
                ChangedFile {
                    key: FileKey::new(repo_name, &rel_path),
                    repo_path: repo_path.to_path_buf(),
                    dir,
                    file_name,
                    status,
                    staged_status: None,
                    unstaged_status: None,
                    committed_status: Some(status),
                    is_staged: false,
                    is_unstaged: false,
                    is_untracked: false,
                    is_committed: true,
                    additions: 0,
                    deletions: 0,
                    staged_additions: 0,
                    staged_deletions: 0,
                    committed_additions: add,
                    committed_deletions: del,
                    head_additions: add,
                    head_deletions: del,
                    old_path,
                    diff_base: Some(base_ref.to_string()),
                    commit_hash: Some(hash.clone()),
                }
            })
            .collect();

        c_files.sort_by(|a, b| {
            a.dir
                .cmp(&b.dir)
                .then_with(|| a.file_name.cmp(&b.file_name))
        });

        commits.push(CommitEntry {
            hash,
            short_hash,
            subject,
            author,
            relative_time,
            files: c_files,
        });
    }
    commits
}

fn read_name_status(repo_path: &Path, args: &[&str]) -> Vec<(String, FileStatus, Option<String>)> {
    let mut out_entries = Vec::new();
    let Ok(out) = run_git(repo_path, args) else {
        return out_entries;
    };
    if !out.status.success() {
        return out_entries;
    }

    let mut parts = out.stdout.split(|&b| b == 0);
    while let Some(code_b) = parts.next() {
        if code_b.is_empty() {
            continue;
        }
        let code = String::from_utf8_lossy(code_b);
        let first = code.chars().next().unwrap_or('M');
        match first {
            'R' | 'C' => {
                let Some(old_b) = parts.next() else { break };
                let Some(new_b) = parts.next() else { break };
                let old_p = String::from_utf8_lossy(old_b).to_string();
                let new_p = String::from_utf8_lossy(new_b).to_string();
                let st = if first == 'R' {
                    FileStatus::Renamed
                } else {
                    FileStatus::Copied
                };
                out_entries.push((new_p, st, Some(old_p)));
            }
            _ => {
                let Some(path_b) = parts.next() else { break };
                let p = String::from_utf8_lossy(path_b).to_string();
                let st = match first {
                    'A' => FileStatus::Added,
                    'D' => FileStatus::Deleted,
                    'U' => FileStatus::Unmerged,
                    _ => FileStatus::Modified,
                };
                out_entries.push((p, st, None));
            }
        }
    }
    out_entries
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
                committed_status: None,
                is_staged: true,
                is_unstaged: true,
                is_untracked: false,
                is_committed: false,
                additions: 0,
                deletions: 0,
                staged_additions: 0,
                staged_deletions: 0,
                committed_additions: 0,
                committed_deletions: 0,
                head_additions: 0,
                head_deletions: 0,
                old_path: None,
                diff_base: None,
                commit_hash: None,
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
                committed_status: None,
                is_staged: false,
                is_unstaged: false,
                is_untracked: true,
                is_committed: false,
                additions: 0,
                deletions: 0,
                staged_additions: 0,
                staged_deletions: 0,
                committed_additions: 0,
                committed_deletions: 0,
                head_additions: 0,
                head_deletions: 0,
                old_path: None,
                diff_base: None,
                commit_hash: None,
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
        committed_status: None,
        is_staged,
        is_unstaged,
        is_untracked: false,
        is_committed: false,
        additions: 0,
        deletions: 0,
        staged_additions: 0,
        staged_deletions: 0,
        committed_additions: 0,
        committed_deletions: 0,
        head_additions: 0,
        head_deletions: 0,
        old_path,
        diff_base: None,
        commit_hash: None,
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

    #[test]
    fn inspects_unpushed_commits_and_full_all_scope_diffs() {
        use crate::git::diff::load_file_diff;
        use crate::model::DiffScope;

        let root = std::env::temp_dir().join(format!(
            "batchdiff-unpushed-test-{}",
            chrono::Utc::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        let bare = root.join("origin.git");
        let work = root.join("ppm");
        fs::create_dir_all(&bare).unwrap();
        fs::create_dir_all(&work).unwrap();

        let run = |dir: &Path, args: &[&str]| {
            let out = Command::new("git")
                .arg("-C")
                .arg(dir)
                .args(args)
                .output()
                .unwrap();
            assert!(
                out.status.success(),
                "git {:?} failed: {}",
                args,
                String::from_utf8_lossy(&out.stderr)
            );
        };

        run(&bare, &["init", "--bare"]);
        run(&work, &["init", "-b", "master"]);
        run(&work, &["config", "user.email", "test@example.com"]);
        run(&work, &["config", "user.name", "Tester"]);
        fs::write(work.join("base.go"), "package main\nfunc a() {}\n").unwrap();
        run(&work, &["add", "."]);
        run(&work, &["commit", "-m", "initial"]);
        run(&work, &["remote", "add", "origin", bare.to_str().unwrap()]);
        run(&work, &["push", "-u", "origin", "master"]);

        // Commit 1 (unpushed): modifies base.go and adds sync.go
        fs::write(work.join("base.go"), "package main\nfunc a() { println(1) }\n").unwrap();
        fs::write(work.join("sync.go"), "package main\nfunc sync() {}\n").unwrap();
        run(&work, &["add", "."]);
        run(&work, &["commit", "-m", "feat: add sync"]);

        // Commit 2 (unpushed): adds extra.go
        fs::write(work.join("extra.go"), "package main\nfunc extra() {}\n").unwrap();
        run(&work, &["add", "."]);
        run(&work, &["commit", "-m", "feat: add extra"]);

        // Working tree unstaged change on a third file
        fs::write(work.join("wip.go"), "package main\nfunc wip() {}\n").unwrap();

        let repo = inspect_repo("ppm".into(), "ppm".into(), work.clone());
        assert_eq!(repo.remote.ahead, 2);
        assert_eq!(repo.commits.len(), 2);
        assert_eq!(repo.commits[0].subject, "feat: add extra");
        assert_eq!(repo.commits[1].subject, "feat: add sync");
        assert_eq!(repo.commits[1].files.len(), 2);
        assert_eq!(repo.files_in_scope(DiffScope::Committed), 3);
        assert_eq!(repo.files_in_scope(DiffScope::Unstaged), 1);
        assert_eq!(repo.files_in_scope(DiffScope::All), 4);

        // Single-commit diff loads via commit_hash
        let sync_in_c1 = repo.commits[1]
            .files
            .iter()
            .find(|f| f.key.rel_path == "sync.go")
            .unwrap();
        let c1_diff = load_file_diff(sync_in_c1, DiffScope::Committed, 3, false);
        assert!(!c1_diff.hunks.is_empty());

        // Merged Committed diff loads base..HEAD
        let sync_merged = repo
            .files
            .iter()
            .find(|f| f.key.rel_path == "sync.go")
            .unwrap();
        let merged_diff = load_file_diff(sync_merged, DiffScope::Committed, 3, false);
        assert!(!merged_diff.hunks.is_empty());

        // Full All scope diff loads base..WorkingTree even for committed-only files
        let all_diff = load_file_diff(sync_merged, DiffScope::All, 3, false);
        assert!(!all_diff.hunks.is_empty());

        let _ = fs::remove_dir_all(&root);
    }
}
