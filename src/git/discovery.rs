use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use rayon::prelude::*;

use crate::git::status::inspect_repo;
use crate::model::{
    AutoMatchRule, BatchOrigin, CustomGroup, DiffScope, ScannedRepoCandidate, WorktreeBatch,
    WorktreeRepo,
};

/// Candidate worktree entry before git status inspection.
#[derive(Debug, Clone)]
pub struct DiscoveredWorktree {
    pub batch_id: String,
    pub batch_display: String,
    pub repo_name: String,
    pub worktree_name: String,
    pub source_label: String,
    pub path: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TemplateSegment {
    Literal(String),
    Repo,
    Iteration,
    Wildcard,
}

#[derive(Debug, Clone)]
pub struct ParsedRuleTemplate {
    pub base_dir: PathBuf,
    pub segments: Vec<TemplateSegment>,
    pub has_repo: bool,
    pub has_iteration: bool,
    pub has_wildcard: bool,
}

/// Fast, filesystem-only preview result for a single `AutoMatchRule` in Preferences.
#[derive(Debug, Clone, Default)]
pub struct RulePreviewResult {
    pub valid: bool,
    pub error: Option<String>,
    pub has_repo: bool,
    pub has_iteration: bool,
    pub has_wildcard: bool,
    pub batch_count: usize,
    pub repo_count: usize,
    pub samples: Vec<(String, String)>,
}

/// Expand leading `~` or `~/` to the user's `HOME` directory.
pub fn expand_tilde(raw: &str) -> PathBuf {
    let trimmed = raw.trim();
    if trimmed == "~" {
        if let Some(home) = std::env::var_os("HOME") {
            return PathBuf::from(home);
        }
    } else if let Some(rest) = trimmed.strip_prefix("~/")
        && let Some(home) = std::env::var_os("HOME")
    {
        return PathBuf::from(home).join(rest);
    }
    PathBuf::from(trimmed)
}

/// Parse and validate a path-variable auto-match template such as
/// `~/.t3/worktrees/{repo}/{iteration}` or `~/Workspace/*/{repo}`.
pub fn parse_rule_template(template: &str) -> Result<ParsedRuleTemplate, String> {
    let trimmed = template.trim();
    if trimmed.is_empty() {
        return Err("Template path cannot be empty".to_string());
    }

    let expanded = expand_tilde(trimmed);
    let normalized = expanded.to_string_lossy().replace('\\', "/");
    let is_abs = normalized.starts_with('/');

    let raw_parts: Vec<&str> = normalized
        .split('/')
        .filter(|s| !s.is_empty())
        .collect();
    if raw_parts.is_empty() {
        return Err("Template path must specify a base directory".to_string());
    }

    let mut base_parts: Vec<&str> = Vec::new();
    let mut segments: Vec<TemplateSegment> = Vec::new();
    let mut seen_dynamic = false;
    let mut has_repo = false;
    let mut has_iteration = false;
    let mut has_wildcard = false;

    for part in raw_parts {
        let seg = match part {
            "{repo}" => {
                if has_repo {
                    return Err("Duplicate `{repo}` variable in template".to_string());
                }
                has_repo = true;
                seen_dynamic = true;
                Some(TemplateSegment::Repo)
            }
            "{iteration}" => {
                if has_iteration {
                    return Err("Duplicate `{iteration}` variable in template".to_string());
                }
                has_iteration = true;
                seen_dynamic = true;
                Some(TemplateSegment::Iteration)
            }
            "*" => {
                has_wildcard = true;
                seen_dynamic = true;
                Some(TemplateSegment::Wildcard)
            }
            other if other.starts_with('{') && other.ends_with('}') => {
                return Err(format!(
                    "Unknown variable `{other}` (supported: {{repo}}, {{iteration}}, *)"
                ));
            }
            literal => {
                if seen_dynamic {
                    Some(TemplateSegment::Literal(literal.to_string()))
                } else {
                    base_parts.push(literal);
                    None
                }
            }
        };
        if let Some(s) = seg {
            segments.push(s);
        }
    }

    if base_parts.is_empty() {
        return Err("Template must start with a concrete directory (e.g. ~/Workspace)".to_string());
    }
    if segments.is_empty() {
        return Err("Include at least one variable such as {repo}, {iteration}, or *".to_string());
    }

    let mut base_dir = if is_abs {
        PathBuf::from("/")
    } else {
        PathBuf::new()
    };
    for p in base_parts {
        base_dir.push(p);
    }

    Ok(ParsedRuleTemplate {
        base_dir,
        segments,
        has_repo,
        has_iteration,
        has_wildcard,
    })
}

/// Match a simple case-insensitive glob pattern supporting `*` wildcards.
pub fn matches_exclude_pattern(value: &str, pattern: &str) -> bool {
    let pat = pattern.trim().to_ascii_lowercase();
    if pat.is_empty() {
        return false;
    }
    let val = value.to_ascii_lowercase();
    if !pat.contains('*') {
        return val == pat;
    }
    let parts: Vec<&str> = pat.split('*').collect();
    let mut pos = 0usize;
    let first_anchored = !pat.starts_with('*');
    let last_anchored = !pat.ends_with('*');

    for (idx, part) in parts.iter().enumerate() {
        if part.is_empty() {
            continue;
        }
        if idx == 0 && first_anchored {
            if !val.starts_with(part) {
                return false;
            }
            pos = part.len();
        } else if idx + 1 == parts.len() && last_anchored {
            if pos > val.len() || !val[pos..].ends_with(part) {
                return false;
            }
            pos = val.len();
        } else if let Some(found) = val[pos..].find(part) {
            pos += found + part.len();
        } else {
            return false;
        }
    }
    true
}

fn is_excluded(value: &str, excludes: &[String]) -> bool {
    excludes
        .iter()
        .any(|pat| matches_exclude_pattern(value, pat))
}

/// Parse comma-separated exclude input into a clean Vec of non-empty patterns.
pub fn parse_exclude_list(raw: &str) -> Vec<String> {
    raw.split([',', ';', '，', '\n'])
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

/// Fast local `.git/HEAD` reader (supports both normal repos and linked worktree `.git` files)
/// without spawning a `git` subprocess.
fn read_git_branch_fast(repo_path: &Path) -> Option<String> {
    let dot_git = repo_path.join(".git");
    let git_dir = if dot_git.is_dir() {
        dot_git
    } else if dot_git.is_file() {
        let content = fs::read_to_string(&dot_git).ok()?;
        let line = content.lines().next()?.trim();
        let rel = line.strip_prefix("gitdir:")?.trim();
        let p = PathBuf::from(rel);
        if p.is_absolute() {
            p
        } else {
            repo_path.join(p)
        }
    } else {
        return None;
    };

    let head = fs::read_to_string(git_dir.join("HEAD")).ok()?;
    let trimmed = head.trim();
    if let Some(branch) = trimmed.strip_prefix("ref: refs/heads/") {
        Some(branch.to_string())
    } else if trimmed.len() >= 7 {
        Some(trimmed[..7].to_string())
    } else {
        None
    }
}

fn collect_candidates_for_rule(
    rule: &AutoMatchRule,
    parsed: &ParsedRuleTemplate,
) -> Vec<DiscoveredWorktree> {
    if !parsed.base_dir.is_dir() {
        return Vec::new();
    }

    let mut out = Vec::new();
    let rule_source = rule.template.trim().to_string();

    #[allow(clippy::too_many_arguments)]
    fn walk(
        cur: &Path,
        segs: &[TemplateSegment],
        cap_repo: Option<String>,
        cap_iter: Option<String>,
        rule: &AutoMatchRule,
        rule_source: &str,
        out: &mut Vec<DiscoveredWorktree>,
    ) {
        let Some((first, rest)) = segs.split_first() else {
            if !is_git_worktree(cur) {
                return;
            }
            let leaf = cur
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_else(|| "repo".to_string());
            let repo_name = cap_repo.unwrap_or_else(|| leaf.clone());
            let raw_group = cap_iter
                .or_else(|| read_git_branch_fast(cur))
                .unwrap_or_else(|| leaf.clone());

            if is_excluded(&repo_name, &rule.exclude_patterns)
                || is_excluded(&raw_group, &rule.exclude_patterns)
            {
                return;
            }

            let prefix = rule.display_prefix.trim();
            let batch_display = if prefix.is_empty() {
                raw_group.clone()
            } else {
                format!("{prefix} {raw_group}")
            };
            let batch_id = if prefix.is_empty() {
                raw_group.to_lowercase()
            } else {
                format!("{}:{}", prefix.to_lowercase(), raw_group.to_lowercase())
            };

            out.push(DiscoveredWorktree {
                batch_id,
                batch_display,
                repo_name,
                worktree_name: raw_group,
                source_label: rule_source.to_string(),
                path: cur.to_path_buf(),
            });
            return;
        };

        match first {
            TemplateSegment::Literal(lit) => {
                let next = cur.join(lit);
                if next.is_dir() {
                    walk(&next, rest, cap_repo, cap_iter, rule, rule_source, out);
                }
            }
            TemplateSegment::Repo | TemplateSegment::Iteration | TemplateSegment::Wildcard => {
                let Ok(entries) = fs::read_dir(cur) else {
                    return;
                };
                for entry in entries.flatten() {
                    let next = entry.path();
                    if !next.is_dir() {
                        continue;
                    }
                    let name = entry.file_name().to_string_lossy().to_string();
                    if is_skip_scan_dir(&name) || is_excluded(&name, &rule.exclude_patterns) {
                        continue;
                    }
                    let next_repo = match first {
                        TemplateSegment::Repo => Some(name.clone()),
                        _ => cap_repo.clone(),
                    };
                    let next_iter = match first {
                        TemplateSegment::Iteration => Some(name.clone()),
                        _ => cap_iter.clone(),
                    };
                    walk(&next, rest, next_repo, next_iter, rule, rule_source, out);
                }
            }
        }
    }

    walk(
        &parsed.base_dir,
        &parsed.segments,
        None,
        None,
        rule,
        &rule_source,
        &mut out,
    );
    out
}

/// Fast filesystem-only match preview for a rule inside Preferences.
pub fn preview_rule_matches(rule: &AutoMatchRule) -> RulePreviewResult {
    let parsed = match parse_rule_template(&rule.template) {
        Ok(p) => p,
        Err(err) => {
            return RulePreviewResult {
                valid: false,
                error: Some(err),
                ..Default::default()
            };
        }
    };

    if !parsed.base_dir.is_dir() {
        return RulePreviewResult {
            valid: false,
            error: Some(format!(
                "Directory not found: {}",
                shorten_home(&parsed.base_dir)
            )),
            has_repo: parsed.has_repo,
            has_iteration: parsed.has_iteration,
            has_wildcard: parsed.has_wildcard,
            ..Default::default()
        };
    }

    let cands = collect_candidates_for_rule(rule, &parsed);
    let mut batches: HashSet<String> = HashSet::new();
    let mut samples: Vec<(String, String)> = Vec::new();
    for c in &cands {
        batches.insert(c.batch_id.clone());
        if samples.len() < 3 {
            samples.push((shorten_home(&c.path), c.batch_display.clone()));
        }
    }

    RulePreviewResult {
        valid: true,
        error: None,
        has_repo: parsed.has_repo,
        has_iteration: parsed.has_iteration,
        has_wildcard: parsed.has_wildcard,
        batch_count: batches.len(),
        repo_count: cands.len(),
        samples,
    }
}

/// Discover multi-repo batches across all enabled `AutoMatchRule`s, merging batches with the same ID.
pub fn discover_batches_from_rules(rules: &[AutoMatchRule]) -> Vec<WorktreeBatch> {
    let mut all_candidates: Vec<DiscoveredWorktree> = Vec::new();
    let mut seen: HashSet<(String, PathBuf)> = HashSet::new();

    for rule in rules.iter().filter(|r| r.enabled) {
        let Ok(parsed) = parse_rule_template(&rule.template) else {
            continue;
        };
        for cand in collect_candidates_for_rule(rule, &parsed) {
            let dedup_key = (cand.batch_id.clone(), cand.path.clone());
            if seen.insert(dedup_key) {
                all_candidates.push(cand);
            }
        }
    }

    build_batches_from_candidates(all_candidates)
}

/// Check if a directory looks like a git repository or linked worktree (`.git` file or dir).
pub fn is_git_worktree(path: &Path) -> bool {
    path.is_dir() && path.join(".git").exists()
}

/// Scan `<root>/<repo>/<worktree>` and group all valid git worktrees by normalized `<worktree>` name.
#[cfg(test)]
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
                    worktree_name: wt_name.clone(),
                    source_label: format!("{}/*/{wt_name}", shorten_home(root)),
                    path: wt_path,
                });
            }
        }
    }

    build_batches_from_candidates(discovered)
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

