use std::ops::Range;
use std::path::PathBuf;

use gpui::HighlightStyle;
use serde::{Deserialize, Serialize};

/// Scope filter for which working-tree / index / committed changes to display.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DiffScope {
    /// Unstaged modifications + untracked files
    #[serde(alias = "Untracked")]
    Unstaged,
    /// Staged (index) changes ready to commit
    Staged,
    /// Committed but unpushed changes (`@{u}..HEAD` or `merge-base..HEAD`)
    Committed,
    /// Full net changes not yet pushed (committed + staged + unstaged + untracked)
    All,
}

impl DiffScope {
    pub fn label(self) -> &'static str {
        match self {
            Self::Unstaged => "Unstaged",
            Self::Staged => "Staged",
            Self::Committed => "Committed",
            Self::All => "All",
        }
    }
}

/// Sub-view inside `DiffScope::Committed`: inspect individual commits or merged PR-like files.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum CommittedViewMode {
    #[default]
    Commits,
    Files,
}

/// Diff presentation layout mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DiffMode {
    Split,
    Unified,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FileStatus {
    Modified,
    Added,
    Deleted,
    Renamed,
    Untracked,
    Copied,
    Unmerged,
}

impl FileStatus {
    pub fn short_tag(self) -> &'static str {
        match self {
            Self::Modified => "M",
            Self::Added => "A",
            Self::Deleted => "D",
            Self::Renamed => "R",
            Self::Untracked => "?",
            Self::Copied => "C",
            Self::Unmerged => "U",
        }
    }
}

/// Unique key identifying a file within a batch (`repo_name::rel_path`).
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct FileKey {
    pub repo_name: String,
    pub rel_path: String,
}

impl FileKey {
    pub fn new(repo_name: impl Into<String>, rel_path: impl Into<String>) -> Self {
        Self {
            repo_name: repo_name.into(),
            rel_path: rel_path.into(),
        }
    }

    pub fn persisted_id(&self, batch_key: &str) -> String {
        format!("{batch_key}::{}::{}", self.repo_name, self.rel_path)
    }
}

#[derive(Debug, Clone)]
pub struct ChangedFile {
    pub key: FileKey,
    pub repo_path: PathBuf,
    pub dir: String,
    pub file_name: String,
    pub status: FileStatus,
    pub staged_status: Option<FileStatus>,
    pub unstaged_status: Option<FileStatus>,
    pub committed_status: Option<FileStatus>,
    pub is_staged: bool,
    pub is_unstaged: bool,
    pub is_untracked: bool,
    pub is_committed: bool,
    pub additions: usize,
    pub deletions: usize,
    pub staged_additions: usize,
    pub staged_deletions: usize,
    pub committed_additions: usize,
    pub committed_deletions: usize,
    pub head_additions: usize,
    pub head_deletions: usize,
    pub old_path: Option<String>,
    /// Base ref/SHA for `DiffScope::Committed` (`base..HEAD`) and `DiffScope::All` (`base -> Working Tree`).
    pub diff_base: Option<String>,
    /// When set, this entry belongs to a specific unpushed commit (`git show <hash> -- <path>`).
    pub commit_hash: Option<String>,
}

impl ChangedFile {
    pub fn matches_scope(&self, scope: DiffScope) -> bool {
        match scope {
            DiffScope::Unstaged => self.is_unstaged || self.is_untracked,
            DiffScope::Staged => self.is_staged,
            DiffScope::Committed => self.is_committed,
            DiffScope::All => {
                self.is_staged || self.is_unstaged || self.is_untracked || self.is_committed
            }
        }
    }

    pub fn stats_for_scope(&self, scope: DiffScope) -> (usize, usize) {
        match scope {
            DiffScope::Unstaged => (self.additions, self.deletions),
            DiffScope::Staged => (self.staged_additions, self.staged_deletions),
            DiffScope::Committed => (self.committed_additions, self.committed_deletions),
            DiffScope::All => (self.head_additions, self.head_deletions),
        }
    }

    pub fn status_for_scope(&self, scope: DiffScope) -> FileStatus {
        match scope {
            DiffScope::Unstaged => self.unstaged_status.unwrap_or(self.status),
            DiffScope::Staged => self.staged_status.unwrap_or(self.status),
            DiffScope::Committed => self.committed_status.unwrap_or(self.status),
            DiffScope::All => self.status,
        }
    }

