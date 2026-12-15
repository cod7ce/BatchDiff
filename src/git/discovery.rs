use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use rayon::prelude::*;

use crate::git::status::inspect_repo;
use crate::model::{
    BatchOrigin, CustomGroup, DiffScope, ScannedRepoCandidate, WorktreeBatch, WorktreeRepo,
};

/// Default t3 multi-repo worktree root: `~/.t3/worktrees`.
pub fn default_worktrees_root() -> Option<PathBuf> {
    std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".t3").join("worktrees"))
}

/// Candidate worktree entry before git status inspection.
#[derive(Debug, Clone)]
pub struct DiscoveredWorktree {
    pub batch_id: String,
    pub batch_display: String,
    pub repo_name: String,
    pub worktree_name: String,
    pub path: PathBuf,
}

/// Check if a directory looks like a git repository or linked worktree (`.git` file or dir).
pub fn is_git_worktree(path: &Path) -> bool {
    path.is_dir() && path.join(".git").exists()
}

/// Scan `<root>/<repo>/<worktree>` and group all valid git worktrees by normalized `<worktree>` name.
pub fn discover_batches_in_root(root: &Path) -> Vec<WorktreeBatch> {
    let Ok(repo_entries) = fs::read_dir(root) else {
        return Vec::new();
    };

    let mut discovered: Vec<DiscoveredWorktree> = Vec::new();

    for repo_entry in repo_entries.flatten() {
        let repo_dir = repo_entry.path();
        if !repo_dir.is_dir() {
            continue;
        }
        let repo_name = repo_entry.file_name().to_string_lossy().to_string();
        if repo_name.starts_with('.') {
            continue;
        }

        // Case 1: standard t3 layout `<root>/<repo>/<worktree>`
        if let Ok(wt_entries) = fs::read_dir(&repo_dir) {
            for wt_entry in wt_entries.flatten() {
                let wt_path = wt_entry.path();
                if !is_git_worktree(&wt_path) {
                    continue;
                }
                let wt_name = wt_entry.file_name().to_string_lossy().to_string();
                if wt_name.starts_with('.') {
                    continue;
                }
                let batch_id = wt_name.to_lowercase();
                discovered.push(DiscoveredWorktree {
                    batch_id,
                    batch_display: wt_name.clone(),
                    repo_name: repo_name.clone(),
                    worktree_name: wt_name,
                    path: wt_path,
                });
            }
        }
    }

    build_batches_from_candidates(discovered, root)
}

/// Build a single custom batch from explicit CLI paths (e.g. `batchdiff /path/a /path/b`).
pub fn build_custom_batch(paths: &[PathBuf]) -> Option<WorktreeBatch> {
    let valid: Vec<PathBuf> = paths
        .iter()
        .filter(|p| is_git_worktree(p))
        .cloned()
        .collect();
    if valid.is_empty() {
        return None;
    }

    let repos: Vec<WorktreeRepo> = valid
        .par_iter()
        .map(|path| {
            let wt_name = path
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_else(|| "worktree".to_string());
            let repo_name = path
                .parent()
                .and_then(|p| p.file_name())
                .map(|s| s.to_string_lossy().to_string())
                .filter(|parent| parent != "worktrees" && !parent.is_empty())
                .unwrap_or_else(|| wt_name.clone());
            inspect_repo(repo_name, wt_name, path.clone())
        })
        .collect();

    let mut repos = repos;
    sort_repos(&mut repos);

    Some(WorktreeBatch {
        id: "custom".to_string(),
        display_name: format!("Custom ({})", repos.len()),
        source_label: format!("{} custom worktrees", repos.len()),
        origin: BatchOrigin::CliPaths,
        repos,
    })
}