fn build_batches_from_candidates(candidates: Vec<DiscoveredWorktree>) -> Vec<WorktreeBatch> {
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

    let mut grouped: BTreeMap<String, (String, String, Vec<WorktreeRepo>)> = BTreeMap::new();
    for (cand, repo) in inspected {
        let entry = grouped
            .entry(cand.batch_id)
            .or_insert_with(|| (cand.batch_display, cand.source_label, Vec::new()));
        entry.2.push(repo);
    }

    let mut batches: Vec<WorktreeBatch> = grouped
        .into_iter()
        .map(|(id, (display_name, source_label, mut repos))| {
            sort_repos(&mut repos);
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

    #[test]
    fn matches_variable_templates_excludes_and_prefix() {
        let tmp = std::env::temp_dir().join(format!(
            "batchdiff-rules-{}",
            chrono::Utc::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        // Layout 1: <tmp>/t3/<repo>/<iteration>
        let r1 = tmp.join("t3/api-core/P5056");
        let r2 = tmp.join("t3/web-app/P5056");
        let r_excl = tmp.join("t3/api-core/temp-exp");
        for p in [&r1, &r2, &r_excl] {
            fs::create_dir_all(p.join(".git")).unwrap();
            fs::write(p.join(".git/HEAD"), "ref: refs/heads/p5056\n").unwrap();
        }

        // Layout 2: <tmp>/iter/<iteration>/<repo>
        let r3 = tmp.join("iter/sprint-9/worker");
        fs::create_dir_all(r3.join(".git")).unwrap();
        fs::write(r3.join(".git/HEAD"), "ref: refs/heads/sprint-9\n").unwrap();

        // Layout 3: <tmp>/ws/*/<repo> (no {iteration} -> group by git branch)
        let r4 = tmp.join("ws/team-a/svc-auth");
        fs::create_dir_all(r4.join(".git")).unwrap();
        fs::write(r4.join(".git/HEAD"), "ref: refs/heads/feat/oauth\n").unwrap();

        let rule1 = AutoMatchRule {
            id: "r1".into(),
            name: "T3".into(),
            template: format!("{}/t3/{{repo}}/{{iteration}}", tmp.display()),
            enabled: true,
            exclude_patterns: vec!["temp*".into()],
            display_prefix: String::new(),
        };
        let p1 = preview_rule_matches(&rule1);
        assert!(p1.valid);
        assert_eq!(p1.batch_count, 1);
        assert_eq!(p1.repo_count, 2);

        let rule2 = AutoMatchRule {
            id: "r2".into(),
            name: "IterFirst".into(),
            template: format!("{}/iter/{{iteration}}/{{repo}}", tmp.display()),
            enabled: true,
            exclude_patterns: Vec::new(),
            display_prefix: "Work ·".into(),
        };
        let p2 = preview_rule_matches(&rule2);
        assert!(p2.valid);
        assert_eq!(p2.batch_count, 1);
        assert_eq!(p2.repo_count, 1);
        assert_eq!(p2.samples[0].1, "Work · sprint-9");

        let rule3 = AutoMatchRule {
            id: "r3".into(),
            name: "BranchGrouped".into(),
            template: format!("{}/ws/*/{{repo}}", tmp.display()),
            enabled: true,
            exclude_patterns: Vec::new(),
            display_prefix: String::new(),
        };
        let p3 = preview_rule_matches(&rule3);
        assert!(p3.valid);
        assert_eq!(p3.batch_count, 1);
        assert_eq!(p3.repo_count, 1);
        assert_eq!(p3.samples[0].1, "feat/oauth");

        let _ = fs::remove_dir_all(&tmp);
    }
}