    pub fn can_stage(&self) -> bool {
        self.commit_hash.is_none() && (self.is_unstaged || self.is_untracked)
    }

    pub fn can_unstage(&self) -> bool {
        self.commit_hash.is_none() && self.is_staged
    }
}

/// An unpushed local commit (`base..HEAD`) inside a repository.
#[derive(Debug, Clone)]
pub struct CommitEntry {
    pub hash: String,
    pub short_hash: String,
    pub subject: String,
    pub author: String,
    pub relative_time: String,
    pub files: Vec<ChangedFile>,
}

/// Tracking relationship between a local repository branch and its configured upstream.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct BranchRemoteInfo {
    /// Upstream ref name (e.g. `origin/main`), or `None` if local branch has no upstream.
    pub upstream: Option<String>,
    /// Local commits ahead of upstream (`+N`).
    pub ahead: usize,
    /// Remote commits behind upstream (`-M`).
    pub behind: usize,
}

impl BranchRemoteInfo {
    pub fn has_diff(&self) -> bool {
        self.ahead > 0 || self.behind > 0
    }

    pub fn is_unpublished(&self, branch: &str) -> bool {
        self.upstream.is_none()
            && !branch.is_empty()
            && branch != "(detached)"
            && branch != "HEAD"
            && branch != "?"
    }
}

#[derive(Debug, Clone)]
pub struct WorktreeRepo {
    pub repo_name: String,
    pub worktree_name: String,
    pub path: PathBuf,
    pub branch: String,
    pub remote: BranchRemoteInfo,
    /// Friendly baseline label shown in the diff subbar (e.g. `origin/master` or `origin/master (base)`).
    pub committed_base_label: Option<String>,
    /// Unpushed local commits (`committed_base..HEAD`), newest first.
    pub commits: Vec<CommitEntry>,
    pub files: Vec<ChangedFile>,
    pub error: Option<String>,
}

impl WorktreeRepo {
    pub fn files_in_scope(&self, scope: DiffScope) -> usize {
        self.files.iter().filter(|f| f.matches_scope(scope)).count()
    }

    pub fn unpushed_commit_count(&self) -> usize {
        self.commits.len()
    }
}

fn default_rule_enabled() -> bool {
    true
}

/// User-configured path-template rule for auto-discovering multi-repo worktree batches.
/// Supports `{repo}`, `{iteration}`, and `*` single-level wildcards (like HTTP request path variables).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AutoMatchRule {
    pub id: String,
    pub name: String,
    pub template: String,
    #[serde(default = "default_rule_enabled")]
    pub enabled: bool,
    /// Comma-separated ignore patterns matched against repo name, iteration/branch, or wildcard segments.
    #[serde(default)]
    pub exclude_patterns: Vec<String>,
    /// Optional prefix prepended to discovered batch display names.
    #[serde(default)]
    pub display_prefix: String,
}

pub fn default_auto_match_rules() -> Vec<AutoMatchRule> {
    vec![AutoMatchRule {
        id: "default-t3".to_string(),
        name: "T3 Worktrees".to_string(),
        template: "~/.t3/worktrees/{repo}/{iteration}".to_string(),
        enabled: true,
        exclude_patterns: Vec::new(),
        display_prefix: String::new(),
    }]
}

/// Identifies whether a batch came from auto-discovery or a user-defined group.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum BatchOrigin {
    AutoIteration,
    CustomGroup { group_id: String },
    CliPaths,
}

/// A user-created persistent group of repositories from one or more directories.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CustomGroup {
    pub id: String,
    pub name: String,
    /// Optional last-scanned base directory (for display / editing convenience)
    pub base_dir: Option<String>,
    /// Explicit list of git repo / worktree paths included in this group
    pub repo_paths: Vec<PathBuf>,
}

/// A tab pinned in the top titlebar.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum TabSpec {
    AutoBatch { batch_id: String },
    CustomGroup { group_id: String },
    CliCustom,
}

