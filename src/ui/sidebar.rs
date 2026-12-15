use gpui::prelude::FluentBuilder;
use gpui::{
    Context, InteractiveElement, IntoElement, MouseButton, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, Window, div, px, svg, uniform_list,
};
use gpui_component::input::Input;

use crate::locale::t;
use crate::model::{DiffScope, FileStatus};
use crate::theme::Palette;
use crate::ui::app_view::{BatchDiffWorkspace, SidebarRow};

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
        let untracked_cnt = batch
            .map(|b| b.file_count(DiffScope::Untracked))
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
            // Sidebar Controls: Title + Stats + Scope Segmented + Filter Input + Filter Chips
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
                    // Row 1: Changed Files N | +add -del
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
                                            .child(t("Changed Files")),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(10.5))
                                            .text_color(Palette::text_muted())
                                            .child(total_files.to_string()),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(4.0))
                                    .font_family("Menlo")
                                    .text_size(px(10.5))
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
                            ),
                    )
                    // Row 2: Scope Segmented Control (Unstaged | Untracked | All)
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
                                DiffScope::Untracked,
                                untracked_cnt,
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
                                    .child(Input::new(&self.filter_input).appearance(false)),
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
                    // Row 3: Filter chips
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(4.0))
                            .child(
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
                                    .id("btn-collapse-all")
                                    .px(px(5.0))
                                    .py(px(2.0))
                                    .rounded(px(4.0))
                                    .cursor_pointer()
                                    .text_size(px(10.0))
                                    .text_color(Palette::text_dim())
                                    .hover(|s| {
                                        s.bg(Palette::row_hover())
                                            .text_color(Palette::text_secondary())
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
                                    .child(if all_collapsed {
                                        t("Expand")
                                    } else {
                                        t("Fold")
                                    }),
                            ),
                    ),
            )
            // Virtualized Multi-Repo File Tree
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .p(px(4.0))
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
                                    t("No unstaged changes in this batch.")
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

                                    range
                                        .map(|ix| {
                                            let row = &this.sidebar_rows[ix];
                                            match row {
                                                SidebarRow::RepoHeader {
                                                    repo_name,
                                                    branch,
                                                    file_count,
                                                    collapsed,
                                                    is_clean,
                                                    has_error,
                                                } => {
                                                    let rn = repo_name.clone();
                                                    let show_branch = !branch.is_empty()
                                                        && branch.to_lowercase() != batch_id;
                                                    div()
                                                        .id(SharedString::from(format!(
                                                            "repo-hdr-{ix}"
                                                        )))
                                                        .w_full()
                                                        .h(px(26.0))
                                                        .px(px(6.0))
                                                        .rounded(px(5.0))
                                                        .cursor_pointer()
                                                        .hover(|s| s.bg(Palette::row_hover()))
                                                        .flex()
                                                        .items_center()
                                                        .gap(px(5.0))
                                                        .on_click(cx.listener(
                                                            move |this, _, _, cx| {
                                                                this.toggle_repo_collapse(&rn, cx);
                                                            },
                                                        ))
                                                        .child(
                                                            div()
                                                                .w(px(12.0))
                                                                .text_size(px(10.0))
                                                                .text_color(Palette::text_dim())
                                                                .child(if *collapsed {
                                                                    "▸"
                                                                } else {
                                                                    "▾"
                                                                }),
                                                        )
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
                                                                    Palette::text_dim()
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
                                                                    .px(px(4.0))
                                                                    .rounded(px(3.0))
                                                                    .bg(Palette::input_bg())
                                                                    .text_size(px(9.0))
                                                                    .text_color(Palette::text_dim())
                                                                    .child(branch.clone()),
                                                            )
                                                        })
                                                        .child(
                                                            div()
                                                                .px(px(5.0))
                                                                .py(px(0.5))
                                                                .rounded_full()
                                                                .bg(Palette::control_bg())
                                                                .font_family("Menlo")
                                                                .text_size(px(9.5))
                                                                .text_color(if *file_count > 0 {
                                                                    Palette::text_secondary()
                                                                } else {
                                                                    Palette::text_dim()
                                                                })
                                                                .child(file_count.to_string()),
                                                        )
                                                        .into_any_element()
                                                }
                                                SidebarRow::DirHeader {
                                                    repo_name,
                                                    display_name,
                                                    full_path,
                                                    depth,
                                                    file_count,
                                                    collapsed,
                                                } => {
                                                    let rn = repo_name.clone();
                                                    let fp = full_path.clone();
                                                    let indent = 14.0 + (*depth as f32) * 12.0;
                                                    div()
                                                        .id(SharedString::from(format!(
                                                            "dir-hdr-{ix}"
                                                        )))
                                                        .w_full()
                                                        .h(px(26.0))
                                                        .pl(px(indent))
                                                        .pr(px(6.0))
                                                        .rounded(px(4.5))
                                                        .cursor_pointer()
                                                        .hover(|s| {
                                                            s.bg(Palette::row_hover())
                                                                .text_color(Palette::text_secondary())
                                                        })
                                                        .flex()
                                                        .items_center()
                                                        .gap(px(5.0))
                                                        .text_size(px(10.5))
                                                        .text_color(Palette::text_muted())
                                                        .on_click(cx.listener(
                                                            move |this, _, _, cx| {
                                                                this.toggle_dir_collapse(
                                                                    &rn, &fp, cx,
                                                                );
                                                            },
                                                        ))
                                                        .child(
                                                            div()
                                                                .w(px(11.0))
                                                                .text_size(px(9.5))
                                                                .text_color(Palette::text_dim())
                                                                .child(if *collapsed {
                                                                    "▸"
                                                                } else {
                                                                    "▾"
                                                                }),
                                                        )
                                                        .child(
                                                            div()
                                                                .flex_1()
                                                                .min_w_0()
                                                                .truncate()
                                                                .child(display_name.clone()),
                                                        )
                                                        .child(
                                                            div()
                                                                .font_family("Menlo")
                                                                .text_size(px(9.5))
                                                                .text_color(Palette::text_dim())
                                                                .flex_shrink_0()
                                                                .child(file_count.to_string()),
                                                        )
                                                        .into_any_element()
                                                }
                                                SidebarRow::FileItem { file, depth } => {
                                                    let is_sel =
                                                        selected.as_ref() == Some(&file.key);
                                                    let is_rev = this
                                                        .store
                                                        .is_reviewed(&batch_id, &file.key);
                                                    let key_click = file.key.clone();
                                                    let key_rev = file.key.clone();
                                                    let indent = 16.0 + (*depth as f32) * 12.0;
                                                    let status_color = match file.status {
                                                        FileStatus::Modified => Palette::mod_text(),
                                                        FileStatus::Untracked
                                                        | FileStatus::Added => {
                                                            Palette::untracked_text()
                                                        }
                                                        FileStatus::Deleted
                                                        | FileStatus::Unmerged => {
                                                            Palette::del_text()
                                                        }
                                                        FileStatus::Renamed
                                                        | FileStatus::Copied => {
                                                            Palette::renamed_text()
                                                        }
                                                    };

                                                    div()
                                                        .id(SharedString::from(format!(
                                                            "file-row-{ix}"
                                                        )))
                                                        .w_full()
                                                        .h(px(26.0))
                                                        .pl(px(indent))
                                                        .pr(px(6.0))
                                                        .rounded(px(5.0))
                                                        .cursor_pointer()
                                                        .relative()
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
                                                        .gap(px(6.0))
                                                        .on_click(cx.listener(
                                                            move |this, _, _, cx| {
                                                                this.select_file(
                                                                    key_click.clone(),
                                                                    false,
                                                                    cx,
                                                                );
                                                            },
                                                        ))
                                                        // Active blue vertical bar
                                                        .when(is_sel, |el| {
                                                            el.child(
                                                                div()
                                                                    .absolute()
                                                                    .left(px(3.0))
                                                                    .top(px(4.0))
                                                                    .bottom(px(4.0))
                                                                    .w(px(2.5))
                                                                    .rounded(px(2.0))
                                                                    .bg(Palette::accent()),
                                                            )
                                                        })
                                                        // Reviewed circle dot
                                                        .child(
                                                            div()
                                                                .id(SharedString::from(format!(
                                                                    "rev-dot-{ix}"
                                                                )))
                                                                .w(px(13.0))
                                                                .h(px(13.0))
                                                                .rounded_full()
                                                                .flex_shrink_0()
                                                                .border_1()
                                                                .border_color(if is_rev {
                                                                    Palette::reviewed_dot_border()
                                                                } else {
                                                                    Palette::border_strong()
                                                                })
                                                                .bg(if is_rev {
                                                                    Palette::reviewed_dot_bg()
                                                                } else {
                                                                    gpui::transparent_black()
                                                                })
                                                                .flex()
                                                                .items_center()
                                                                .justify_center()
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
                                                                .when(is_rev, |el| {
                                                                    el.child(
                                                                        svg()
                                                                            .path("icons/check.svg")
                                                                            .size(px(9.0))
                                                                            .text_color(
                                                                                Palette::text_primary(),
                                                                            ),
                                                                    )
                                                                }),
                                                        )
                                                        // File name
                                                        .child(
                                                            div()
                                                                .flex_1()
                                                                .min_w_0()
                                                                .truncate()
                                                                .text_size(px(11.5))
                                                                .text_color(if is_sel {
                                                                    Palette::text_primary()
                                                                } else if is_rev {
                                                                    Palette::text_dim()
                                                                } else {
                                                                    Palette::text_secondary()
                                                                })
                                                                .when(is_rev, |el| {
                                                                    el.line_through()
                                                                })
                                                                .child(file.file_name.clone()),
                                                        )
                                                        // +add / -del compact indicator
                                                        .when(file.additions > 0, |el| {
                                                            el.child(
                                                                div()
                                                                    .font_family("Menlo")
                                                                    .text_size(px(9.5))
                                                                    .text_color(Palette::add_text())
                                                                    .flex_shrink_0()
                                                                    .child(format!(
                                                                        "+{}",
                                                                        file.additions
                                                                    )),
                                                            )
                                                        })
                                                        .when(
                                                            file.additions == 0
                                                                && file.deletions > 0,
                                                            |el| {
                                                                el.child(
                                                                    div()
                                                                        .font_family("Menlo")
                                                                        .text_size(px(9.5))
                                                                        .text_color(
                                                                            Palette::del_text(),
                                                                        )
                                                                        .flex_shrink_0()
                                                                        .child(format!(
                                                                            "-{}",
                                                                            file.deletions
                                                                        )),
                                                                )
                                                            },
                                                        )
                                                        // Status letter tag
                                                        .child(
                                                            div()
                                                                .w(px(12.0))
                                                                .flex_shrink_0()
                                                                .font_family("Menlo")
                                                                .text_size(px(10.0))
                                                                .font_weight(
                                                                    gpui::FontWeight::BOLD,
                                                                )
                                                                .text_color(status_color)
                                                                .child(file.status.short_tag()),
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
        div()
            .id(SharedString::from(format!("sb-scope-{}", scope.label())))
            .h(px(20.0))
            .px(px(4.0))
            .rounded(px(4.0))
            .cursor_pointer()
            .flex_1()
            .min_w_0()
            .overflow_hidden()
            .flex()
            .items_center()
            .justify_center()
            .gap(px(3.0))
            .whitespace_nowrap()
            .bg(if active {
                Palette::seg_active_bg()
            } else {
                gpui::transparent_black()
            })
            .text_size(px(10.5))
            .font_weight(if active {
                gpui::FontWeight::SEMIBOLD
            } else {
                gpui::FontWeight::NORMAL
            })
            .text_color(if active {
                Palette::seg_active_text()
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
                        .text_size(px(9.5))
                        .text_color(if active {
                            Palette::accent_text()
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
