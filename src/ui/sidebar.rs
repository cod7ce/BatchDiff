use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, MouseButton, MouseDownEvent,
    ParentElement, SharedString, StatefulInteractiveElement, Styled, Window, div, px, rgba, svg,
    uniform_list,
};
use gpui_component::input::Input;
use gpui_component::tooltip::Tooltip;

use crate::locale::{is_zh, t};
use crate::model::{BranchRemoteInfo, CommittedViewMode, DiffScope, FileStatus};
use crate::theme::Palette;
use crate::ui::app_view::{BatchDiffWorkspace, SidebarRow};
use crate::ui::file_icons::render_file_type_icon;

const TREE_BASE_INDENT: f32 = 10.0;
const TREE_INDENT_STEP: f32 = 16.0;
const TREE_ROW_HEIGHT: f32 = 28.0;

fn render_indent_guides(depth: usize, active_innermost: bool) -> Vec<AnyElement> {
    (0..depth)
        .map(|level| {
            let x = TREE_BASE_INDENT + (level as f32) * TREE_INDENT_STEP + 7.5;
            let color = if active_innermost && level + 1 == depth {
                Palette::tree_guide_active()
            } else {
                Palette::tree_guide()
            };
            div()
                .absolute()
                .left(px(x))
                .top_0()
                .bottom_0()
                .w(px(1.0))
                .bg(color)
                .into_any_element()
        })
        .collect()
}

fn tree_status_color(status: FileStatus) -> gpui::Hsla {
    match status {
        FileStatus::Modified => Palette::tree_mod(),
        FileStatus::Added | FileStatus::Untracked => Palette::tree_add(),
        FileStatus::Deleted | FileStatus::Unmerged => Palette::tree_del(),
        FileStatus::Renamed | FileStatus::Copied => Palette::tree_ren(),
    }
}

fn dir_dot_color(status: FileStatus) -> gpui::Hsla {
    match status {
        FileStatus::Added | FileStatus::Untracked => Palette::tree_dir_dot_add(),
        FileStatus::Deleted | FileStatus::Unmerged => Palette::tree_dir_dot_del(),
        _ => Palette::tree_dir_dot_mod(),
    }
}

fn render_remote_badge(
    ix: usize,
    repo_name: &str,
    branch: &str,
    remote: &BranchRemoteInfo,
    cx: &mut Context<BatchDiffWorkspace>,
) -> Option<AnyElement> {
    let up_name = remote.upstream.as_deref().unwrap_or("upstream");
    if remote.ahead > 0 && remote.behind > 0 {
        let a = remote.ahead;
        let b = remote.behind;
        let rn_jump = repo_name.to_string();
        let tip = if is_zh() {
            format!("{up_name} · 分叉：领先 {a} / 落后 {b}（点击查看待推送提交）")
        } else {
            format!("{up_name} · Diverged: {a} ahead, {b} behind (click to view commits)")
        };
        return Some(
            div()
                .id(SharedString::from(format!("repo-ab-{ix}")))
                .px(px(5.0))
                .py(px(0.5))
                .rounded(px(4.0))
                .bg(Palette::remote_diverged_bg())
                .border_1()
                .border_color(Palette::remote_diverged_border())
                .cursor_pointer()
                .flex_shrink_0()
                .flex()
                .items_center()
                .gap(px(3.0))
                .font_family("Menlo")
                .text_size(px(9.5))
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
                .on_mouse_down(MouseButton::Left, |_, _, cx| {
                    cx.stop_propagation();
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.jump_to_repo_committed(&rn_jump, cx);
                }))
                .child(
                    div()
                        .text_color(Palette::remote_ahead_text())
                        .child(format!("↑{a}")),
                )
                .child(
                    div()
                        .text_color(Palette::remote_behind_text())
                        .child(format!("↓{b}")),
                )
                .into_any_element(),
        );
    }

    if remote.ahead > 0 {
        let a = remote.ahead;
        let rn_jump = repo_name.to_string();
        let tip = if remote.upstream.is_some() {
            if is_zh() {
                format!("{up_name} · 领先 {a} 个未推送提交（点击查看）")
            } else {
                format!("{up_name} · {a} unpushed commit(s) ahead (click to view)")
            }
        } else if is_zh() {
            format!("本地分支 {branch} · 领先主干 {a} 个未推送提交（点击查看）")
        } else {
            format!("Local branch {branch} · {a} unpushed commit(s) ahead of base (click to view)")
        };
        return Some(
            div()
                .id(SharedString::from(format!("repo-ab-{ix}")))
                .px(px(5.0))
                .py(px(0.5))
                .rounded(px(4.0))
                .bg(Palette::remote_ahead_bg())
                .border_1()
                .border_color(Palette::remote_ahead_border())
                .cursor_pointer()
                .flex_shrink_0()
                .font_family("Menlo")
                .text_size(px(9.5))
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(Palette::remote_ahead_text())
                .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
                .on_mouse_down(MouseButton::Left, |_, _, cx| {
                    cx.stop_propagation();
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.jump_to_repo_committed(&rn_jump, cx);
                }))
                .child(format!("↑{a}"))
                .into_any_element(),
        );
    }

    if remote.behind > 0 {
        let b = remote.behind;
        let tip = if is_zh() {
            format!("{up_name} · 落后远程 {b} 个提交")
        } else {
            format!("{up_name} · {b} commit(s) behind remote")
        };
        return Some(
            div()
                .id(SharedString::from(format!("repo-ab-{ix}")))
                .px(px(5.0))
                .py(px(0.5))
                .rounded(px(4.0))
                .bg(Palette::remote_behind_bg())
                .border_1()
                .border_color(Palette::remote_behind_border())
                .flex_shrink_0()
                .font_family("Menlo")
                .text_size(px(9.5))
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(Palette::remote_behind_text())
                .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
                .child(format!("↓{b}"))
                .into_any_element(),
        );
    }

    if remote.is_unpublished(branch) {
        let tip = if is_zh() {
            format!("本地分支 {branch} 尚未关联远程分支")
        } else {
            format!("Local branch {branch} has no upstream tracking branch")
        };
        return Some(
            div()
                .id(SharedString::from(format!("repo-ab-{ix}")))
                .px(px(5.0))
                .py(px(0.5))
                .rounded(px(4.0))
                .bg(Palette::remote_local_bg())
                .border_1()
                .border_color(Palette::remote_local_border())
                .flex_shrink_0()
                .text_size(px(9.0))
                .font_weight(gpui::FontWeight::MEDIUM)
                .text_color(Palette::remote_local_text())
                .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
                .child(t("Local"))
                .into_any_element(),
        );
    }

    None
}