/// Candidate repository discovered when scanning a user-chosen folder for a CustomGroup.
#[derive(Debug, Clone)]
pub struct ScannedRepoCandidate {
    pub display_name: String,
    pub branch: String,
    pub path: PathBuf,
    pub dirty_count: usize,
}

/// A batch aggregates worktrees across multiple repos sharing an iteration name (e.g. `p5056`),
/// or a user-defined custom group of repositories.
#[derive(Debug, Clone)]
pub struct WorktreeBatch {
    /// Normalized unique key (e.g. `"p5056"` or `"group:<id>"`)
    pub id: String,
    /// Display label (e.g. `"p5056"` or `"ONES 后端核心"`)
    pub display_name: String,
    /// Root description shown in statusbar (e.g. `"~/.t3/worktrees/*/p5056"`)
    pub source_label: String,
    pub origin: BatchOrigin,
    pub repos: Vec<WorktreeRepo>,
}

impl WorktreeBatch {
    pub fn dirty_repo_count(&self, scope: DiffScope) -> usize {
        self.repos
            .iter()
            .filter(|r| r.files_in_scope(scope) > 0)
            .count()
    }

    pub fn total_repo_count(&self) -> usize {
        self.repos.len()
    }

    pub fn file_count(&self, scope: DiffScope) -> usize {
        self.repos.iter().map(|r| r.files_in_scope(scope)).sum()
    }

    pub fn stats_in_scope(&self, scope: DiffScope) -> (usize, usize) {
        let mut add = 0;
        let mut del = 0;
        for repo in &self.repos {
            for f in &repo.files {
                if f.matches_scope(scope) {
                    let (a, d) = f.stats_for_scope(scope);
                    add += a;
                    del += d;
                }
            }
        }
        (add, del)
    }
}

/// A styled line of code ready for GPUI `StyledText`.
#[derive(Debug, Clone)]
pub struct HighlightedLine {
    pub text: String,
    pub highlights: Vec<(Range<usize>, HighlightStyle)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineKind {
    Context,
    Added,
    Deleted,
}

#[derive(Debug, Clone)]
pub struct RawDiffLine {
    pub kind: LineKind,
    pub old_line: Option<usize>,
    pub new_line: Option<usize>,
    pub content: String,
    pub no_newline: bool,
}

#[derive(Debug, Clone)]
pub struct RawHunk {
    pub header: String,
    pub old_start: usize,
    pub old_count: usize,
    pub new_start: usize,
    pub lines: Vec<RawDiffLine>,
}

#[derive(Debug, Clone)]
pub struct RawFileDiff {
    #[allow(dead_code)]
    pub is_binary: bool,
    pub notice: Option<String>,
    pub hunks: Vec<RawHunk>,
    #[allow(dead_code)]
    pub additions: usize,
    #[allow(dead_code)]
    pub deletions: usize,
}

/// A single virtualized row in Side-by-Side (Split) mode.
#[derive(Debug, Clone)]
pub enum SplitRow {
    HunkHeader {
        header: String,
        expandable_lines: Option<usize>,
    },
    Pair {
        left: Option<SplitCell>,
        right: Option<SplitCell>,
    },
    Notice(String),
}

#[derive(Debug, Clone)]
pub struct SplitCell {
    pub line_no: usize,
    pub kind: LineKind,
    pub line: HighlightedLine,
    pub is_continuation: bool,
    pub hunk_idx: usize,
    pub raw_line_idx: usize,
}

/// A single virtualized row in Unified mode.
#[derive(Debug, Clone)]
pub enum UnifiedRow {
    HunkHeader {
        header: String,
        expandable_lines: Option<usize>,
    },
    Line {
        kind: LineKind,
        old_line: Option<usize>,
        new_line: Option<usize>,
        line: HighlightedLine,
        is_continuation: bool,
        hunk_idx: usize,
        raw_line_idx: usize,
    },
    Notice(String),
}

/// Marker entry for the right-edge diff minimap.
#[derive(Debug, Clone, Copy)]
pub struct MinimapMark {
    pub row_index: usize,
    pub kind: LineKind,
}

/// Pre-computed, syntax-highlighted diff ready for instant 120fps `uniform_list` rendering.
#[derive(Debug, Clone)]
pub struct RenderedFileDiff {
    pub key: FileKey,
    pub scope: DiffScope,
    pub context_lines: usize,
    pub raw_hunks: Vec<RawHunk>,
    pub split_rows: Vec<SplitRow>,
    pub unified_rows: Vec<UnifiedRow>,
    pub split_hunk_indices: Vec<usize>,
    pub unified_hunk_indices: Vec<usize>,
    pub split_marks: Vec<MinimapMark>,
    pub unified_marks: Vec<MinimapMark>,
    pub max_split_cols: usize,
    pub max_unified_cols: usize,
}

/// Lightweight line-level review note for exporting feedback to an AI coding agent.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReviewComment {
    pub id: String,
    pub batch_id: String,
    pub repo_name: String,
    pub rel_path: String,
    pub line_no: Option<usize>,
    pub body: String,
}

