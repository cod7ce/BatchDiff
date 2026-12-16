use std::collections::{BTreeMap, HashSet};

use crate::model::{ChangedFile, DiffScope, FileStatus};
use crate::ui::app_view::SidebarRow;

#[derive(Debug, Default)]
struct DirNode {
    name: String,
    full_path: String,
    subdirs: BTreeMap<String, DirNode>,
    files: Vec<ChangedFile>,
}

impl DirNode {
    fn total_files(&self) -> usize {
        self.files.len()
            + self
                .subdirs
                .values()
                .map(DirNode::total_files)
                .sum::<usize>()
    }

    fn insert(&mut self, parts: &[&str], prefix: &str, file: ChangedFile) {
        if parts.is_empty() {
            self.files.push(file);
            return;
        }
        let seg = parts[0];
        let next_path = if prefix.is_empty() {
            seg.to_string()
        } else {
            format!("{prefix}/{seg}")
        };
        let child = self
            .subdirs
            .entry(seg.to_string())
            .or_insert_with(|| DirNode {
                name: seg.to_string(),
                full_path: next_path.clone(),
                subdirs: BTreeMap::new(),
                files: Vec::new(),
            });
        child.insert(&parts[1..], &next_path, file);
    }

    /// Compress single-child folder chains (`a` -> `b` -> `c` becomes `a/b/c`),
    /// matching GeeTree & VSCode compact folders.
    fn compact_children(&mut self) {
        let old = std::mem::take(&mut self.subdirs);
        for (_, mut child) in old {
            while child.files.is_empty() && child.subdirs.len() == 1 {
                let (_, grand) = child.subdirs.into_iter().next().unwrap();
                child.name = format!("{}/{}", child.name, grand.name);
                child.full_path = grand.full_path;
                child.subdirs = grand.subdirs;
                child.files = grand.files;
            }
            child.compact_children();
            self.subdirs.insert(child.name.clone(), child);
        }
    }

    fn summary_status(&self, scope: DiffScope) -> FileStatus {
        let mut has_add = false;
        let mut has_del = false;
        let mut has_other = false;

        fn walk(
            node: &DirNode,
            scope: DiffScope,
            has_add: &mut bool,
            has_del: &mut bool,
            has_other: &mut bool,
        ) {
            for f in &node.files {
                match f.status_for_scope(scope) {
                    FileStatus::Added | FileStatus::Untracked => *has_add = true,
                    FileStatus::Deleted | FileStatus::Unmerged => *has_del = true,
                    _ => *has_other = true,
                }
            }
            for child in node.subdirs.values() {
                walk(child, scope, has_add, has_del, has_other);
            }
        }

        walk(self, scope, &mut has_add, &mut has_del, &mut has_other);
        if has_add && !has_del && !has_other {
            FileStatus::Added
        } else if has_del && !has_add && !has_other {
            FileStatus::Deleted
        } else {
            FileStatus::Modified
        }
    }

    fn emit_rows(
        &self,
        repo_name: &str,
        depth: usize,
        scope: DiffScope,
        closed_dirs: &HashSet<(String, String)>,
        rows: &mut Vec<SidebarRow>,
        visible_files: &mut Vec<ChangedFile>,
    ) {
        for child in self.subdirs.values() {
            let dir_key = (repo_name.to_string(), child.full_path.clone());
            let collapsed = closed_dirs.contains(&dir_key);
            let file_count = child.total_files();
            let dot_status = child.summary_status(scope);

            rows.push(SidebarRow::DirHeader {
                repo_name: repo_name.to_string(),
                display_name: child.name.clone(),
                full_path: child.full_path.clone(),
                depth,
                file_count,
                dot_status,
                collapsed,
            });

            if !collapsed {
                child.emit_rows(
                    repo_name,
                    depth + 1,
                    scope,
                    closed_dirs,
                    rows,
                    visible_files,
                );
            }
        }

        for file in &self.files {
            visible_files.push(file.clone());
            rows.push(SidebarRow::FileItem {
                file: file.clone(),
                depth,
            });
        }
    }
}