fn render_chevron(collapsed: bool) -> impl IntoElement {
    div()
        .w(px(16.0))
        .h(px(16.0))
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_center()
        .child(
            svg()
                .path(if collapsed {
                    "icons/chevron-right.svg"
                } else {
                    "icons/chevron-down.svg"
                })
                .size(px(11.5))
                .text_color(Palette::text_muted()),
        )
}

impl BatchDiffWorkspace {
    pub fn render_sidebar(
        &mut self,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let batch = self.active_batch();
        let (total_add, total_del) = batch
            .map(|b| b.stats_in_scope(self.diff_scope))
            .unwrap_or((0, 0));
        let unstaged_cnt = batch
            .map(|b| b.file_count(DiffScope::Unstaged))
            .unwrap_or(0);
        let staged_cnt = batch
            .map(|b| b.file_count(DiffScope::Staged))
            .unwrap_or(0);
        let committed_cnt = batch
            .map(|b| b.file_count(DiffScope::Committed))
            .unwrap_or(0);
        let total_unpushed_commits: usize = batch
            .map(|b| b.repos.iter().map(|r| r.unpushed_commit_count()).sum())
            .unwrap_or(0);
        let all_cnt = batch.map(|b| b.file_count(DiffScope::All)).unwrap_or(0);
        let total_files = self.total_matching_files;
        let row_count = self.sidebar_rows.len();
        let all_collapsed = batch
            .map(|b| {
                !b.repos.is_empty()
                    && b.repos
                        .iter()
                        .all(|r| self.closed_repos.contains(&r.repo_name))
            })
            .unwrap_or(false);
        let fold_tip = if all_collapsed {
            t("Expand")
        } else {
            t("Fold")
        };

        div()
            .w(px(self.sidebar_width))
            .h_full()
            .flex_shrink_0()
            .bg(Palette::sidebar_bg())
            .border_r_1()
            .border_color(Palette::border())
            .flex()
            .flex_col()
            .overflow_hidden()
            // Top Traffic-Lights Cap + Right-Aligned Sidebar Toggle Button
            .child(
                div()
                    .h(px(38.0))
                    .w_full()
                    .pl(px(78.0)) // Native macOS traffic lights clearance
                    .pr(px(8.0))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .justify_end()
                    .child(self.render_sidebar_toggle_btn(cx)),
            )
            // Sidebar Controls: Title + Stats + Fold Icon + Scope Segmented + Filter + Chips
            .child(
                div()
                    .px(px(10.0))
                    .pt(px(4.0))
                    .pb(px(8.0))
                    .border_b_1()
                    .border_color(Palette::border_subtle())
                    .flex()
                    .flex_col()
                    .gap(px(7.0))
                    // Row 1: Files N | +add -del + Fold-all icon
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(6.0))
                                    .child(
                                        div()
                                            .text_size(px(11.5))
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(Palette::text_primary())
                                            .child(if self.diff_scope == DiffScope::Committed {
                                            t("Unpushed Changes")
                                        } else {
                                            t("Changed Files")
                                        }),
                                    )
                                    .child(
                                        div()
                                            .font_family("Menlo")
                                            .text_size(px(10.5))
                                            .text_color(Palette::text_muted())
                                            .child(total_files.to_string()),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(5.0))
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(px(4.0))
                                            .font_family("Menlo")
                                            .text_size(px(10.0))
                                            .child(
                                                div()
                                                    .text_color(Palette::add_text())
                                                    .child(format!("+{total_add}")),
                                            )
                                            .child(
                                                div()
                                                    .text_color(Palette::del_text())
                                                    .child(format!("-{total_del}")),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .id("btn-collapse-all")
                                            .w(px(20.0))
                                            .h(px(20.0))
                                            .rounded(px(5.0))
                                            .cursor_pointer()
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .hover(|s| s.bg(Palette::row_hover()))
                                            .tooltip(move |window, cx| {
                                                Tooltip::new(fold_tip).build(window, cx)
                                            })
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                if let Some(batch) = this.active_batch() {
                                                    let names: Vec<String> = batch
                                                        .repos
                                                        .iter()
                                                        .map(|r| r.repo_name.clone())
                                                        .collect();
                                                    if all_collapsed {
                                                        this.closed_repos.clear();
                                                        this.closed_dirs.clear();
                                                    } else {
                                                        for n in names {
                                                            this.closed_repos.insert(n);
                                                        }
                                                    }
                                                    this.rebuild_sidebar_rows(cx);
                                                    cx.notify();
                                                }
                                            }))
                                            .child(
                                                svg()
                                                    .path("icons/fold-all.svg")
                                                    .size(px(12.5))
                                                    .text_color(Palette::text_muted()),
                                            ),
                                    ),
                            ),
                    )
                    // Row 2: Scope Segmented Control (Unstaged | Staged | Committed | All)
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .items_center()
                            .bg(Palette::pill_track_bg())
                            .border_1()
                            .border_color(Palette::border())
                            .rounded(px(6.0))
                            .p(px(2.0))
                            .gap(px(2.0))
                            .child(self.render_sidebar_scope_btn(
                                DiffScope::Unstaged,
                                unstaged_cnt,
                                cx,
                            ))
                            .child(self.render_sidebar_scope_btn(
                                DiffScope::Staged,
                                staged_cnt,
                                cx,
                            ))
                            .child(self.render_sidebar_scope_btn(
                                DiffScope::Committed,
                                committed_cnt,
                                cx,
                            ))
                            .child(self.render_sidebar_scope_btn(
                                DiffScope::All,
                                all_cnt,
                                cx,
                            )),
                    )
                    // Row 3: Search input
                    .child(
                        div()
                            .h(px(26.0))
                            .px(px(7.0))
                            .rounded(px(6.0))
                            .bg(Palette::input_bg())
                            .border_1()
                            .border_color(Palette::border())
                            .flex()
                            .items_center()
                            .gap(px(5.0))
                            .child(
                                svg()
                                    .path("icons/search.svg")
                                    .size(px(12.0))
                                    .flex_shrink_0()
                                    .text_color(Palette::text_dim()),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .child(
                                        Input::new(&self.filter_input)
                                            .appearance(false)
                                            .px_0()
                                            .py_0()
                                            .h_full()
                                            .text_size(px(12.0)),
                                    ),
                            )
                            .child(
                                div()
                                    .px(px(4.0))
                                    .py(px(1.0))
                                    .rounded(px(3.5))
                                    .bg(Palette::control_bg())
                                    .font_family("Menlo")
                                    .text_size(px(9.0))
                                    .text_color(Palette::text_dim())
                                    .flex_shrink_0()
                                    .child("⌘K"),
                            ),
                    )
                    // Row 4: Filter chips + Committed sub-mode or Batch Stage/Unstage All
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(4.0))
                            .when(self.diff_scope == DiffScope::Committed, |el| {
                                let commits_label = if is_zh() {
                                    format!("按提交 ({total_unpushed_commits})")
                                } else {
                                    format!("Commits ({total_unpushed_commits})")
                                };
                                el.child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(4.0))
                                        .child(self.render_chip_owned(
                                            "chip-commit-mode-commits",
                                            commits_label,
                                            self.committed_view_mode == CommittedViewMode::Commits,
                                            cx.listener(|this, _, _, cx| {
                                                this.set_committed_view_mode(
                                                    CommittedViewMode::Commits,
                                                    cx,
                                                );
                                            }),
                                        ))
                                        .child(self.render_chip(
                                            "chip-commit-mode-files",
                                            t("By Files"),
                                            self.committed_view_mode == CommittedViewMode::Files,
                                            cx.listener(|this, _, _, cx| {
                                                this.set_committed_view_mode(
                                                    CommittedViewMode::Files,
                                                    cx,
                                                );
                                            }),
                                        )),
                                )
                                .child(self.render_chip(
                                    "chip-unrev-committed",
                                    t("Unreviewed"),
                                    self.unreviewed_only,
                                    cx.listener(|this, _, _, cx| {
                                        this.unreviewed_only = !this.unreviewed_only;
                                        this.rebuild_sidebar_rows(cx);
                                        cx.notify();
                                    }),
                                ))
                            })
                            .when(self.diff_scope != DiffScope::Committed, |el| {
                                el.child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(4.0))
                                        .child(self.render_chip(
                                            "chip-dirty",
                                            t("Dirty only"),
                                            self.dirty_only,
                                            cx.listener(|this, _, _, cx| {
                                                this.dirty_only = !this.dirty_only;
                                                this.store.dirty_only = this.dirty_only;
                                                this.store.save();
                                                this.rebuild_sidebar_rows(cx);
                                                cx.notify();
                                            }),
                                        ))
                                        .child(self.render_chip(
                                            "chip-unrev",
                                            t("Unreviewed"),
                                            self.unreviewed_only,
                                            cx.listener(|this, _, _, cx| {
                                                this.unreviewed_only = !this.unreviewed_only;
                                                this.rebuild_sidebar_rows(cx);
                                                cx.notify();
                                            }),
                                        )),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(3.0))
                                        .when(
                                            self.diff_scope == DiffScope::Unstaged
                                                && unstaged_cnt > 0,
                                            |el| {
                                                el.child(
                                                    div()
                                                        .id("btn-stage-all-batch")
                                                        .px(px(6.0))
                                                        .py(px(2.0))
                                                        .rounded(px(4.0))
                                                        .cursor_pointer()
                                                        .text_size(px(10.0))
                                                        .text_color(Palette::add_text())
                                                        .hover(|s| s.bg(Palette::add_row_bg()))
                                                        .on_click(cx.listener(|this, _, _, cx| {
                                                            this.stage_all_in_batch(cx);
                                                        }))
                                                        .child(t("Stage All")),
                                                )
                                            },
                                        )
                                        .when(
                                            self.diff_scope == DiffScope::Staged && staged_cnt > 0,
                                            |el| {
                                                el.child(
                                                    div()
                                                        .id("btn-unstage-all-batch")
                                                        .px(px(6.0))
                                                        .py(px(2.0))
                                                        .rounded(px(4.0))
                                                        .cursor_pointer()
                                                        .text_size(px(10.0))
                                                        .text_color(Palette::text_muted())
                                                        .hover(|s| {
                                                            s.bg(Palette::row_hover())
                                                                .text_color(Palette::text_primary())
                                                        })
                                                        .on_click(cx.listener(|this, _, _, cx| {
                                                            this.unstage_all_in_batch(cx);
                                                        }))
                                                        .child(t("Unstage All")),
                                                )
                                            },
                                        ),
                                )
                            }),
                    ),
            )
            // Virtualized Multi-Repo File Tree (Option A aesthetic)
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .px(px(6.0))
                    .py(px(6.0))
                    .when(row_count == 0, |el| {
                        el.child(
                            div()
                                .p(px(14.0))
                                .text_size(px(11.5))
                                .text_color(Palette::text_dim())
                                .child(if self.is_scanning {
                                    t("Scanning ~/.t3/worktrees…")
                                } else if !self.filter_query.is_empty() {
                                    t("No matching files in current batch.")
                                } else if self.unreviewed_only {
                                    t("All changed files in this batch are reviewed!")
                                } else {
                                    match self.diff_scope {
                                        DiffScope::Unstaged => {
                                            t("No unstaged changes in this batch.")
                                        }
                                        DiffScope::Staged => t("No staged changes in this batch."),
                                        DiffScope::Committed => {
                                            t("No unpushed commits in this batch.")
                                        }
                                        DiffScope::All => t("No changes in this batch."),
                                    }
                                }),
                        )
                    })
                    .when(row_count > 0, |el| {
                        el.child(
                            uniform_list(
                                "sidebar-tree-list",
                                row_count,
                                cx.processor(|this, range: std::ops::Range<usize>, _window, cx| {
                                    let batch_id = this
                                        .active_batch()
                                        .map(|b| b.id.clone())
                                        .unwrap_or_default();
                                    let selected = this.selected_key.clone();
                                    let selected_commit = this.selected_commit_hash.clone();
                                    let selected_dir: Option<(String, String)> =
                                        selected.as_ref().map(|k| {
                                            let (dir, _) = crate::git::split_rel_path(&k.rel_path);
                                            (k.repo_name.clone(), dir)
                                        });
                                    let scope = this.diff_scope;

                                    range
                                        .map(|ix| {
                                            let row = &this.sidebar_rows[ix];
                                            match row {
                                                SidebarRow::RepoHeader {
                                                    repo_name,
                                                    repo_path,
                                                    branch,
                                                    remote,
                                                    file_count,
                                                    has_unstaged,
                                                    has_staged,
                                                    collapsed,
                                                    is_clean,
                                                    has_error,
                                                } => {
                                                    let rn = repo_name.clone();
                                                    let rn_ctx = repo_name.clone();
                                                    let rp_ctx = repo_path.clone();
                                                    let rn_stage = repo_name.clone();
                                                    let rp_stage = repo_path.clone();
                                                    let is_repo_fetching =
                                                        this.fetching_repos.contains(repo_path);
                                                    let remote_badge = if is_repo_fetching {
                                                        None
                                                    } else {
                                                        render_remote_badge(
                                                            ix, repo_name, branch, remote, cx,
                                                        )
                                                    };
                                                    let row_group = SharedString::from(format!(
                                                        "repo-row-{ix}"
                                                    ));
                                                    let repo_stage_action: Option<bool> =
                                                        match scope {
                                                            DiffScope::Unstaged
                                                                if *has_unstaged =>
                                                            {
                                                                Some(true)
                                                            }
                                                            DiffScope::Staged if *has_staged => {
                                                                Some(false)
                                                            }
                                                            DiffScope::All if *has_unstaged => {
                                                                Some(true)
                                                            }
                                                            DiffScope::All if *has_staged => {
                                                                Some(false)
                                                            }
                                                            _ => None,
                                                        };
                                                    let show_branch = !branch.is_empty()
                                                        && branch.to_lowercase() != batch_id;

                                                    div()
                                                        .id(SharedString::from(format!(
                                                            "repo-hdr-{ix}"
                                                        )))
                                                        .group(row_group.clone())
                                                        .w_full()
                                                        .h(px(TREE_ROW_HEIGHT))
                                                        .pl(px(6.0))
                                                        .pr(px(8.0))
                                                        .rounded(px(7.0))
                                                        .cursor_pointer()
                                                        .hover(|s| s.bg(Palette::row_hover()))
                                                        .flex()
                                                        .items_center()
                                                        .gap(px(4.0))
                                                        .on_click(cx.listener(
                                                            move |this, _, _, cx| {
                                                                this.repo_context_menu = None;
                                                                this.toggle_repo_collapse(&rn, cx);
                                                            },
                                                        ))
                                                        .on_mouse_down(
                                                            MouseButton::Right,
                                                            cx.listener(move |this,
                                                                              ev: &MouseDownEvent,
                                                                              _,
                                                                              cx| {
                                                                cx.stop_propagation();
                                                                this.tab_context_menu = None;
                                                                this.repo_context_menu = Some((
                                                                    rn_ctx.clone(),
                                                                    rp_ctx.clone(),
                                                                    ev.position,
                                                                ));
                                                                cx.notify();
                                                            }),
                                                        )
                                                        .child(render_chevron(*collapsed))
                                                        .child(
                                                            div()
                                                                .flex_1()
                                                                .min_w_0()
                                                                .truncate()
                                                                .text_size(px(11.5))
                                                                .font_weight(
                                                                    gpui::FontWeight::SEMIBOLD,
                                                                )
                                                                .text_color(if *has_error {
                                                                    Palette::del_text()
                                                                } else if *is_clean {
                                                                    Palette::text_muted()
                                                                } else {
                                                                    Palette::text_primary()
                                                                })
                                                                .child(repo_name.clone()),
                                                        )
                                                        .when(*has_error, |el| {
                                                            el.child(
                                                                div()
                                                                    .px(px(4.0))
                                                                    .rounded(px(3.0))
                                                                    .bg(Palette::del_row_bg())
                                                                    .text_size(px(9.5))
                                                                    .font_weight(
                                                                        gpui::FontWeight::BOLD,
                                                                    )
                                                                    .text_color(Palette::del_text())
                                                                    .child("!"),
                                                            )
                                                        })
                                                        .when(show_branch, |el| {
                                                            el.child(
                                                                div()
                                                                    .px(px(5.0))
                                                                    .py(px(0.5))
                                                                    .rounded(px(4.0))
                                                                    .bg(Palette::control_bg())
                                                                    .font_family("Menlo")
                                                                    .text_size(px(9.5))
                                                                    .text_color(Palette::text_dim())
                                                                    .flex_shrink_0()
                                                                    .child(branch.clone()),
                                                            )
                                                        })
                                                        .when_some(
                                                            repo_stage_action,
                                                            |el, is_stage| {
                                                                let tip = if is_stage {
                                                                    t("Stage all in repo")
                                                                } else {
                                                                    t("Unstage all in repo")
                                                                };
                                                                el.child(
                                                                    div()
                                                                        .id(SharedString::from(
                                                                            format!(
                                                                                "repo-stage-{ix}"
                                                                            ),
                                                                        ))
                                                                        .w(px(18.0))
                                                                        .h(px(18.0))
                                                                        .rounded(px(4.0))
                                                                        .flex_shrink_0()
                                                                        .flex()
                                                                        .items_center()
                                                                        .justify_center()
                                                                        .opacity(0.0)
                                                                        .group_hover(
                                                                            row_group.clone(),
                                                                            |s| s.opacity(1.0),
                                                                        )
                                                                        .font_family("Menlo")
                                                                        .text_size(px(11.5))
                                                                        .font_weight(
                                                                            gpui::FontWeight::BOLD,
                                                                        )
                                                                        .text_color(if is_stage {
                                                                            Palette::add_text()
                                                                        } else {
                                                                            Palette::text_muted()
                                                                        })
                                                                        .hover(|s| {
                                                                            s.bg(if is_stage {
                                                                                Palette::add_row_bg(
                                                                                )
                                                                            } else {
                                                                                Palette::control_hover()
                                                                            })
                                                                        })
                                                                        .tooltip(
                                                                            move |window, cx| {
                                                                                Tooltip::new(tip)
                                                                                    .build(
                                                                                        window, cx,
                                                                                    )
                                                                            },
                                                                        )
                                                                        .on_mouse_down(
                                                                            MouseButton::Left,
                                                                            |_, _, cx| {
                                                                                cx.stop_propagation(
                                                                                );
                                                                            },
                                                                        )
                                                                        .on_click(cx.listener(
                                                                            move |this,
                                                                                  _,
                                                                                  _,
                                                                                  cx| {
                                                                                if is_stage {
                                                                                    this.stage_repo_all(
                                                                                        rn_stage.clone(),
                                                                                        rp_stage.clone(),
                                                                                        cx,
                                                                                    );
                                                                                } else {
                                                                                    this.unstage_repo_all(
                                                                                        rn_stage.clone(),
                                                                                        rp_stage.clone(),
                                                                                        cx,
                                                                                    );
                                                                                }
                                                                            },
                                                                        ))
                                                                        .child(if is_stage {
                                                                            "+"
                                                                        } else {
                                                                            "−"
                                                                        }),
                                                                )
                                                            },
                                                        )
                                                        .when(is_repo_fetching, |el| {
                                                            el.child(
                                                                div()
                                                                    .px(px(4.5))
                                                                    .py(px(0.5))
                                                                    .rounded(px(4.0))
                                                                    .bg(Palette::control_bg())
                                                                    .border_1()
                                                                    .border_color(Palette::border())
                                                                    .text_size(px(9.5))
                                                                    .text_color(
                                                                        Palette::accent_text(),
                                                                    )
                                                                    .flex_shrink_0()
                                                                    .child(t("Fetching…")),
                                                            )
                                                        })
                                                        .when_some(remote_badge, |el, badge| {
                                                            el.child(badge)
                                                        })
                                                        .child(
                                                            div()
                                                                .font_family("Menlo")
                                                                .text_size(px(10.5))
                                                                .text_color(if *file_count > 0 {
                                                                    Palette::text_muted()
                                                                } else {
                                                                    Palette::text_dim()
                                                                })
                                                                .when(*file_count == 0, |el| {
                                                                    el.opacity(0.55)
                                                                })
                                                                .flex_shrink_0()
                                                                .child(file_count.to_string()),
                                                        )
                                                        .into_any_element()
                                                }
                                                SidebarRow::CommitHeader {
                                                    repo_name,
                                                    hash,
                                                    short_hash,
                                                    subject,
                                                    file_count,
                                                    collapsed,
                                                } => {
                                                    let rn = repo_name.clone();
                                                    let h_click = hash.clone();
                                                    let is_active_commit =
                                                        selected_commit.as_deref()
                                                            == Some(hash.as_str());
                                                    let tip = format!("{short_hash} · {subject}");

                                                    div()
                                                        .id(SharedString::from(format!(
                                                            "commit-hdr-{ix}"
                                                        )))
                                                        .w_full()
                                                        .h(px(TREE_ROW_HEIGHT))
                                                        .pl(px(TREE_BASE_INDENT + 4.0))
                                                        .pr(px(8.0))
                                                        .rounded(px(7.0))
                                                        .cursor_pointer()
                                                        .bg(if is_active_commit {
                                                            Palette::remote_ahead_bg()
                                                        } else {
                                                            gpui::transparent_black()
                                                        })
                                                        .hover(|s| s.bg(Palette::row_hover()))
                                                        .flex()
                                                        .items_center()
                                                        .gap(px(5.0))
                                                        .tooltip(move |window, cx| {
                                                            Tooltip::new(tip.clone())
                                                                .build(window, cx)
                                                        })
                                                        .on_click(cx.listener(
                                                            move |this, _, _, cx| {
                                                                this.toggle_commit_collapse(
                                                                    &rn, &h_click, cx,
                                                                );
                                                            },
                                                        ))
                                                        .child(render_chevron(*collapsed))
                                                        .child(
                                                            div()
                                                                .w(px(7.0))
                                                                .h(px(7.0))
                                                                .rounded_full()
                                                                .border_1()
                                                                .border_color(
                                                                    Palette::remote_ahead_text(),
                                                                )
                                                                .flex_shrink_0(),
                                                        )
                                                        .child(
                                                            div()
                                                                .font_family("Menlo")
                                                                .text_size(px(10.0))
                                                                .font_weight(
                                                                    gpui::FontWeight::SEMIBOLD,
                                                                )
                                                                .text_color(
                                                                    Palette::remote_ahead_text(),
                                                                )
                                                                .flex_shrink_0()
                                                                .child(short_hash.clone()),
                                                        )
                                                        .child(
                                                            div()
                                                                .flex_1()
                                                                .min_w_0()
                                                                .truncate()
                                                                .text_size(px(11.0))
                                                                .text_color(Palette::text_body())
                                                                .child(subject.clone()),
                                                        )
                                                        .child(
                                                            div()
                                                                .font_family("Menlo")
                                                                .text_size(px(10.0))
                                                                .text_color(Palette::text_dim())
                                                                .flex_shrink_0()
                                                                .child(file_count.to_string()),
                                                        )
                                                        .into_any_element()
                                                }
                                                SidebarRow::DirHeader {
                                                    repo_name,
                                                    display_name,
                                                    full_path,
                                                    depth,
                                                    file_count: _,
                                                    dot_status,
                                                    collapsed,
                                                } => {
                                                    let rn = repo_name.clone();
                                                    let fp = full_path.clone();
                                                    let indent = TREE_BASE_INDENT
                                                        + (*depth as f32) * TREE_INDENT_STEP;
                                                    let segs: Vec<&str> =
                                                        display_name.split('/').collect();
                                                    let mut label_children: Vec<AnyElement> =
                                                        Vec::with_capacity(segs.len() * 2);
                                                    for (i, seg) in segs.iter().enumerate() {
                                                        if i > 0 {
                                                            label_children.push(
                                                                div()
                                                                    .px(px(2.0))
                                                                    .text_color(Palette::text_dim())
                                                                    .child("/")
                                                                    .into_any_element(),
                                                            );
                                                        }
                                                        label_children.push(
                                                            div()
                                                                .child((*seg).to_string())
                                                                .into_any_element(),
                                                        );
                                                    }

                                                    div()
                                                        .id(SharedString::from(format!(
                                                            "dir-hdr-{ix}"
                                                        )))
                                                        .relative()
                                                        .w_full()
                                                        .h(px(TREE_ROW_HEIGHT))
                                                        .pl(px(indent))
                                                        .pr(px(8.0))
                                                        .rounded(px(7.0))
                                                        .cursor_pointer()
                                                        .hover(|s| s.bg(Palette::row_hover()))
                                                        .flex()
                                                        .items_center()
                                                        .gap(px(4.0))
                                                        .font_family("Menlo")
                                                        .text_size(px(12.0))
                                                        .text_color(Palette::text_body())
                                                        .on_click(cx.listener(
                                                            move |this, _, _, cx| {
                                                                this.toggle_dir_collapse(
                                                                    &rn, &fp, cx,
                                                                );
                                                            },
                                                        ))
                                                        .children(render_indent_guides(
                                                            *depth, false,
                                                        ))
                                                        .child(render_chevron(*collapsed))
                                                        .child(
                                                            div()
                                                                .flex_1()
                                                                .min_w_0()
                                                                .overflow_hidden()
                                                                .flex()
                                                                .items_center()
                                                                .whitespace_nowrap()
                                                                .children(label_children),
                                                        )
                                                        .child(
                                                            div()
                                                                .w(px(6.0))
                                                                .h(px(6.0))
                                                                .rounded_full()
                                                                .flex_shrink_0()
                                                                .bg(dir_dot_color(*dot_status)),
                                                        )
                                                        .into_any_element()
                                                }
                                                SidebarRow::FileItem { file, depth } => {
                                                    let is_sel = selected.as_ref()
                                                        == Some(&file.key)
                                                        && selected_commit == file.commit_hash;
                                                    let is_rev = this
                                                        .store
                                                        .is_reviewed(&batch_id, &file.key);
                                                    let active_guide = *depth > 0
                                                        && file.commit_hash.is_none()
                                                        && selected_dir.as_ref().is_some_and(
                                                            |(s_repo, s_dir)| {
                                                                s_repo == &file.key.repo_name
                                                                    && s_dir == &file.dir
                                                            },
                                                        );
                                                    let row_group = SharedString::from(format!(
                                                        "file-row-grp-{ix}"
                                                    ));
                                                    let key_click = file.key.clone();
                                                    let commit_click = file.commit_hash.clone();
                                                    let key_rev = file.key.clone();
                                                    let file_for_stage = file.clone();
                                                    let (add_cnt, del_cnt) =
                                                        file.stats_for_scope(scope);
                                                    let display_status =
                                                        file.status_for_scope(scope);
                                                    let file_stage_action: Option<bool> =
                                                        match scope {
                                                            DiffScope::Unstaged
                                                                if file.can_stage() =>
                                                            {
                                                                Some(true)
                                                            }
                                                            DiffScope::Staged
                                                                if file.can_unstage() =>
                                                            {
                                                                Some(false)
                                                            }
                                                            DiffScope::All if file.can_stage() => {
                                                                Some(true)
                                                            }
                                                            DiffScope::All
                                                                if file.can_unstage() =>
                                                            {
                                                                Some(false)
                                                            }
                                                            _ => None,
                                                        };
                                                    let indent = TREE_BASE_INDENT
                                                        + (*depth as f32) * TREE_INDENT_STEP
                                                        + 4.0;
                                                    let status_color =
                                                        tree_status_color(display_status);
                                                    let rev_tip = if is_rev {
                                                        t("✓ Reviewed")
                                                    } else {
                                                        t("○ Reviewed")
                                                    };

                                                    div()
                                                        .id(SharedString::from(format!(
                                                            "file-row-{ix}"
                                                        )))
                                                        .group(row_group.clone())
                                                        .relative()
                                                        .w_full()
                                                        .h(px(TREE_ROW_HEIGHT))
                                                        .pl(px(indent))
                                                        .pr(px(8.0))
                                                        .rounded(px(7.0))
                                                        .cursor_pointer()
                                                        .bg(if is_sel {
                                                            Palette::row_selected()
                                                        } else {
                                                            gpui::transparent_black()
                                                        })
                                                        .hover(|s| {
                                                            s.bg(if is_sel {
                                                                Palette::row_selected()
                                                            } else {
                                                                Palette::row_hover()
                                                            })
                                                        })
                                                        .flex()
                                                        .items_center()
                                                        .gap(px(7.0))
                                                        .on_click(cx.listener(
                                                            move |this, _, _, cx| {
                                                                this.select_file_with_commit(
                                                                    key_click.clone(),
                                                                    commit_click.clone(),
                                                                    false,
                                                                    cx,
                                                                );
                                                            },
                                                        ))
                                                        .children(render_indent_guides(
                                                            *depth,
                                                            active_guide,
                                                        ))
                                                        // File-type icon slot (click to toggle reviewed; shows green ✓ badge when reviewed)
                                                        .child(
                                                            div()
                                                                .id(SharedString::from(format!(
                                                                    "rev-icon-{ix}"
                                                                )))
                                                                .relative()
                                                                .w(px(16.0))
                                                                .h(px(16.0))
                                                                .flex_shrink_0()
                                                                .flex()
                                                                .items_center()
                                                                .justify_center()
                                                                .tooltip(move |window, cx| {
                                                                    Tooltip::new(rev_tip)
                                                                        .build(window, cx)
                                                                })
                                                                .on_mouse_down(
                                                                    MouseButton::Left,
                                                                    |_, _, cx| {
                                                                        cx.stop_propagation();
                                                                    },
                                                                )
                                                                .on_click(cx.listener(
                                                                    move |this, _, _, cx| {
                                                                        this.toggle_reviewed_for(
                                                                            key_rev.clone(),
                                                                            cx,
                                                                        );
                                                                    },
                                                                ))
                                                                .child(
                                                                    div()
                                                                        .flex()
                                                                        .items_center()
                                                                        .justify_center()
                                                                        .when(is_rev, |el| {
                                                                            el.opacity(0.45)
                                                                        })
                                                                        .child(
                                                                            render_file_type_icon(
                                                                                &file.file_name,
                                                                            ),
                                                                        ),
                                                                )
                                                                .when(is_rev, |el| {
                                                                    el.child(
                                                                        div()
                                                                            .absolute()
                                                                            .right(px(-2.0))
                                                                            .bottom(px(-2.0))
                                                                            .w(px(9.0))
                                                                            .h(px(9.0))
                                                                            .rounded_full()
                                                                            .bg(Palette::reviewed_dot_border())
                                                                            .flex()
                                                                            .items_center()
                                                                            .justify_center()
                                                                            .child(
                                                                                svg()
                                                                                    .path(
                                                                                        "icons/check.svg",
                                                                                    )
                                                                                    .size(px(6.5))
                                                                                    .text_color(
                                                                                        rgba(
                                                                                            0x052e16ff,
                                                                                        ),
                                                                                    ),
                                                                            ),
                                                                    )
                                                                }),
                                                        )
                                                        // Git-status colored monospace filename
                                                        .child(
                                                            div()
                                                                .flex_1()
                                                                .min_w_0()
                                                                .truncate()
                                                                .font_family("Menlo")
                                                                .text_size(px(12.0))
                                                                .text_color(status_color)
                                                                .when(is_rev, |el| {
                                                                    el.opacity(0.45)
                                                                        .line_through()
                                                                })
                                                                .child(if file.commit_hash.is_some() {
                                                                    file.key.rel_path.clone()
                                                                } else {
                                                                    file.file_name.clone()
                                                                }),
                                                        )
                                                        // Hover / Selected-only diff stats + quick Stage/Unstage
                                                        .child(
                                                            div()
                                                                .flex()
                                                                .items_center()
                                                                .gap(px(4.0))
                                                                .flex_shrink_0()
                                                                .opacity(if is_sel {
                                                                    0.92
                                                                } else {
                                                                    0.0
                                                                })
                                                                .group_hover(
                                                                    row_group.clone(),
                                                                    |s| s.opacity(0.95),
                                                                )
                                                                .when(add_cnt > 0, |el| {
                                                                    el.child(
                                                                        div()
                                                                            .font_family("Menlo")
                                                                            .text_size(px(9.5))
                                                                            .text_color(
                                                                                Palette::tree_add(),
                                                                            )
                                                                            .child(format!(
                                                                                "+{add_cnt}"
                                                                            )),
                                                                    )
                                                                })
                                                                .when(del_cnt > 0, |el| {
                                                                    el.child(
                                                                        div()
                                                                            .font_family("Menlo")
                                                                            .text_size(px(9.5))
                                                                            .text_color(
                                                                                Palette::tree_del(),
                                                                            )
                                                                            .child(format!(
                                                                                "-{del_cnt}"
                                                                            )),
                                                                    )
                                                                })
                                                                .when_some(
                                                                    file_stage_action,
                                                                    |el, is_stage| {
                                                                        let tip = if is_stage {
                                                                            t("Stage file")
                                                                        } else {
                                                                            t("Unstage file")
                                                                        };
                                                                        el.child(
                                                                            div()
                                                                                .id(
                                                                                    SharedString::from(
                                                                                        format!(
                                                                                            "file-stage-{ix}"
                                                                                        ),
                                                                                    ),
                                                                                )
                                                                                .w(px(16.0))
                                                                                .h(px(16.0))
                                                                                .rounded(px(4.0))
                                                                                .flex_shrink_0()
                                                                                .flex()
                                                                                .items_center()
                                                                                .justify_center()
                                                                                .font_family(
                                                                                    "Menlo",
                                                                                )
                                                                                .text_size(px(11.0))
                                                                                .font_weight(
                                                                                    gpui::FontWeight::BOLD,
                                                                                )
                                                                                .text_color(
                                                                                    if is_stage {
                                                                                        Palette::tree_add()
                                                                                    } else {
                                                                                        Palette::text_muted()
                                                                                    },
                                                                                )
                                                                                .hover(|s| {
                                                                                    s.bg(
                                                                                        if is_stage {
                                                                                            Palette::add_row_bg()
                                                                                        } else {
                                                                                            Palette::control_hover()
                                                                                        },
                                                                                    )
                                                                                })
                                                                                .tooltip(
                                                                                    move |window,
                                                                                          cx| {
                                                                                        Tooltip::new(
                                                                                            tip,
                                                                                        )
                                                                                        .build(
                                                                                            window,
                                                                                            cx,
                                                                                        )
                                                                                    },
                                                                                )
                                                                                .on_mouse_down(
                                                                                    MouseButton::Left,
                                                                                    |_, _, cx| {
                                                                                        cx.stop_propagation();
                                                                                    },
                                                                                )
                                                                                .on_click(
                                                                                    cx.listener(
                                                                                        move |this,
                                                                                              _,
                                                                                              _,
                                                                                              cx| {
                                                                                            if is_stage {
                                                                                                this.stage_file_item(
                                                                                                    file_for_stage.clone(),
                                                                                                    cx,
                                                                                                );
                                                                                            } else {
                                                                                                this.unstage_file_item(
                                                                                                    file_for_stage.clone(),
                                                                                                    cx,
                                                                                                );
                                                                                            }
                                                                                        },
                                                                                    ),
                                                                                )
                                                                                .child(
                                                                                    if is_stage {
                                                                                        "+"
                                                                                    } else {
                                                                                        "−"
                                                                                    },
                                                                                ),
                                                                        )
                                                                    },
                                                                ),
                                                        )
                                                        // Rightmost status letter (A / M / D / R / ?)
                                                        .child(
                                                            div()
                                                                .w(px(12.0))
                                                                .flex_shrink_0()
                                                                .flex()
                                                                .justify_end()
                                                                .font_family("Menlo")
                                                                .text_size(px(11.5))
                                                                .font_weight(
                                                                    gpui::FontWeight::SEMIBOLD,
                                                                )
                                                                .text_color(status_color)
                                                                .child(display_status.short_tag()),
                                                        )
                                                        .into_any_element()
                                                }
                                            }
                                        })
                                        .collect()
                                }),
                            )
                            .track_scroll(self.sidebar_scroll.clone())
                            .size_full(),
                        )
                    }),
            )
    }

    fn render_sidebar_scope_btn(
        &self,
        scope: DiffScope,
        count: usize,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let active = self.diff_scope == scope;
        let show_count = scope != DiffScope::All;
        let is_committed = scope == DiffScope::Committed;
        div()
            .id(SharedString::from(format!("sb-scope-{}", scope.label())))
            .h(px(20.0))
            .px(px(3.0))
            .rounded(px(4.0))
            .cursor_pointer()
            .flex_1()
            .min_w_0()
            .overflow_hidden()
            .flex()
            .items_center()
            .justify_center()
            .gap(px(2.5))
            .whitespace_nowrap()
            .bg(if active {
                if is_committed {
                    Palette::remote_ahead_bg()
                } else {
                    Palette::seg_active_bg()
                }
            } else {
                gpui::transparent_black()
            })
            .text_size(px(10.0))
            .font_weight(if active {
                gpui::FontWeight::SEMIBOLD
            } else {
                gpui::FontWeight::NORMAL
            })
            .text_color(if active {
                if is_committed {
                    Palette::remote_ahead_text()
                } else {
                    Palette::seg_active_text()
                }
            } else if is_committed && count > 0 {
                Palette::remote_ahead_text()
            } else {
                Palette::text_muted()
            })
            .hover(|s| {
                if active {
                    s
                } else {
                    s.bg(Palette::row_hover())
                        .text_color(Palette::text_primary())
                }
            })
            .on_click(cx.listener(move |this, _, _, cx| {
                this.set_scope(scope, cx);
            }))
            .child(t(scope.label()))
            .when(show_count, |el| {
                el.child(
                    div()
                        .text_size(px(9.0))
                        .text_color(if active {
                            if is_committed {
                                Palette::remote_ahead_text()
                            } else {
                                Palette::accent_text()
                            }
                        } else {
                            Palette::text_dim()
                        })
                        .child(count.to_string()),
                )
            })
    }

    fn render_chip(
        &self,
        id: &'static str,
        label: &'static str,
        active: bool,
        on_click: impl Fn(&gpui::ClickEvent, &mut Window, &mut gpui::App) + 'static,
    ) -> impl IntoElement {
        self.render_chip_owned(id, label.to_string(), active, on_click)
    }

    fn render_chip_owned(
        &self,
        id: &'static str,
        label: String,
        active: bool,
        on_click: impl Fn(&gpui::ClickEvent, &mut Window, &mut gpui::App) + 'static,
    ) -> impl IntoElement {
        div()
            .id(id)
            .px(px(7.0))
            .py(px(2.0))
            .rounded(px(4.5))
            .cursor_pointer()
            .border_1()
            .bg(if active {
                Palette::chip_active_bg()
            } else {
                Palette::pill_track_bg()
            })
            .border_color(if active {
                Palette::chip_active_border()
            } else {
                Palette::border()
            })
            .text_size(px(10.0))
            .font_weight(if active {
                gpui::FontWeight::MEDIUM
            } else {
                gpui::FontWeight::NORMAL
            })
            .text_color(if active {
                Palette::chip_active_text()
            } else {
                Palette::text_muted()
            })
            .hover(|s| {
                if active {
                    s
                } else {
                    s.bg(Palette::row_hover())
                        .text_color(Palette::text_primary())
                }
            })
            .on_click(on_click)
            .child(label)
    }
}
