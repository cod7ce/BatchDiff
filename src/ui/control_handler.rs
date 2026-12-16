use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use gpui::{Context, Window};

use crate::control::{ControlCommand, Reply, Request, resolve_git_target};
use crate::git::discovery::{
    build_custom_batch, build_group_batch, matches_exclude_pattern, parse_rule_template,
    scan_git_repos_in_dir,
};
use crate::locale::is_zh;
use crate::model::{
    AutoMatchRule, BatchOrigin, CustomGroup, FileKey, ScannedRepoCandidate, TabSpec,
};
use crate::ui::app_view::BatchDiffWorkspace;
use crate::updates::VERSION;

fn canonical_or_raw(path: &Path) -> PathBuf {
    fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

fn find_group<'a>(groups: &'a [CustomGroup], query: &str) -> Option<&'a CustomGroup> {
    let q = query.trim();
    groups
        .iter()
        .find(|g| g.id == q)
        .or_else(|| groups.iter().find(|g| g.name == q))
        .or_else(|| groups.iter().find(|g| g.name.eq_ignore_ascii_case(q)))
}

fn collect_filtered_repos(
    explicit_repos: &[PathBuf],
    scan: Option<&Path>,
    branch: Option<&str>,
    dirty_only: bool,
    rules: &[AutoMatchRule],
    known_repo_paths: &[PathBuf],
) -> Result<Vec<PathBuf>, String> {
    let mut collected: Vec<PathBuf> = Vec::new();
    let mut seen: HashSet<PathBuf> = HashSet::new();

    for raw in explicit_repos {
        let (root, _) = resolve_git_target(raw)?;
        let key = canonical_or_raw(&root);
        if seen.insert(key.clone()) {
            collected.push(key);
        }
    }

    let wants_scan = scan.is_some() || branch.is_some() || dirty_only;
    if wants_scan {
        let mut candidates: Vec<ScannedRepoCandidate> = Vec::new();
        let mut scanned_paths: HashSet<PathBuf> = HashSet::new();

        fn push_candidates(
            list: Vec<ScannedRepoCandidate>,
            scanned_paths: &mut HashSet<PathBuf>,
            candidates: &mut Vec<ScannedRepoCandidate>,
        ) {
            for c in list {
                let canon = canonical_or_raw(&c.path);
                if scanned_paths.insert(canon.clone()) {
                    candidates.push(ScannedRepoCandidate { path: canon, ..c });
                }
            }
        }

        if let Some(dir) = scan {
            if !dir.is_dir() {
                return Err(format!("Scan directory does not exist: {}", dir.display()));
            }
            push_candidates(
                scan_git_repos_in_dir(dir),
                &mut scanned_paths,
                &mut candidates,
            );
        } else {
            let mut roots: Vec<PathBuf> = Vec::new();
            let mut seen_roots: HashSet<PathBuf> = HashSet::new();
            for rule in rules.iter().filter(|r| r.enabled) {
                if let Ok(parsed) = parse_rule_template(&rule.template) {
                    if parsed.base_dir.is_dir() && seen_roots.insert(parsed.base_dir.clone()) {
                        roots.push(parsed.base_dir);
                    }
                }
            }
            for root in roots {
                push_candidates(
                    scan_git_repos_in_dir(&root),
                    &mut scanned_paths,
                    &mut candidates,
                );
            }
            for known in known_repo_paths {
                let canon = canonical_or_raw(known);
                if scanned_paths.contains(&canon) || !canon.is_dir() {
                    continue;
                }
                push_candidates(
                    scan_git_repos_in_dir(&canon),
                    &mut scanned_paths,
                    &mut candidates,
                );
            }
        }

        for c in candidates {
            if dirty_only && c.dirty_count == 0 {
                continue;
            }
            if let Some(pat) = branch {
                if !matches_exclude_pattern(&c.branch, pat) {
                    continue;
                }
            }
            if seen.insert(c.path.clone()) {
                collected.push(c.path);
            }
        }
    }

    Ok(collected)
}

impl BatchDiffWorkspace {
    pub fn start_control_poll_loop(&mut self, cx: &mut Context<Self>) {
        if self._control_endpoint.is_none() {
            return;
        }
        let task = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(50))
                    .await;

                let mut drained: Vec<Request> = Vec::new();
                let alive = this
                    .update(cx, |this, _cx| {
                        if let Some(ep) = &this._control_endpoint {
                            while let Ok(req) = ep.receiver.try_recv() {
                                drained.push(req);
                            }
                            true
                        } else {
                            false
                        }
                    })
                    .unwrap_or(false);