/// Build a live `WorktreeBatch` from a saved `CustomGroup`.
pub fn build_group_batch(group: &CustomGroup) -> WorktreeBatch {
    let valid: Vec<PathBuf> = group
        .repo_paths
        .iter()
        .filter(|p| is_git_worktree(p))
        .cloned()
        .collect();

    let mut repos: Vec<WorktreeRepo> = valid
        .par_iter()
        .map(|path| {
            let display = friendly_repo_label(path);
            let wt_name = path
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_else(|| display.clone());
            inspect_repo(display, wt_name, path.clone())
        })
        .collect();
    sort_repos(&mut repos);

    let source_label = match &group.base_dir {
        Some(dir) if !dir.is_empty() => format!("Group · {} ({})", group.name, shorten_home(Path::new(dir))),
        _ => format!("Group · {} ({} repos)", group.name, repos.len()),
    };

    WorktreeBatch {
        id: format!("group:{}", group.id),
        display_name: group.name.clone(),
        source_label,
        origin: BatchOrigin::CustomGroup {
            group_id: group.id.clone(),
        },
        repos,
    }
}

/// Scan a user-selected directory (depth 0..=2) to discover all Git repositories / worktrees inside.
pub fn scan_git_repos_in_dir(dir: &Path) -> Vec<ScannedRepoCandidate> {
    if !dir.is_dir() {
        return Vec::new();
    }

    let mut found_paths: Vec<PathBuf> = Vec::new();
    if is_git_worktree(dir) {
        found_paths.push(dir.to_path_buf());
    } else if let Ok(level1) = fs::read_dir(dir) {
        for entry in level1.flatten() {
            let p1 = entry.path();
            let name1 = entry.file_name().to_string_lossy().to_string();
            if !p1.is_dir() || is_skip_scan_dir(&name1) {
                continue;
            }
            if is_git_worktree(&p1) {
                found_paths.push(p1);
            } else if let Ok(level2) = fs::read_dir(&p1) {
                for sub in level2.flatten() {
                    let p2 = sub.path();
                    let name2 = sub.file_name().to_string_lossy().to_string();
                    if !p2.is_dir() || is_skip_scan_dir(&name2) {
                        continue;
                    }
                    if is_git_worktree(&p2) {
                        found_paths.push(p2);
                    }
                }
            }
        }
    }

    let mut candidates: Vec<ScannedRepoCandidate> = found_paths
        .par_iter()
        .map(|path| {
            let label = friendly_repo_label_under(path, dir);
            let wt_name = path
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_else(|| label.clone());
            let inspected = inspect_repo(label.clone(), wt_name, path.clone());
            ScannedRepoCandidate {
                display_name: label,
                branch: inspected.branch,
                path: path.clone(),
                dirty_count: inspected.files.len(),
            }
        })
        .collect();

    candidates.sort_by(|a, b| {
        b.dirty_count
            .cmp(&a.dirty_count)
            .then_with(|| a.display_name.cmp(&b.display_name))
    });
    candidates
}

fn is_skip_scan_dir(name: &str) -> bool {
    name.starts_with('.')
        || matches!(
            name,
            "node_modules" | "target" | "dist" | "build" | "vendor" | "__pycache__"
        )
}

fn friendly_repo_label(path: &Path) -> String {
    let leaf = path
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| path.display().to_string());
    // If inside `~/.t3/worktrees/<repo>/<wt>`, prefer `<repo>/<wt>` or `<repo>` so repos stay distinct
    if let Some(parent) = path.parent()
        && let Some(grand) = parent.parent()
        && grand.file_name().is_some_and(|g| g == "worktrees")
        && let Some(repo) = parent.file_name().map(|s| s.to_string_lossy().to_string())
    {
        return format!("{repo}/{leaf}");
    }
    leaf
}

fn friendly_repo_label_under(path: &Path, base: &Path) -> String {
    if let Ok(rel) = path.strip_prefix(base) {
        let s = rel.to_string_lossy().to_string();
        if !s.is_empty() {
            return s;
        }
    }
    friendly_repo_label(path)
}

