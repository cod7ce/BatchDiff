use std::collections::HashSet;
use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::locale::Language;
use crate::model::{
    AutoMatchRule, CommittedViewMode, CustomGroup, DiffMode, DiffScope, ExternalEditor, FileKey,
    ReviewComment, TabSpec, default_auto_match_rules,
};
use crate::workspace_theme::{ThemeMode, WorkspaceTheme};

fn default_glass() -> bool {
    true
}

/// Persisted lightweight user preferences, custom repo groups, open tabs, reviewed checkmarks, and AI review notes.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppStateStore {
    pub last_batch_id: Option<String>,
    pub diff_mode: DiffMode,
    #[serde(default)]
    pub soft_wrap: bool,
    #[serde(default)]
    pub show_whitespace: bool,
    #[serde(default)]
    pub ignore_whitespace: bool,
    pub diff_scope: DiffScope,
    #[serde(default)]
    pub committed_view_mode: CommittedViewMode,
    pub dirty_only: bool,
    pub sidebar_width: f32,
    pub reviewed_files: HashSet<String>,
    pub comments: Vec<ReviewComment>,
    #[serde(default)]
    pub custom_groups: Vec<CustomGroup>,
    #[serde(default = "default_auto_match_rules")]
    pub auto_match_rules: Vec<AutoMatchRule>,
    #[serde(default)]
    pub open_tabs: Vec<TabSpec>,
    #[serde(default)]
    pub active_tab_idx: usize,
    #[serde(default)]
    pub theme_mode: ThemeMode,
    #[serde(default)]
    pub workspace_theme: WorkspaceTheme,
    #[serde(default = "default_glass")]
    pub glass: bool,
    #[serde(default)]
    pub language: Language,
    #[serde(default)]
    pub external_editor: ExternalEditor,
    #[serde(default)]
    pub custom_editor_command: String,
}

impl Default for AppStateStore {
    fn default() -> Self {
        Self {
            last_batch_id: None,
            diff_mode: DiffMode::Split,
            soft_wrap: false,
            show_whitespace: false,
            ignore_whitespace: false,
            diff_scope: DiffScope::Unstaged,
            committed_view_mode: CommittedViewMode::Commits,
            dirty_only: true,
            sidebar_width: 268.0,
            reviewed_files: HashSet::new(),
            comments: Vec::new(),
            custom_groups: Vec::new(),
            auto_match_rules: default_auto_match_rules(),
            open_tabs: Vec::new(),
            active_tab_idx: 0,
            theme_mode: ThemeMode::Dark,
            workspace_theme: WorkspaceTheme::Default,
            glass: true,
            language: Language::Chinese,
            external_editor: ExternalEditor::default(),
            custom_editor_command: String::new(),
        }
    }
}

impl AppStateStore {
    pub fn state_file_path() -> Option<PathBuf> {
        std::env::var_os("HOME").map(|h| {
            PathBuf::from(h)
                .join(".config")
                .join("batchdiff")
                .join("state.json")
        })
    }

    pub fn load() -> Self {
        let Some(path) = Self::state_file_path() else {
            return Self::default();
        };
        let Ok(raw) = fs::read_to_string(path) else {
            return Self::default();
        };
        serde_json::from_str(&raw).unwrap_or_default()
    }

    pub fn save(&self) {
        let Some(path) = Self::state_file_path() else {
            return;
        };
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string_pretty(self) {
            let _ = fs::write(path, json);
        }
    }

    pub fn is_reviewed(&self, batch_id: &str, key: &FileKey) -> bool {
        self.reviewed_files.contains(&key.persisted_id(batch_id))
    }

    pub fn toggle_reviewed(&mut self, batch_id: &str, key: &FileKey) -> bool {
        let id = key.persisted_id(batch_id);
        let now_reviewed = if self.reviewed_files.contains(&id) {
            self.reviewed_files.remove(&id);
            false
        } else {
            self.reviewed_files.insert(id);
            true
        };
        self.save();
        now_reviewed
    }

    pub fn clear_batch_reviewed(&mut self, batch_id: &str) {
        let prefix = format!("{batch_id}::");
        self.reviewed_files.retain(|id| !id.starts_with(&prefix));
        self.save();
    }