                if !alive {
                    break;
                }

                for req in drained {
                    let _ = this.update(cx, |this, cx| {
                        this.handle_control_request(req, cx);
                    });
                }
            }
        });
        self._control_task = Some(task);
    }

    fn resolve_tab_query(&self, query: &str) -> Option<usize> {
        let q = query.trim();
        if let Ok(idx) = q.parse::<usize>()
            && idx < self.open_tabs.len()
        {
            return Some(idx);
        }
        self.open_tabs.iter().enumerate().find_map(|(ix, spec)| {
            match spec {
                TabSpec::CustomGroup { group_id } => {
                    if group_id == q {
                        return Some(ix);
                    }
                    let group_name = self
                        .store
                        .custom_groups
                        .iter()
                        .find(|g| &g.id == group_id)
                        .map(|g| g.name.as_str());
                    if group_name.is_some_and(|n| n.eq_ignore_ascii_case(q)) {
                        return Some(ix);
                    }
                }
                TabSpec::AutoBatch { batch_id } => {
                    if batch_id.eq_ignore_ascii_case(q) {
                        return Some(ix);
                    }
                    let display = self
                        .batches
                        .iter()
                        .find(|b| b.id == *batch_id)
                        .map(|b| b.display_name.as_str());
                    if display.is_some_and(|d| d.eq_ignore_ascii_case(q)) {
                        return Some(ix);
                    }
                }
                TabSpec::CliCustom => {
                    if q.eq_ignore_ascii_case("cli") || q.eq_ignore_ascii_case("custom") {
                        return Some(ix);
                    }
                }
            }
            None
        })
    }

    fn open_tab_with_focus(&mut self, spec: TabSpec, no_focus: bool, cx: &mut Context<Self>) -> usize {
        if let Some(pos) = self.open_tabs.iter().position(|t| t == &spec) {
            if !no_focus {
                self.activate_tab(pos, cx);
            }
            pos
        } else {
            self.open_tabs.push(spec);
            let idx = self.open_tabs.len() - 1;
            if no_focus {
                self.persist_tabs();
                cx.notify();
            } else {
                self.activate_tab(idx, cx);
            }
            idx
        }
    }

    fn known_repo_paths(&self) -> Vec<PathBuf> {
        let mut out = Vec::new();
        for batch in &self.batches {
            for repo in &batch.repos {
                out.push(repo.path.clone());
            }
        }
        for group in &self.store.custom_groups {
            for p in &group.repo_paths {
                out.push(p.clone());
            }
        }
        out
    }

    fn group_summary_json(&self, group: &CustomGroup) -> serde_json::Value {
        let tab_index = self.open_tabs.iter().position(
            |t| matches!(t, TabSpec::CustomGroup { group_id } if group_id == &group.id),
        );
        let batch = self.batches.iter().find(|b| {
            matches!(&b.origin, BatchOrigin::CustomGroup { group_id } if group_id == &group.id)
        });
        let repos_json: Vec<serde_json::Value> = group
            .repo_paths
            .iter()
            .map(|p| {
                let canon = canonical_or_raw(p);
                let live = batch.and_then(|b| {
                    b.repos
                        .iter()
                        .find(|r| canonical_or_raw(&r.path) == canon)
                });
                serde_json::json!({
                    "name": live.map(|r| r.repo_name.clone()).unwrap_or_else(|| {
                        p.file_name()
                            .map(|s| s.to_string_lossy().to_string())
                            .unwrap_or_else(|| p.display().to_string())
                    }),
                    "path": p.display().to_string(),
                    "branch": live.map(|r| r.branch.clone()),
                    "dirty_files": live.map(|r| r.files.len()),
                })
            })
            .collect();

        serde_json::json!({
            "group_id": group.id,
            "name": group.name,
            "base_dir": group.base_dir,
            "repo_count": group.repo_paths.len(),
            "repos": repos_json,
            "is_open_tab": tab_index.is_some(),
            "tab_index": tab_index,
        })
    }

    fn handle_control_request(&mut self, req: Request, cx: &mut Context<Self>) {
        let Request { command, reply } = req;

        match command {
            ControlCommand::Ping => {
                let _ = reply.send(Reply::success(serde_json::json!({
                    "status": "ok",
                    "version": VERSION,
                    "open_tabs": self.open_tabs.len(),
                    "groups": self.store.custom_groups.len(),
                })));
            }

            ControlCommand::GroupList => {
                let groups: Vec<serde_json::Value> = self
                    .store
                    .custom_groups
                    .iter()
                    .map(|g| self.group_summary_json(g))
                    .collect();
                let _ = reply.send(Reply::success(serde_json::json!({ "groups": groups })));
            }

            ControlCommand::GroupCreate {
                name,
                repos,
                scan,
                branch,
                dirty_only,
                upsert,
                open,
                no_focus,
            } => {
                let existing = self
                    .store
                    .custom_groups
                    .iter()
                    .find(|g| g.name.eq_ignore_ascii_case(&name))
                    .cloned();

                if let Some(ref ex) = existing
                    && !upsert
                {
                    let _ = reply.send(Reply::failure(format!(
                        "Group '{}' already exists (group_id: {}). Pass --upsert to update it or use `batchdiff group add`.",
                        ex.name, ex.id
                    )));
                    return;
                }

                let rules = self.store.auto_match_rules.clone();
                let known = self.known_repo_paths();
                let scan_clone = scan.clone();

                cx.spawn(async move |this, cx| {
                    let bg_result = cx
                        .background_executor()
                        .spawn(async move {
                            let matched = collect_filtered_repos(
                                &repos,
                                scan_clone.as_deref(),
                                branch.as_deref(),
                                dirty_only,
                                &rules,
                                &known,
                            )?;

                            let (group_id, mut final_paths, created) = if let Some(ex) = existing {
                                (ex.id, ex.repo_paths, false)
                            } else {
                                (
                                    format!("grp-{}", chrono::Utc::now().timestamp_millis()),
                                    Vec::new(),
                                    true,
                                )
                            };

                            let mut seen: HashSet<PathBuf> = final_paths
                                .iter()
                                .map(|p| canonical_or_raw(p))
                                .collect();
                            let mut added_count = 0usize;
                            for p in matched {
                                if seen.insert(p.clone()) {
                                    final_paths.push(p);
                                    added_count += 1;
                                }
                            }

                            let group = CustomGroup {
                                id: group_id,
                                name,
                                base_dir: scan_clone.map(|p| p.display().to_string()),
                                repo_paths: final_paths,
                            };
                            let batch = build_group_batch(&group);
                            Ok::<_, String>((group, batch, created, added_count))
                        })
                        .await;

                    let _ = this.update(cx, |this, cx| match bg_result {
                        Ok((group, batch, created, added_count)) => {
                            let group_id = group.id.clone();
                            let group_name = group.name.clone();
                            this.store.upsert_custom_group(group.clone());

                            let batch_pos = if let Some(pos) = this.batches.iter().position(|b| {
                                matches!(&b.origin, BatchOrigin::CustomGroup { group_id: gid } if gid == &group_id)
                            }) {
                                this.batches[pos] = batch;
                                pos
                            } else {
                                this.batches.push(batch);
                                this.batches.len() - 1
                            };

                            let spec = TabSpec::CustomGroup {
                                group_id: group_id.clone(),
                            };
                            let existing_tab = this.open_tabs.iter().position(|t| t == &spec);
                            let tab_index = if open {
                                Some(this.open_tab_with_focus(spec, no_focus, cx))
                            } else {
                                if existing_tab == Some(this.active_tab_idx) {
                                    this.select_batch(Some(batch_pos), cx);
                                } else {
                                    cx.notify();
                                }
                                existing_tab
                            };

                            let toast = if is_zh() {
                                if created {
                                    format!("已创建分组「{group_name}」")
                                } else {
                                    format!("已更新分组「{group_name}」")
                                }
                            } else if created {
                                format!("Created group \"{group_name}\"")
                            } else {
                                format!("Updated group \"{group_name}\"")
                            };
                            this.set_toast(toast, cx);

                            let mut summary = this.group_summary_json(&group);
                            if let Some(obj) = summary.as_object_mut() {
                                obj.insert("created".into(), serde_json::json!(created));
                                obj.insert("added_count".into(), serde_json::json!(added_count));
                                obj.insert("tab_index".into(), serde_json::json!(tab_index));
                            }
                            let _ = reply.send(Reply::success(summary));
                        }
                        Err(err) => {
                            let _ = reply.send(Reply::failure(err));
                        }
                    });
                })
                .detach();
            }

            ControlCommand::GroupAdd {
                group: group_query,
                repos,
                scan,
                branch,
                dirty_only,
            } => {
                let Some(existing) = find_group(&self.store.custom_groups, &group_query).cloned()
                else {
                    let _ = reply.send(Reply::failure(format!(
                        "Group '{group_query}' not found. Run `batchdiff group list` to inspect existing groups."
                    )));
                    return;
                };

                let rules = self.store.auto_match_rules.clone();
                let known = self.known_repo_paths();

                cx.spawn(async move |this, cx| {
                    let bg_result = cx
                        .background_executor()
                        .spawn(async move {
                            let matched = collect_filtered_repos(
                                &repos,
                                scan.as_deref(),
                                branch.as_deref(),
                                dirty_only,
                                &rules,
                                &known,
                            )?;
                            let mut updated = existing;
                            let mut seen: HashSet<PathBuf> = updated
                                .repo_paths
                                .iter()
                                .map(|p| canonical_or_raw(p))
                                .collect();
                            let mut added: Vec<String> = Vec::new();
                            for p in matched {
                                if seen.insert(p.clone()) {
                                    added.push(p.display().to_string());
                                    updated.repo_paths.push(p);
                                }
                            }
                            let batch = build_group_batch(&updated);
                            Ok::<_, String>((updated, batch, added))
                        })
                        .await;

                    let _ = this.update(cx, |this, cx| match bg_result {
                        Ok((updated, batch, added)) => {
                            let group_id = updated.id.clone();
                            let group_name = updated.name.clone();
                            this.store.upsert_custom_group(updated.clone());

                            let batch_pos = if let Some(pos) = this.batches.iter().position(|b| {
                                matches!(&b.origin, BatchOrigin::CustomGroup { group_id: gid } if gid == &group_id)
                            }) {
                                this.batches[pos] = batch;
                                pos
                            } else {
                                this.batches.push(batch);
                                this.batches.len() - 1
                            };

                            let is_active_tab = this
                                .open_tabs
                                .get(this.active_tab_idx)
                                .is_some_and(|t| {
                                    matches!(t, TabSpec::CustomGroup { group_id: gid } if gid == &group_id)
                                });
                            if is_active_tab {
                                this.select_batch(Some(batch_pos), cx);
                            } else {
                                cx.notify();
                            }

                            let n = added.len();
                            this.set_toast(
                                if is_zh() {
                                    format!("已向「{group_name}」添加 {n} 个仓库")
                                } else {
                                    format!("Added {n} repo(s) to \"{group_name}\"")
                                },
                                cx,
                            );

                            let mut summary = this.group_summary_json(&updated);
                            if let Some(obj) = summary.as_object_mut() {
                                obj.insert("added".into(), serde_json::json!(added));
                            }
                            let _ = reply.send(Reply::success(summary));
                        }
                        Err(err) => {
                            let _ = reply.send(Reply::failure(err));
                        }
                    });
                })
                .detach();
            }

            ControlCommand::GroupRemove {
                group: group_query,
                repos,
                branch,
            } => {
                let Some(existing) = find_group(&self.store.custom_groups, &group_query).cloned()
                else {
                    let _ = reply.send(Reply::failure(format!(
                        "Group '{group_query}' not found."
                    )));
                    return;
                };

                // Snapshot known repo display names & branches from the loaded batch (if any)
                let known_meta: Vec<(PathBuf, String, String)> = self
                    .batches
                    .iter()
                    .find(|b| {
                        matches!(&b.origin, BatchOrigin::CustomGroup { group_id } if group_id == &existing.id)
                    })
                    .map(|b| {
                        b.repos
                            .iter()
                            .map(|r| (canonical_or_raw(&r.path), r.repo_name.clone(), r.branch.clone()))
                            .collect()
                    })
                    .unwrap_or_default();

                cx.spawn(async move |this, cx| {
                    let (updated, batch, removed) = cx
                        .background_executor()
                        .spawn(async move {
                            let mut target_paths: HashSet<PathBuf> = HashSet::new();
                            let mut target_names: Vec<String> = Vec::new();
                            for raw in &repos {
                                let p = Path::new(raw);
                                if let Ok((root, _)) = resolve_git_target(p) {
                                    target_paths.insert(canonical_or_raw(&root));
                                } else {
                                    let canon = canonical_or_raw(p);
                                    if canon.exists() {
                                        target_paths.insert(canon);
                                    }
                                    target_names.push(raw.trim().trim_end_matches('/').to_string());
                                }
                            }

                            // If `--branch` was passed and the group batch wasn't loaded yet, inspect live branches.
                            let mut branch_by_path: std::collections::HashMap<PathBuf, String> =
                                known_meta
                                    .iter()
                                    .map(|(p, _, br)| (p.clone(), br.clone()))
                                    .collect();
                            let name_by_path: std::collections::HashMap<PathBuf, String> =
                                known_meta
                                    .into_iter()
                                    .map(|(p, name, _)| (p, name))
                                    .collect();

                            if branch.is_some() {
                                for p in &existing.repo_paths {
                                    let canon = canonical_or_raw(p);
                                    if !branch_by_path.contains_key(&canon) {
                                        let inspected = build_group_batch(&CustomGroup {
                                            id: existing.id.clone(),
                                            name: existing.name.clone(),
                                            base_dir: existing.base_dir.clone(),
                                            repo_paths: vec![p.clone()],
                                        });
                                        if let Some(r) = inspected.repos.first() {
                                            branch_by_path.insert(canon, r.branch.clone());
                                        }
                                    }
                                }
                            }

                            let mut updated = existing;
                            let mut removed: Vec<String> = Vec::new();
                            updated.repo_paths.retain(|p| {
                                let canon = canonical_or_raw(p);
                                let path_match = target_paths.contains(&canon)
                                    || target_paths.contains(p);
                                let display_name = name_by_path.get(&canon).map(|s| s.as_str());
                                let leaf_name = p.file_name().and_then(|s| s.to_str());
                                let name_match = target_names.iter().any(|q| {
                                    display_name.is_some_and(|dn| dn.eq_ignore_ascii_case(q))
                                        || leaf_name.is_some_and(|ln| ln.eq_ignore_ascii_case(q))
                                        || p.ends_with(q)
                                        || canon.ends_with(q)
                                        || p.to_string_lossy().eq_ignore_ascii_case(q)
                                });
                                let branch_match = branch.as_deref().is_some_and(|pat| {
                                    branch_by_path
                                        .get(&canon)
                                        .is_some_and(|br| matches_exclude_pattern(br, pat))
                                });

                                if path_match || name_match || branch_match {
                                    removed.push(p.display().to_string());
                                    false
                                } else {
                                    true
                                }
                            });
                            let batch = build_group_batch(&updated);
                            (updated, batch, removed)
                        })
                        .await;

                    let _ = this.update(cx, |this, cx| {
                        let group_id = updated.id.clone();
                        let group_name = updated.name.clone();
                        let removed_count = removed.len();
                        this.store.upsert_custom_group(updated.clone());

                        let batch_pos = if let Some(pos) = this.batches.iter().position(|b| {
                            matches!(&b.origin, BatchOrigin::CustomGroup { group_id: gid } if gid == &group_id)
                        }) {
                            this.batches[pos] = batch;
                            pos
                        } else {
                            this.batches.push(batch);
                            this.batches.len() - 1
                        };

                        let is_active_tab = this
                            .open_tabs
                            .get(this.active_tab_idx)
                            .is_some_and(|t| {
                                matches!(t, TabSpec::CustomGroup { group_id: gid } if gid == &group_id)
                            });
                        if is_active_tab {
                            this.select_batch(Some(batch_pos), cx);
                        } else {
                            cx.notify();
                        }

                        if removed_count > 0 {
                            this.set_toast(
                                if is_zh() {
                                    format!("已从「{group_name}」移除 {removed_count} 个仓库")
                                } else {
                                    format!("Removed {removed_count} repo(s) from \"{group_name}\"")
                                },
                                cx,
                            );
                        }

                        let mut summary = this.group_summary_json(&updated);
                        if let Some(obj) = summary.as_object_mut() {
                            obj.insert("removed".into(), serde_json::json!(removed));
                            obj.insert("removed_count".into(), serde_json::json!(removed_count));
                        }
                        let _ = reply.send(Reply::success(summary));
                    });
                })
                .detach();
            }

            ControlCommand::GroupRename {
                group: group_query,
                name: new_name,
            } => {
                let Some(mut target) = find_group(&self.store.custom_groups, &group_query).cloned()
                else {
                    let _ = reply.send(Reply::failure(format!(
                        "Group '{group_query}' not found."
                    )));
                    return;
                };
                if self
                    .store
                    .custom_groups
                    .iter()
                    .any(|g| g.id != target.id && g.name.eq_ignore_ascii_case(&new_name))
                {
                    let _ = reply.send(Reply::failure(format!(
                        "Another group named '{new_name}' already exists."
                    )));
                    return;
                }
                target.name = new_name.clone();
                let group_id = target.id.clone();
                self.store.upsert_custom_group(target.clone());
                if let Some(batch) = self.batches.iter_mut().find(|b| {
                    matches!(&b.origin, BatchOrigin::CustomGroup { group_id: gid } if gid == &group_id)
                }) {
                    batch.display_name = new_name;
                }
                cx.notify();
                let _ = reply.send(Reply::success(self.group_summary_json(&target)));
            }

            ControlCommand::GroupDelete { group: group_query } => {
                let Some(target) = find_group(&self.store.custom_groups, &group_query).cloned()
                else {
                    let _ = reply.send(Reply::failure(format!(
                        "Group '{group_query}' not found."
                    )));
                    return;
                };
                self.delete_custom_group(&target.id, cx);
                let _ = reply.send(Reply::success(serde_json::json!({
                    "deleted": true,
                    "group_id": target.id,
                    "name": target.name,
                })));
            }

            ControlCommand::TabList => {
                let scope = self.diff_scope;
                let tabs: Vec<serde_json::Value> = self
                    .open_tabs
                    .iter()
                    .enumerate()
                    .map(|(ix, spec)| {
                        let batch = self
                            .resolve_tab_batch_idx(spec)
                            .and_then(|bi| self.batches.get(bi));
                        let (kind, id, title) = match spec {
                            TabSpec::AutoBatch { batch_id } => (
                                "auto_batch",
                                batch_id.clone(),
                                batch
                                    .map(|b| b.display_name.clone())
                                    .unwrap_or_else(|| batch_id.clone()),
                            ),
                            TabSpec::CustomGroup { group_id } => (
                                "custom_group",
                                group_id.clone(),
                                self.store
                                    .custom_groups
                                    .iter()
                                    .find(|g| &g.id == group_id)
                                    .map(|g| g.name.clone())
                                    .unwrap_or_else(|| group_id.clone()),
                            ),
                            TabSpec::CliCustom => (
                                "custom",
                                "cli".to_string(),
                                batch
                                    .map(|b| b.display_name.clone())
                                    .unwrap_or_else(|| "Custom".to_string()),
                            ),
                        };
                        serde_json::json!({
                            "index": ix,
                            "kind": kind,
                            "id": id,
                            "title": title,
                            "active": ix == self.active_tab_idx,
                            "repo_count": batch.map(|b| b.total_repo_count()).unwrap_or(0),
                            "file_count": batch.map(|b| b.file_count(scope)).unwrap_or(0),
                        })
                    })
                    .collect();

                let _ = reply.send(Reply::success(serde_json::json!({
                    "active_tab_index": self.active_tab_idx,
                    "tabs": tabs,
                })));
            }

            ControlCommand::TabOpen {
                group,
                batch,
                no_focus,
            } => {
                if let Some(group_query) = group {
                    let Some(target) =
                        find_group(&self.store.custom_groups, &group_query).cloned()
                    else {
                        let _ = reply.send(Reply::failure(format!(
                            "Group '{group_query}' not found."
                        )));
                        return;
                    };
                    let group_id = target.id.clone();
                    let group_name = target.name.clone();
                    let already_loaded = self.batches.iter().any(|b| {
                        matches!(&b.origin, BatchOrigin::CustomGroup { group_id: gid } if gid == &group_id)
                    });

                    if already_loaded {
                        let tab_index = self.open_tab_with_focus(
                            TabSpec::CustomGroup {
                                group_id: group_id.clone(),
                            },
                            no_focus,
                            cx,
                        );
                        let _ = reply.send(Reply::success(serde_json::json!({
                            "tab_index": tab_index,
                            "active": tab_index == self.active_tab_idx,
                            "kind": "custom_group",
                            "id": group_id,
                            "title": group_name,
                        })));
                    } else {
                        cx.spawn(async move |this, cx| {
                            let built = cx
                                .background_executor()
                                .spawn(async move { build_group_batch(&target) })
                                .await;
                            let _ = this.update(cx, |this, cx| {
                                this.batches.push(built);
                                let tab_index = this.open_tab_with_focus(
                                    TabSpec::CustomGroup {
                                        group_id: group_id.clone(),
                                    },
                                    no_focus,
                                    cx,
                                );
                                let _ = reply.send(Reply::success(serde_json::json!({
                                    "tab_index": tab_index,
                                    "active": tab_index == this.active_tab_idx,
                                    "kind": "custom_group",
                                    "id": group_id,
                                    "title": group_name,
                                })));
                            });
                        })
                        .detach();
                    }
                    return;
                }

                if let Some(batch_query) = batch {
                    let q = batch_query.trim();
                    let found = self
                        .batches
                        .iter()
                        .find(|b| {
                            b.origin == BatchOrigin::AutoIteration
                                && (b.id.eq_ignore_ascii_case(q)
                                    || b.display_name.eq_ignore_ascii_case(q))
                        })
                        .map(|b| (b.id.clone(), b.display_name.clone()));

                    let Some((batch_id, title)) = found else {
                        let _ = reply.send(Reply::failure(format!(
                            "Auto-matched batch '{batch_query}' not found."
                        )));
                        return;
                    };
                    let tab_index = self.open_tab_with_focus(
                        TabSpec::AutoBatch {
                            batch_id: batch_id.clone(),
                        },
                        no_focus,
                        cx,
                    );
                    let _ = reply.send(Reply::success(serde_json::json!({
                        "tab_index": tab_index,
                        "active": tab_index == self.active_tab_idx,
                        "kind": "auto_batch",
                        "id": batch_id,
                        "title": title,
                    })));
                    return;
                }

                let _ = reply.send(Reply::failure("Either --group or --batch is required."));
            }

            ControlCommand::TabFocus { tab } => {
                let Some(idx) = self.resolve_tab_query(&tab) else {
                    let _ = reply.send(Reply::failure(format!(
                        "Tab '{tab}' not found. Run `batchdiff tab list` to inspect open tabs."
                    )));
                    return;
                };
                self.activate_tab(idx, cx);
                let _ = reply.send(Reply::success(serde_json::json!({
                    "tab_index": idx,
                    "active": true,
                })));
            }

            ControlCommand::TabClose { tab } => {
                let Some(idx) = self.resolve_tab_query(&tab) else {
                    let _ = reply.send(Reply::failure(format!("Tab '{tab}' not found.")));
                    return;
                };
                self.close_tab(idx, cx);
                let _ = reply.send(Reply::success(serde_json::json!({
                    "closed_index": idx,
                    "remaining_tabs": self.open_tabs.len(),
                })));
            }

            ControlCommand::OpenPath {
                path,
                group,
                no_focus,
            } => {
                let existing_group = group
                    .as_deref()
                    .and_then(|q| find_group(&self.store.custom_groups, q).cloned());

                cx.spawn(async move |this, cx| {
                    let resolved = cx
                        .background_executor()
                        .spawn(async move {
                            let (repo_root, rel_file) = resolve_git_target(&path)?;
                            let group_work = if let Some(group_name_or_id) = group {
                                let mut g = existing_group.unwrap_or_else(|| CustomGroup {
                                    id: format!("grp-{}", chrono::Utc::now().timestamp_millis()),
                                    name: group_name_or_id,
                                    base_dir: None,
                                    repo_paths: Vec::new(),
                                });
                                let canon = canonical_or_raw(&repo_root);
                                if !g.repo_paths.iter().any(|p| canonical_or_raw(p) == canon) {
                                    g.repo_paths.push(canon);
                                }
                                let batch = build_group_batch(&g);
                                Some((g, batch))
                            } else {
                                None
                            };
                            Ok::<_, String>((repo_root, rel_file, group_work))
                        })
                        .await;

                    let _ = this.update(cx, |this, cx| match resolved {
                        Ok((repo_root, rel_file, Some((g, batch)))) => {
                            let group_id = g.id.clone();
                            this.store.upsert_custom_group(g);
                            if let Some(pos) = this.batches.iter().position(|b| {
                                matches!(&b.origin, BatchOrigin::CustomGroup { group_id: gid } if gid == &group_id)
                            }) {
                                this.batches[pos] = batch;
                            } else {
                                this.batches.push(batch);
                            }
                            let tab_index = this.open_tab_with_focus(
                                TabSpec::CustomGroup { group_id },
                                no_focus,
                                cx,
                            );
                            let selected_file = if !no_focus {
                                this.select_file_by_repo_path(&repo_root, rel_file.as_deref(), cx)
                            } else {
                                None
                            };
                            let _ = reply.send(Reply::success(serde_json::json!({
                                "repo_root": repo_root.display().to_string(),
                                "file": rel_file,
                                "tab_index": tab_index,
                                "selected_file": selected_file,
                            })));
                        }
                        Ok((repo_root, rel_file, None)) => {
                            let canon = canonical_or_raw(&repo_root);
                            // Prefer active batch, then any loaded batch containing this repo
                            let existing_batch_spec = this
                                .active_batch()
                                .filter(|b| {
                                    b.repos
                                        .iter()
                                        .any(|r| canonical_or_raw(&r.path) == canon)
                                })
                                .or_else(|| {
                                    this.batches.iter().find(|b| {
                                        b.repos
                                            .iter()
                                            .any(|r| canonical_or_raw(&r.path) == canon)
                                    })
                                })
                                .map(|b| match &b.origin {
                                    BatchOrigin::AutoIteration => TabSpec::AutoBatch {
                                        batch_id: b.id.clone(),
                                    },
                                    BatchOrigin::CustomGroup { group_id } => {
                                        TabSpec::CustomGroup {
                                            group_id: group_id.clone(),
                                        }
                                    }
                                    BatchOrigin::CliPaths => TabSpec::CliCustom,
                                });

                            if let Some(spec) = existing_batch_spec {
                                let tab_index = this.open_tab_with_focus(spec, no_focus, cx);
                                let selected_file = if !no_focus {
                                    this.select_file_by_repo_path(
                                        &repo_root,
                                        rel_file.as_deref(),
                                        cx,
                                    )
                                } else {
                                    None
                                };
                                let _ = reply.send(Reply::success(serde_json::json!({
                                    "repo_root": repo_root.display().to_string(),
                                    "file": rel_file,
                                    "tab_index": tab_index,
                                    "selected_file": selected_file,
                                })));
                            } else {
                                // Not in any existing batch: build/extend CliCustom batch
                                let mut cli_paths = this.cli_paths.clone();
                                if !cli_paths.iter().any(|p| canonical_or_raw(p) == canon) {
                                    cli_paths.push(canon.clone());
                                }
                                this.cli_paths = cli_paths.clone();
                                cx.spawn(async move |this, cx| {
                                    let built = cx
                                        .background_executor()
                                        .spawn(async move { build_custom_batch(&cli_paths) })
                                        .await;
                                    let _ = this.update(cx, |this, cx| {
                                        if let Some(batch) = built {
                                            if let Some(pos) = this
                                                .batches
                                                .iter()
                                                .position(|b| b.origin == BatchOrigin::CliPaths)
                                            {
                                                this.batches[pos] = batch;
                                            } else {
                                                this.batches.push(batch);
                                            }
                                            let tab_index = this.open_tab_with_focus(
                                                TabSpec::CliCustom,
                                                no_focus,
                                                cx,
                                            );
                                            let selected_file = if !no_focus {
                                                this.select_file_by_repo_path(
                                                    &repo_root,
                                                    rel_file.as_deref(),
                                                    cx,
                                                )
                                            } else {
                                                None
                                            };
                                            let _ = reply.send(Reply::success(serde_json::json!({
                                                "repo_root": repo_root.display().to_string(),
                                                "file": rel_file,
                                                "tab_index": tab_index,
                                                "selected_file": selected_file,
                                            })));
                                        } else {
                                            let _ = reply.send(Reply::failure(format!(
                                                "Failed to open repository: {}",
                                                repo_root.display()
                                            )));
                                        }
                                    });
                                })
                                .detach();
                            }
                        }
                        Err(err) => {
                            let _ = reply.send(Reply::failure(err));
                        }
                    });
                })
                .detach();
            }

            ControlCommand::Refresh => {
                self.trigger_refresh_active_batch(false, cx);
                let _ = reply.send(Reply::success(serde_json::json!({ "refreshing": true })));
            }
        }
    }

    fn select_file_by_repo_path(
        &mut self,
        repo_root: &Path,
        rel_file: Option<&str>,
        cx: &mut Context<Self>,
    ) -> Option<String> {
        let canon = canonical_or_raw(repo_root);
        let rel = rel_file?;
        let found_key: Option<FileKey> = self.active_batch().and_then(|batch| {
            batch
                .repos
                .iter()
                .find(|r| canonical_or_raw(&r.path) == canon)
                .and_then(|r| {
                    r.files
                        .iter()
                        .find(|f| f.key.rel_path == rel)
                        .map(|f| f.key.clone())
                })
        });
        if let Some(key) = found_key {
            let label = format!("{}/{}", key.repo_name, key.rel_path);
            self.closed_repos.remove(&key.repo_name);
            self.rebuild_sidebar_rows(cx);
            self.select_file(key, true, cx);
            Some(label)
        } else {
            None
        }
    }

    #[allow(dead_code)]
    pub fn bring_to_front(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        window.activate_window();
        cx.activate(true);
    }
}