pub fn shorten_home(path: &Path) -> String {
    if let Some(home) = std::env::var_os("HOME").map(PathBuf::from)
        && let Ok(rel) = path.strip_prefix(&home)
    {
        return format!("~/{}", rel.display());
    }
    path.display().to_string()
}

fn build_batches_from_candidates(
    candidates: Vec<DiscoveredWorktree>,
    root: &Path,
) -> Vec<WorktreeBatch> {
    if candidates.is_empty() {
        return Vec::new();
    }

    // Inspect all worktrees concurrently via rayon for snappy startup.
    let inspected: Vec<(DiscoveredWorktree, WorktreeRepo)> = candidates
        .into_par_iter()
        .map(|cand| {
            let repo = inspect_repo(
                cand.repo_name.clone(),
                cand.worktree_name.clone(),
                cand.path.clone(),
            );
            (cand, repo)
        })
        .collect();

    let mut grouped: BTreeMap<String, (String, Vec<WorktreeRepo>)> = BTreeMap::new();
    for (cand, repo) in inspected {
        let entry = grouped
            .entry(cand.batch_id)
            .or_insert_with(|| (cand.batch_display, Vec::new()));
        entry.1.push(repo);
    }

    let root_display = shorten_home(root);

    let mut batches: Vec<WorktreeBatch> = grouped
        .into_iter()
        .map(|(id, (display_name, mut repos))| {
            sort_repos(&mut repos);
            let source_label = format!("{root_display}/*/{display_name}");
            WorktreeBatch {
                id,
                display_name,
                source_label,
                origin: BatchOrigin::AutoIteration,
                repos,
            }
        })
        .collect();

    // Sort batches so the most relevant multi-repo / dirty iterations appear first.
    batches.sort_by(|a, b| {
        let a_dirty_repos = a.dirty_repo_count(DiffScope::Unstaged);
        let b_dirty_repos = b.dirty_repo_count(DiffScope::Unstaged);
        let a_multi = a.total_repo_count() > 1;
        let b_multi = b.total_repo_count() > 1;

        b_dirty_repos
            .cmp(&a_dirty_repos)
            .then_with(|| b_multi.cmp(&a_multi))
            .then_with(|| b.total_repo_count().cmp(&a.total_repo_count()))
            .then_with(|| b.file_count(DiffScope::All).cmp(&a.file_count(DiffScope::All)))
            .then_with(|| a.id.cmp(&b.id))
    });

    batches
}

/// Re-inspect all repos in an existing batch concurrently (used on manual refresh or FSEvents).
pub fn refresh_batch(batch: &WorktreeBatch) -> WorktreeBatch {
    let mut repos: Vec<WorktreeRepo> = batch
        .repos
        .par_iter()
        .map(|r| inspect_repo(r.repo_name.clone(), r.worktree_name.clone(), r.path.clone()))
        .collect();
    sort_repos(&mut repos);

    WorktreeBatch {
        id: batch.id.clone(),
        display_name: batch.display_name.clone(),
        source_label: batch.source_label.clone(),
        origin: batch.origin.clone(),
        repos,
    }
}

fn sort_repos(repos: &mut [WorktreeRepo]) {
    repos.sort_by(|a, b| {
        b.files
            .len()
            .cmp(&a.files.len())
            .then_with(|| a.repo_name.cmp(&b.repo_name))
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ignores_non_git_directories() {
        let tmp = std::env::temp_dir().join(format!(
            "batchdiff-test-{}",
            chrono::Utc::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        let _ = fs::create_dir_all(tmp.join("P5056-diffs"));
        let _ = fs::write(tmp.join("P5056-diffs").join("a.diff"), "hello");
        assert!(!is_git_worktree(&tmp.join("P5056-diffs")));
        let batches = discover_batches_in_root(&tmp);
        assert!(batches.is_empty());
        let _ = fs::remove_dir_all(&tmp);
    }
}