/// Configurable external editor used for opening files (`⌘O`) and repository folders.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExternalEditor {
    #[default]
    System,
    Cursor,
    VsCode,
    Zed,
    GoLand,
    IntelliJ,
    WebStorm,
    PyCharm,
    RustRover,
    Windsurf,
    Trae,
    Antigravity,
    SublimeText,
    Xcode,
    Custom,
}

impl ExternalEditor {
    pub const ALL: &'static [ExternalEditor] = &[
        ExternalEditor::System,
        ExternalEditor::Cursor,
        ExternalEditor::VsCode,
        ExternalEditor::Zed,
        ExternalEditor::GoLand,
        ExternalEditor::IntelliJ,
        ExternalEditor::WebStorm,
        ExternalEditor::PyCharm,
        ExternalEditor::RustRover,
        ExternalEditor::Windsurf,
        ExternalEditor::Trae,
        ExternalEditor::Antigravity,
        ExternalEditor::SublimeText,
        ExternalEditor::Xcode,
        ExternalEditor::Custom,
    ];

    pub fn id(self) -> &'static str {
        match self {
            ExternalEditor::System => "system",
            ExternalEditor::Cursor => "cursor",
            ExternalEditor::VsCode => "vscode",
            ExternalEditor::Zed => "zed",
            ExternalEditor::GoLand => "goland",
            ExternalEditor::IntelliJ => "intellij",
            ExternalEditor::WebStorm => "webstorm",
            ExternalEditor::PyCharm => "pycharm",
            ExternalEditor::RustRover => "rustrover",
            ExternalEditor::Windsurf => "windsurf",
            ExternalEditor::Trae => "trae",
            ExternalEditor::Antigravity => "antigravity",
            ExternalEditor::SublimeText => "sublime",
            ExternalEditor::Xcode => "xcode",
            ExternalEditor::Custom => "custom",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            ExternalEditor::System => "System Default",
            ExternalEditor::Cursor => "Cursor",
            ExternalEditor::VsCode => "VS Code",
            ExternalEditor::Zed => "Zed",
            ExternalEditor::GoLand => "GoLand",
            ExternalEditor::IntelliJ => "IntelliJ IDEA",
            ExternalEditor::WebStorm => "WebStorm",
            ExternalEditor::PyCharm => "PyCharm",
            ExternalEditor::RustRover => "RustRover",
            ExternalEditor::Windsurf => "Windsurf",
            ExternalEditor::Trae => "Trae",
            ExternalEditor::Antigravity => "Antigravity",
            ExternalEditor::SublimeText => "Sublime Text",
            ExternalEditor::Xcode => "Xcode",
            ExternalEditor::Custom => "Custom",
        }
    }

    pub fn app_names(self) -> &'static [&'static str] {
        match self {
            ExternalEditor::Cursor => &["Cursor"],
            ExternalEditor::VsCode => &["Visual Studio Code", "Visual Studio Code - Insiders"],
            ExternalEditor::Zed => &["Zed", "Zed Preview"],
            ExternalEditor::GoLand => &["GoLand"],
            ExternalEditor::IntelliJ => {
                &["IntelliJ IDEA", "IntelliJ IDEA CE", "IntelliJ IDEA Ultimate"]
            }
            ExternalEditor::WebStorm => &["WebStorm"],
            ExternalEditor::PyCharm => &["PyCharm", "PyCharm CE", "PyCharm Professional"],
            ExternalEditor::RustRover => &["RustRover"],
            ExternalEditor::Windsurf => &["Windsurf"],
            ExternalEditor::Trae => &["Trae"],
            ExternalEditor::Antigravity => &["Antigravity"],
            ExternalEditor::SublimeText => &["Sublime Text"],
            ExternalEditor::Xcode => &["Xcode"],
            ExternalEditor::System | ExternalEditor::Custom => &[],
        }
    }

    pub fn detected_app_name(self) -> Option<&'static str> {
        let home = std::env::var_os("HOME").map(PathBuf::from);
        for name in self.app_names() {
            let bundle = format!("{name}.app");
            if PathBuf::from("/Applications").join(&bundle).exists() {
                return Some(name);
            }
            if let Some(ref h) = home {
                if h.join("Applications").join(&bundle).exists()
                    || h.join("Applications")
                        .join("JetBrains Toolbox")
                        .join(&bundle)
                        .exists()
                {
                    return Some(name);
                }
            }
        }
        None
    }

    pub fn is_installed(self) -> bool {
        match self {
            ExternalEditor::System | ExternalEditor::Custom => true,
            _ => self.detected_app_name().is_some(),
        }
    }

    pub fn display_name(self, custom_cmd: &str, zh: bool) -> String {
        match self {
            ExternalEditor::System => {
                if zh {
                    "系统默认".to_string()
                } else {
                    "System Default".to_string()
                }
            }
            ExternalEditor::Custom => {
                let trimmed = custom_cmd.trim();
                if trimmed.is_empty() {
                    if zh {
                        "自定义编辑器".to_string()
                    } else {
                        "Custom Editor".to_string()
                    }
                } else {
                    trimmed.to_string()
                }
            }
            _ => self.label().to_string(),
        }
    }

    pub fn open_path(self, custom_cmd: &str, target: &std::path::Path) -> Result<(), String> {
        use std::process::Command;

        match self {
            ExternalEditor::System => run_open_cmd(&["open"], None, target),
            ExternalEditor::Custom => {
                let trimmed = custom_cmd.trim();
                if trimmed.is_empty() {
                    return run_open_cmd(&["open"], None, target);
                }
                if trimmed.ends_with(".app") {
                    return run_open_cmd(&["open"], Some(trimmed), target);
                }
                if let Some(exe) = resolve_executable(trimmed) {
                    Command::new(exe)
                        .arg(target)
                        .spawn()
                        .map(|_| ())
                        .map_err(|e| format!("failed to launch `{trimmed}`: {e}"))
                } else {
                    run_open_cmd(&["open"], Some(trimmed), target)
                }
            }
            _ => {
                let app = self
                    .detected_app_name()
                    .or_else(|| self.app_names().first().copied())
                    .unwrap_or(self.label());
                run_open_cmd(&["open"], Some(app), target)
            }
        }
    }
}