    pub fn upsert_custom_group(&mut self, group: CustomGroup) {
        if let Some(existing) = self.custom_groups.iter_mut().find(|g| g.id == group.id) {
            *existing = group;
        } else {
            self.custom_groups.push(group);
        }
        self.save();
    }

    pub fn delete_custom_group(&mut self, group_id: &str) {
        self.custom_groups.retain(|g| g.id != group_id);
        self.open_tabs
            .retain(|t| !matches!(t, TabSpec::CustomGroup { group_id: gid } if gid == group_id));
        if self.active_tab_idx >= self.open_tabs.len() && !self.open_tabs.is_empty() {
            self.active_tab_idx = self.open_tabs.len() - 1;
        }
        self.save();
    }

    pub fn upsert_auto_match_rule(&mut self, rule: AutoMatchRule) {
        if let Some(existing) = self.auto_match_rules.iter_mut().find(|r| r.id == rule.id) {
            *existing = rule;
        } else {
            self.auto_match_rules.push(rule);
        }
        self.save();
    }

    pub fn toggle_auto_match_rule(&mut self, rule_id: &str) {
        if let Some(existing) = self.auto_match_rules.iter_mut().find(|r| r.id == rule_id) {
            existing.enabled = !existing.enabled;
            self.save();
        }
    }

    pub fn delete_auto_match_rule(&mut self, rule_id: &str) {
        self.auto_match_rules.retain(|r| r.id != rule_id);
        self.save();
    }

    pub fn reset_auto_match_rules(&mut self) {
        self.auto_match_rules = default_auto_match_rules();
        self.save();
    }

    pub fn comments_for_batch(&self, batch_id: &str) -> Vec<&ReviewComment> {
        self.comments
            .iter()
            .filter(|c| c.batch_id == batch_id)
            .collect()
    }

    /// Format all review comments for a batch as a clean Markdown prompt ready to paste into AI.
    pub fn export_comments_markdown(&self, batch_name: &str, batch_id: &str) -> String {
        let items = self.comments_for_batch(batch_id);
        if items.is_empty() {
            return format!("Batch `{batch_name}`: All reviewed changes look good.");
        }
        let mut out = format!("## Review Feedback — Batch `{batch_name}`\n\n");
        for (idx, c) in items.iter().enumerate() {
            let loc = match c.line_no {
                Some(ln) => format!("`{}/{}:{}`", c.repo_name, c.rel_path, ln),
                None => format!("`{}/{}`", c.repo_name, c.rel_path),
            };
            out.push_str(&format!("{}. {} — {}\n", idx + 1, loc, c.body));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exports_review_notes_as_markdown_for_ai() {
        let mut store = AppStateStore::default();
        store.comments.push(ReviewComment {
            id: "1".into(),
            batch_id: "p5056".into(),
            repo_name: "ones-project-api".into(),
            rel_path: "app/workitem/resource.go".into(),
            line_no: Some(43),
            body: "fallback to Chinese when tags is empty".into(),
        });
        store.comments.push(ReviewComment {
            id: "2".into(),
            batch_id: "other".into(),
            repo_name: "ppm".into(),
            rel_path: "index.ts".into(),
            line_no: None,
            body: "should not appear".into(),
        });

        let md = store.export_comments_markdown("p5056", "p5056");
        assert!(md.contains("`ones-project-api/app/workitem/resource.go:43`"));
        assert!(md.contains("fallback to Chinese"));
        assert!(!md.contains("should not appear"));
    }

    #[test]
    fn clears_only_target_batch_reviewed_state() {
        let mut store = AppStateStore::default();
        let k1 = FileKey::new("ones-project-api", "a.go");
        let k2 = FileKey::new("ppm", "b.ts");
        store.reviewed_files.insert(k1.persisted_id("p5056"));
        store.reviewed_files.insert(k2.persisted_id("p5054"));

        let prefix = "p5056::";
        store.reviewed_files.retain(|id| !id.starts_with(prefix));

        assert!(!store.is_reviewed("p5056", &k1));
        assert!(store.is_reviewed("p5054", &k2));
    }
}