/// Build compacted, collapsible hierarchical `DirHeader` and `FileItem` rows for a repo.
pub fn emit_repo_tree_rows(
    repo_name: &str,
    files: &[ChangedFile],
    scope: DiffScope,
    closed_dirs: &HashSet<(String, String)>,
    rows: &mut Vec<SidebarRow>,
    visible_files: &mut Vec<ChangedFile>,
) {
    let mut root = DirNode::default();
    for file in files {
        let trimmed = file.dir.trim_matches('/');
        if trimmed.is_empty() {
            root.files.push(file.clone());
        } else {
            let parts: Vec<&str> = trimmed.split('/').filter(|s| !s.is_empty()).collect();
            root.insert(&parts, "", file.clone());
        }
    }
    root.files.sort_by(|a, b| a.file_name.cmp(&b.file_name));
    root.compact_children();
    root.emit_rows(repo_name, 0, scope, closed_dirs, rows, visible_files);
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::model::{FileKey, FileStatus};

    fn dummy_file(repo: &str, rel_path: &str) -> ChangedFile {
        let (dir, file_name) = crate::git::split_rel_path(rel_path);
        ChangedFile {
            key: FileKey::new(repo, rel_path),
            repo_path: PathBuf::from("/tmp"),
            dir,
            file_name,
            status: FileStatus::Modified,
            staged_status: None,
            unstaged_status: Some(FileStatus::Modified),
            committed_status: None,
            is_staged: false,
            is_unstaged: true,
            is_untracked: false,
            is_committed: false,
            additions: 1,
            deletions: 0,
            staged_additions: 0,
            staged_deletions: 0,
            committed_additions: 0,
            committed_deletions: 0,
            head_additions: 1,
            head_deletions: 0,
            old_path: None,
            diff_base: None,
            commit_hash: None,
        }
    }

    #[test]
    fn compacts_single_child_folders_and_collapses_subtrees() {
        let files = vec![
            dummy_file("ones-project-api", "app/workitem/provider/deliverable/copy.go"),
            dummy_file("ones-project-api", "app/workitem/provider/deliverable/resource.go"),
            dummy_file("ones-project-api", "app/ppm/services/migration/runner.go"),
            dummy_file("ones-project-api", "locales/i18n.json"),
        ];

        // 1. Fully expanded: `app` has 2 compacted children, `locales` has 1 file
        let mut rows = Vec::new();
        let mut vis = Vec::new();
        let closed = HashSet::new();
        emit_repo_tree_rows(
            "ones-project-api",
            &files,
            DiffScope::Unstaged,
            &closed,
            &mut rows,
            &mut vis,
        );
        assert_eq!(vis.len(), 4);

        let dir_names: Vec<(&str, usize, usize)> = rows
            .iter()
            .filter_map(|r| match r {
                SidebarRow::DirHeader {
                    display_name,
                    depth,
                    file_count,
                    ..
                } => Some((display_name.as_str(), *depth, *file_count)),
                _ => None,
            })
            .collect();
        assert_eq!(
            dir_names,
            vec![
                ("app", 0, 3),
                ("ppm/services/migration", 1, 1),
                ("workitem/provider/deliverable", 1, 2),
                ("locales", 0, 1),
            ]
        );

        // 2. Collapse `app`: hides all 3 files & both nested subdirs under `app`, keeps `locales`
        let mut closed_app = HashSet::new();
        closed_app.insert(("ones-project-api".to_string(), "app".to_string()));
        rows.clear();
        vis.clear();
        emit_repo_tree_rows(
            "ones-project-api",
            &files,
            DiffScope::Unstaged,
            &closed_app,
            &mut rows,
            &mut vis,
        );
        assert_eq!(vis.len(), 1);
        assert_eq!(vis[0].file_name, "i18n.json");

        // 3. Collapse leaf dir `app/workitem/provider/deliverable`: hides its 2 files, keeps `runner.go` & `i18n.json`
        let mut closed_leaf = HashSet::new();
        closed_leaf.insert((
            "ones-project-api".to_string(),
            "app/workitem/provider/deliverable".to_string(),
        ));
        rows.clear();
        vis.clear();
        emit_repo_tree_rows(
            "ones-project-api",
            &files,
            DiffScope::Unstaged,
            &closed_leaf,
            &mut rows,
            &mut vis,
        );
        assert_eq!(vis.len(), 2);
        let names: Vec<&str> = vis.iter().map(|f| f.file_name.as_str()).collect();
        assert_eq!(names, vec!["runner.go", "i18n.json"]);
    }
}