fn resolve_executable(cmd: &str) -> Option<PathBuf> {
    let direct = PathBuf::from(cmd);
    if cmd.contains('/') {
        return direct.is_file().then_some(direct);
    }
    let mut search_dirs: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).collect())
        .unwrap_or_default();
    for extra in ["/opt/homebrew/bin", "/usr/local/bin"] {
        let p = PathBuf::from(extra);
        if !search_dirs.contains(&p) {
            search_dirs.push(p);
        }
    }
    if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
        let local_bin = home.join(".local/bin");
        if !search_dirs.contains(&local_bin) {
            search_dirs.push(local_bin);
        }
    }
    for dir in search_dirs {
        let candidate = dir.join(cmd);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

fn run_open_cmd(
    base: &[&str],
    app: Option<&str>,
    target: &std::path::Path,
) -> Result<(), String> {
    let mut cmd = std::process::Command::new(base[0]);
    if let Some(app_name) = app {
        cmd.arg("-a").arg(app_name);
    }
    cmd.arg(target);
    let output = cmd
        .output()
        .map_err(|e| format!("failed to launch editor: {e}"))?;
    if output.status.success() {
        Ok(())
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        if stderr.is_empty() {
            Err("editor exited with non-zero status".to_string())
        } else {
            Err(stderr)
        }
    }
}
