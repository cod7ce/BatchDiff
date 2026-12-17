use std::collections::HashSet;
use std::sync::Arc;

use gpui::prelude::FluentBuilder;
use gpui::{
    Bounds, Context, InteractiveElement, IntoElement, MouseButton, MouseDownEvent, ParentElement,
    Pixels, ScrollWheelEvent, SharedString, StatefulInteractiveElement, Styled, StyledText, Window,
    canvas, div, fill, point, px, size, svg, uniform_list,
};

use crate::locale::{is_zh, t};
use crate::model::{
    DiffMode, DiffScope, LineKind, MinimapMark, RenderedFileDiff, SplitCell, SplitRow, UnifiedRow,
};
use crate::syntax::WrappedDiffView;
use crate::theme::Palette;
use crate::ui::app_view::BatchDiffWorkspace;

impl BatchDiffWorkspace {
    pub fn render_diff_pane(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let selected = self.selected_file().cloned();
        let file_idx = self.selected_file_index().unwrap_or(0);
        let file_total = self.visible_files.len();
        let batch_id = self
            .active_batch()
            .map(|b| b.id.clone())
            .unwrap_or_default();

        let (branch_name, committed_base_label, ahead_count) = selected
            .as_ref()
            .and_then(|f| {
                self.active_batch().and_then(|b| {
                    b.repos.iter().find(|r| r.repo_name == f.key.repo_name).map(|r| {
                        (
                            r.branch.clone(),
                            r.committed_base_label.clone(),
                            r.remote.ahead,
                        )
                    })
                })
            })
            .unwrap_or_else(|| ("HEAD".to_string(), None, 0));
        let commit_entry = self.selected_commit_entry().cloned();

        let is_reviewed = selected
            .as_ref()
            .map(|f| self.store.is_reviewed(&batch_id, &f.key))
            .unwrap_or(false);

        let diff_arc = self.current_diff.clone();
        let row_height = (self.font_size * 1.65).round().max(18.0);
        let fallback_vp_w = {
            let win_w: f32 = window.viewport_size().width.into();
            let sb_w = if self.sidebar_collapsed {
                0.0
            } else {
                self.sidebar_width
            };
            let notes_w = if self.show_notes_panel { 300.0 } else { 0.0 };
            (win_w - sb_w - notes_w - 12.0).max(200.0)
        };

        let wrapped_arc: Option<Arc<WrappedDiffView>> = if self.soft_wrap {
            if let Some(diff) = diff_arc.as_ref() {
                let measured_w = self
                    .diff_scroll
                    .0
                    .borrow()
                    .last_item_size
                    .map(|s| f32::from(s.item.width))
                    .filter(|&w| w > 40.0)
                    .unwrap_or(fallback_vp_w);
                let code_w = match self.diff_mode {
                    DiffMode::Split => (measured_w * 0.5 - 42.0 - 16.0 - 12.0).max(80.0),
                    DiffMode::Unified => (measured_w - 40.0 - 40.0 - 18.0 - 16.0).max(80.0),
                };
                let wrap_cols =
                    ((code_w - 6.0) / (self.font_size * 0.62)).floor().max(16.0) as usize;
                let cache_key = (Arc::as_ptr(diff) as usize, self.diff_mode, wrap_cols);
                if let Some((k, cached)) = &self.wrapped_cache
                    && *k == cache_key
                {
                    Some(cached.clone())
                } else {
                    let built = Arc::new(WrappedDiffView::build(diff, self.diff_mode, wrap_cols));
                    self.wrapped_cache = Some((cache_key, built.clone()));
                    Some(built)
                }
            } else {
                None
            }
        } else {
            None
        };

        let row_count = if let Some(w) = wrapped_arc.as_ref() {
            match self.diff_mode {
                DiffMode::Split => w.split_rows.len(),
                DiffMode::Unified => w.unified_rows.len(),
            }
        } else {
            diff_arc
                .as_ref()
                .map(|d| match self.diff_mode {
                    DiffMode::Split => d.split_rows.len(),
                    DiffMode::Unified => d.unified_rows.len(),
                })
                .unwrap_or(0)
        };

        let horiz_geom = self.horiz_geometry_with_fallback(fallback_vp_w);
        if self.soft_wrap {
            self.horiz_offset = 0.0;
        } else if self.horiz_offset > horiz_geom.max_offset {
            self.horiz_offset = horiz_geom.max_offset;
        }
        let show_hscroll = !self.soft_wrap && row_count > 0 && horiz_geom.is_scrollable();

        let hunk_total = if let Some(w) = wrapped_arc.as_ref() {
            w.hunk_indices.len()
        } else {
            diff_arc
                .as_ref()
                .map(|d| match self.diff_mode {
                    DiffMode::Split => d.split_hunk_indices.len(),
                    DiffMode::Unified => d.unified_hunk_indices.len(),
                })
                .unwrap_or(0)
        };

        div()
            .flex_1()
            .min_w_0()
            .h_full()
            .bg(Palette::editor_bg())
            .flex()
            .flex_col()
            .overflow_hidden()
            // File Header Bar
            .child(self.render_file_header(selected.as_ref(), file_idx, file_total, is_reviewed, cx))
            // Column Subbar (HEAD/Base vs Target + Hunk Stepper)
            .when(selected.is_some(), |el| {
                el.child(self.render_diff_subbar(
                    &branch_name,
                    committed_base_label.as_deref(),
                    ahead_count,
                    commit_entry.as_ref(),
                    hunk_total,
                    cx,
                ))
            })
            // Optional Commit Metadata Banner when inspecting a specific commit
            .when_some(commit_entry.as_ref(), |el, c| {
                el.child(
                    div()
                        .min_h(px(28.0))
                        .px(px(12.0))
                        .py(px(4.0))
                        .bg(Palette::remote_ahead_bg())
                        .border_b_1()
                        .border_color(Palette::remote_ahead_border())
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(10.0))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_size(px(11.5))
                                .font_weight(gpui::FontWeight::MEDIUM)
                                .text_color(Palette::text_primary())
                                .child(c.subject.clone()),
                        )
                        .child(
                            div()
                                .flex_shrink_0()
                                .font_family("Menlo")
                                .text_size(px(10.0))
                                .text_color(Palette::text_muted())
                                .child(format!("{} · {}", c.author, c.relative_time)),
                        ),
                )
            })
            // Diff Body + Minimap
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .flex()
                    .overflow_hidden()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .on_scroll_wheel(cx.listener(
                                move |this, ev: &ScrollWheelEvent, _, cx| {
                                    if this.soft_wrap {
                                        return;
                                    }
                                    let delta = ev.delta.pixel_delta(px(row_height));
                                    let dx_raw: f32 = delta.x.into();
                                    let dy_raw: f32 = delta.y.into();
                                    let dx = if dx_raw.abs() > 0.01
                                        && dx_raw.abs() >= dy_raw.abs() * 0.5
                                    {
                                        dx_raw
                                    } else if ev.modifiers.shift && dy_raw.abs() > 0.01 {
                                        dy_raw
                                    } else {
                                        0.0
                                    };
                                    if dx.abs() > 0.01 {
                                        let max_off = this.max_horiz_offset();
                                        if max_off > 0.5 {
                                            let next = (this.horiz_offset - dx).clamp(0.0, max_off);
                                            if (next - this.horiz_offset).abs() > 0.1 {
                                                this.horiz_offset = next;
                                                cx.notify();
                                            }
                                        }
                                    }
                                },
                            ))
                            .when(selected.is_none(), |el| {
                                el.flex()
                                    .items_center()
                                    .justify_center()
                                    .flex_col()
                                    .gap(px(8.0))
                                    .child(
                                        div()
                                            .text_size(px(14.0))
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(Palette::text_secondary())
                                            .child(if self.is_scanning {
                                                t("Scanning worktrees across repositories…")
                                            } else {
                                                t("No file selected")
                                            }),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(11.5))
                                            .text_color(Palette::text_dim())
                                            .child(t("Pick a worktree batch from the top bar or press ⌘R to refresh.")),
                                    )
                            })
                            .when(selected.is_some() && self.diff_loading && row_count == 0, |el| {
                                el.flex()
                                    .items_center()
                                    .justify_center()
                                    .text_size(px(12.0))
                                    .text_color(Palette::text_muted())
                                    .child(t("Loading syntax-highlighted diff…"))
                            })
                            .when(row_count > 0, |el| {
                                let diff_for_list = diff_arc.clone().unwrap();
                                let wrapped_for_list = wrapped_arc.clone();
                                let mode = self.diff_mode;
                                let font_size = self.font_size;
                                let sel_line = self.selected_line_no;
                                let horiz_offset = if self.soft_wrap { 0.0 } else { self.horiz_offset };
                                let active_hunk = self.hunk_focus_active.then_some(self.active_hunk_cursor);
                                let selected_diff_lines = self.selected_diff_lines.clone();

                                let mut list = uniform_list(
                                    "diff-virtual-list",
                                    row_count,
                                    cx.processor(move |_this, range: std::ops::Range<usize>, _window, cx| {
                                        let hunk_indices: &[usize] = if let Some(w) = wrapped_for_list.as_ref() {
                                            &w.hunk_indices
                                        } else {
                                            match mode {
                                                DiffMode::Split => &diff_for_list.split_hunk_indices,
                                                DiffMode::Unified => &diff_for_list.unified_hunk_indices,
                                            }
                                        };
                                        let hunk_total = hunk_indices.len();
                                        range
                                            .map(|ix| {
                                                let hunk_info = hunk_indices
                                                    .binary_search(&ix)
                                                    .ok()
                                                    .map(|hunk_idx| {
                                                        (
                                                            hunk_idx,
                                                            hunk_total,
                                                            active_hunk == Some(hunk_idx),
                                                        )
                                                    });
                                                match mode {
                                                    DiffMode::Split => {
                                                        let row = if let Some(w) = wrapped_for_list.as_ref() {
                                                            &w.split_rows[ix]
                                                        } else {
                                                            &diff_for_list.split_rows[ix]
                                                        };
                                                        render_split_row(
                                                            ix,
                                                            row,
                                                            font_size,
                                                            row_height,
                                                            sel_line,
                                                            horiz_offset,
                                                            hunk_info,
                                                            &selected_diff_lines,
                                                            cx,
                                                        )
                                                    }
                                                    DiffMode::Unified => {
                                                        let row = if let Some(w) = wrapped_for_list.as_ref() {
                                                            &w.unified_rows[ix]
                                                        } else {
                                                            &diff_for_list.unified_rows[ix]
                                                        };
                                                        render_unified_row(
                                                            ix,
                                                            row,
                                                            font_size,
                                                            row_height,
                                                            sel_line,
                                                            horiz_offset,
                                                            hunk_info,
                                                            &selected_diff_lines,
                                                            cx,
                                                        )
                                                    }
                                                }
                                            })
                                            .collect()
                                    }),
                                )
                                .track_scroll(self.diff_scroll.clone())
                                .size_full();
                                list.style().restrict_scroll_to_axis = Some(true);

                                el.child(list)
                            }),
                    )
                    // Right-edge interactive Minimap
                    .when(row_count > 0, |el| {
                        el.child(self.render_minimap(
                            diff_arc.as_ref().unwrap(),
                            wrapped_arc.as_ref(),
                            row_count,
                            row_height,
                            cx,
                        ))
                    }),
            )
            // Bottom interactive horizontal scrollbar (shown only when lines overflow horizontally)
            .when(show_hscroll, |el| {
                el.child(self.render_horiz_scrollbar(diff_arc.as_ref().unwrap(), cx))
            })
    }

    fn render_file_header(
        &self,
        selected: Option<&crate::model::ChangedFile>,
        file_idx: usize,
        file_total: usize,
        is_reviewed: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let Some(file) = selected else {
            return div()
                .h(px(34.0))
                .px(px(12.0))
                .border_b_1()
                .border_color(Palette::border())
                .flex()
                .items_center()
                .text_size(px(11.5))
                .text_color(Palette::text_dim())
                .child(t("Select a file from the left tree or press ⌘T to open a worktree batch."));
        };

        let key_for_rev = file.key.clone();
        let file_for_stage = file.clone();
        let file_for_unstage = file.clone();
        let (add_cnt, del_cnt) = file.stats_for_scope(self.diff_scope);
        let show_stage = !matches!(self.diff_scope, DiffScope::Staged | DiffScope::Committed)
            && file.can_stage();
        let show_unstage =
            matches!(self.diff_scope, DiffScope::Staged | DiffScope::All) && file.can_unstage();

        div()
            .h(px(34.0))
            .px(px(10.0))
            .border_b_1()
            .border_color(Palette::border())
            .flex()
            .items_center()
            .justify_between()
            .gap(px(8.0))
            // Left: Repo badge + Dir + Filename + Stats
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .min_w_0()
                    .overflow_hidden()
                    .child(
                        div()
                            .px(px(6.5))
                            .py(px(1.5))
                            .rounded(px(4.5))
                            .bg(Palette::control_bg())
                            .border_1()
                            .border_color(Palette::border())
                            .text_size(px(10.5))
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(Palette::text_secondary())
                            .flex_shrink_0()
                            .child(file.key.repo_name.clone()),
                    )
                    .when(file.old_path.is_some(), |el| {
                        let old = file.old_path.clone().unwrap_or_default();
                        el.child(
                            div()
                                .text_size(px(11.0))
                                .text_color(Palette::renamed_text())
                                .truncate()
                                .child(format!("{old} →")),
                        )
                    })
                    .when(!file.dir.is_empty(), |el| {
                        el.child(
                            div()
                                .text_size(px(11.5))
                                .text_color(Palette::text_muted())
                                .truncate()
                                .child(file.dir.clone()),
                        )
                    })
                    .child(
                        div()
                            .text_size(px(12.0))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(Palette::text_primary())
                            .flex_shrink_0()
                            .child(file.file_name.clone()),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(4.0))
                            .font_family("Menlo")
                            .text_size(px(10.5))
                            .flex_shrink_0()
                            .child(
                                div()
                                    .text_color(Palette::add_text())
                                    .child(format!("+{add_cnt}")),
                            )
                            .child(
                                div()
                                    .text_color(Palette::del_text())
                                    .child(format!("-{del_cnt}")),
                            ),
                    ),
            )
            // Right: Copy path + Open + Reviewed + Prev/Next file stepper
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .flex_shrink_0()
                    // Copy absolute path button
                    .child(
                        div()
                            .id("btn-copy-path")
                            .h(px(23.0))
                            .px(px(7.0))
                            .rounded(px(5.0))
                            .bg(Palette::control_bg())
                            .border_1()
                            .border_color(Palette::border_strong())
                            .hover(|s| s.bg(Palette::control_hover()))
                            .cursor_pointer()
                            .flex()
                            .items_center()
                            .gap(px(4.0))
                            .text_size(px(10.5))
                            .text_color(Palette::text_secondary())
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.copy_selected_path(cx);
                            }))
                            .child(
                                svg()
                                    .path("icons/copy.svg")
                                    .size(px(11.0))
                                    .text_color(Palette::text_muted()),
                            )
                            .child(t("Copy")),
                    )
                    // Stage / Unstage current file button(s)
                    .when(show_stage, |el| {
                        el.child(
                            div()
                                .id("btn-stage-file")
                                .h(px(23.0))
                                .px(px(8.0))
                                .rounded(px(5.0))
                                .bg(Palette::control_bg())
                                .border_1()
                                .border_color(Palette::border_strong())
                                .hover(|s| s.bg(Palette::control_hover()))
                                .cursor_pointer()
                                .flex()
                                .items_center()
                                .gap(px(5.0))
                                .text_size(px(10.5))
                                .text_color(Palette::text_secondary())
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.stage_file_item(file_for_stage.clone(), cx);
                                }))
                                .child(format!("+ {}", t("Stage")))
                                .child(
                                    div()
                                        .px(px(3.5))
                                        .rounded(px(3.0))
                                        .bg(Palette::pill_track_bg())
                                        .font_family("Menlo")
                                        .text_size(px(9.0))
                                        .text_color(Palette::text_dim())
                                        .child("A"),
                                ),
                        )
                    })
                    .when(show_unstage, |el| {
                        el.child(
                            div()
                                .id("btn-unstage-file")
                                .h(px(23.0))
                                .px(px(8.0))
                                .rounded(px(5.0))
                                .bg(Palette::control_bg())
                                .border_1()
                                .border_color(Palette::border_strong())
                                .hover(|s| s.bg(Palette::control_hover()))
                                .cursor_pointer()
                                .flex()
                                .items_center()
                                .gap(px(5.0))
                                .text_size(px(10.5))
                                .text_color(Palette::text_secondary())
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.unstage_file_item(file_for_unstage.clone(), cx);
                                }))
                                .child(format!("− {}", t("Unstage")))
                                .child(
                                    div()
                                        .px(px(3.5))
                                        .rounded(px(3.0))
                                        .bg(Palette::pill_track_bg())
                                        .font_family("Menlo")
                                        .text_size(px(9.0))
                                        .text_color(Palette::text_dim())
                                        .child("U"),
                                ),
                        )
                    })
                    // Reviewed toggle button
                    .child(
                        div()
                            .id("btn-header-reviewed")
                            .h(px(23.0))
                            .px(px(8.0))
                            .rounded(px(5.0))
                            .bg(if is_reviewed {
                                Palette::reviewed_bg()
                            } else {
                                Palette::control_bg()
                            })
                            .border_1()
                            .border_color(if is_reviewed {
                                Palette::reviewed_border()
                            } else {
                                Palette::border_strong()
                            })
                            .hover(|s| s.bg(Palette::control_hover()))
                            .cursor_pointer()
                            .flex()
                            .items_center()
                            .gap(px(5.0))
                            .text_size(px(11.0))
                            .text_color(if is_reviewed {
                                Palette::untracked_text()
                            } else {
                                Palette::text_secondary()
                            })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.toggle_reviewed_for(key_for_rev.clone(), cx);
                            }))
                            .child(if is_reviewed {
                                t("✓ Reviewed")
                            } else {
                                t("○ Reviewed")
                            })
                            .child(
                                div()
                                    .px(px(3.5))
                                    .rounded(px(3.0))
                                    .bg(Palette::pill_track_bg())
                                    .font_family("Menlo")
                                    .text_size(px(9.0))
                                    .text_color(Palette::text_dim())
                                    .child("R"),
                            ),
                    )
                    // Cross-repo file stepper
                    .child(
                        div()
                            .h(px(23.0))
                            .rounded(px(5.0))
                            .bg(Palette::pill_track_bg())
                            .border_1()
                            .border_color(Palette::border_strong())
                            .flex()
                            .items_center()
                            .overflow_hidden()
                            .child(
                                div()
                                    .id("btn-prev-file")
                                    .h_full()
                                    .px(px(7.0))
                                    .cursor_pointer()
                                    .flex()
                                    .items_center()
                                    .text_size(px(12.0))
                                    .text_color(Palette::text_muted())
                                    .hover(|s| {
                                        s.bg(Palette::control_hover())
                                            .text_color(Palette::text_primary())
                                    })
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.step_file(-1, cx);
                                    }))
                                    .child("‹"),
                            )
                            .child(
                                div()
                                    .px(px(5.0))
                                    .font_family("Menlo")
                                    .text_size(px(10.0))
                                    .text_color(Palette::text_muted())
                                    .child(format!(
                                        "{}/{}",
                                        if file_total == 0 { 0 } else { file_idx + 1 },
                                        file_total
                                    )),
                            )
                            .child(
                                div()
                                    .id("btn-next-file")
                                    .h_full()
                                    .px(px(7.0))
                                    .cursor_pointer()
                                    .flex()
                                    .items_center()
                                    .text_size(px(12.0))
                                    .text_color(Palette::text_muted())
                                    .hover(|s| {
                                        s.bg(Palette::control_hover())
                                            .text_color(Palette::text_primary())
                                    })
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.step_file(1, cx);
                                    }))
                                    .child("›"),
                            ),
                    ),
            )
    }

    fn render_diff_subbar(
        &self,
        branch: &str,
        base_label: Option<&str>,
        ahead_count: usize,
        commit: Option<&crate::model::CommitEntry>,
        hunk_total: usize,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let hunk_widget = if hunk_total > 1 {
            let cur = (self.active_hunk_cursor + 1).min(hunk_total);
            Some(
                div()
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .child(
                        div()
                            .id("btn-prev-hunk")
                            .px(px(4.0))
                            .rounded(px(3.0))
                            .cursor_pointer()
                            .text_color(Palette::text_muted())
                            .hover(|s| {
                                s.bg(Palette::control_hover())
                                    .text_color(Palette::text_primary())
                            })
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.step_hunk(-1, cx);
                            }))
                            .child("‹"),
                    )
                    .child(
                        div()
                            .px(px(5.0))
                            .py(px(0.5))
                            .rounded(px(3.5))
                            .when(self.hunk_focus_active, |el| {
                                el.bg(Palette::accent_soft_bg())
                                    .border_1()
                                    .border_color(Palette::accent_soft_border())
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                            })
                            .font_family("Menlo")
                            .text_size(px(9.5))
                            .text_color(if self.hunk_focus_active {
                                Palette::accent_text()
                            } else {
                                Palette::text_muted()
                            })
                            .child(if is_zh() {
                                format!("变更块 {cur}/{hunk_total}")
                            } else {
                                format!("Hunk {cur}/{hunk_total}")
                            }),
                    )
                    .child(
                        div()
                            .id("btn-next-hunk")
                            .px(px(4.0))
                            .rounded(px(3.0))
                            .cursor_pointer()
                            .text_color(Palette::text_muted())
                            .hover(|s| {
                                s.bg(Palette::control_hover())
                                    .text_color(Palette::text_primary())
                            })
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.step_hunk(1, cx);
                            }))
                            .child("›"),
                    ),
            )
        } else {
            None
        };

        let horiz_pill = (self.horiz_offset > 0.5).then(|| {
            div()
                .id("btn-reset-horiz")
                .px(px(5.0))
                .rounded(px(3.5))
                .bg(Palette::chip_active_bg())
                .cursor_pointer()
                .font_family("Menlo")
                .text_size(px(9.5))
                .text_color(Palette::chip_active_text())
                .on_click(cx.listener(|this, _, _, cx| {
                    this.horiz_offset = 0.0;
                    cx.notify();
                }))
                .child(format!("↔ +{}px ×", self.horiz_offset as i32))
        });

        let (left_label, right_label, unified_label, badge_text) = if let Some(c) = commit {
            let short = c.short_hash.as_str();
            (
                format!("{short}~1"),
                short.to_string(),
                format!("{short}~1 → {short}"),
                Some(short.to_string()),
            )
        } else {
            match self.diff_scope {
                DiffScope::Staged => (
                    format!("HEAD ({branch})"),
                    t("Staged (Index)").to_string(),
                    if is_zh() {
                        format!("HEAD ({branch}) → 暂存区")
                    } else {
                        format!("HEAD ({branch}) → Staged")
                    },
                    None,
                ),
                DiffScope::Committed => {
                    let base = base_label.unwrap_or("origin");
                    let head = format!("HEAD ({branch})");
                    let badge = if ahead_count > 0 {
                        Some(if is_zh() {
                            format!("待推送 ↑{ahead_count}")
                        } else {
                            format!("Unpushed ↑{ahead_count}")
                        })
                    } else {
                        None
                    };
                    (base.to_string(), head.clone(), format!("{base} → {head}"), badge)
                }
                DiffScope::All => {
                    let wt = if is_zh() { "工作区" } else { "Working Tree" };
                    if let Some(base) = base_label {
                        (
                            base.to_string(),
                            wt.to_string(),
                            format!("{base} → {wt}"),
                            None,
                        )
                    } else {
                        (
                            format!("HEAD ({branch})"),
                            wt.to_string(),
                            format!("HEAD ({branch}) → {wt}"),
                            None,
                        )
                    }
                }
                DiffScope::Unstaged => {
                    let wt = if is_zh() { "工作区" } else { "Working Tree" };
                    (
                        format!("HEAD ({branch})"),
                        wt.to_string(),
                        format!("HEAD ({branch}) → {wt}"),
                        None,
                    )
                }
            }
        };

        let sha_pill = badge_text.map(|txt| {
            div()
                .px(px(5.0))
                .py(px(0.5))
                .rounded(px(3.5))
                .bg(Palette::remote_ahead_bg())
                .border_1()
                .border_color(Palette::remote_ahead_border())
                .font_family("Menlo")
                .text_size(px(9.5))
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(Palette::remote_ahead_text())
                .child(txt)
        });

        let ignore_ws_pill = self.ignore_whitespace.then(|| {
            div()
                .id("btn-subbar-ignore-ws")
                .px(px(5.0))
                .py(px(0.5))
                .rounded(px(3.5))
                .bg(Palette::accent_soft_bg())
                .border_1()
                .border_color(Palette::accent_soft_border())
                .cursor_pointer()
                .font_family("Menlo")
                .text_size(px(9.5))
                .text_color(Palette::accent_text())
                .hover(|s| s.opacity(0.85))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.show_view_options_popover = true;
                    cx.notify();
                }))
                .child(t("Whitespace ignored"))
        });

        match self.diff_mode {
            DiffMode::Split => div()
                .h(px(25.0))
                .w_full()
                .bg(Palette::subbar_bg())
                .border_b_1()
                .border_color(Palette::border())
                .flex()
                .items_center()
                .pr(px(12.0)) // align with minimap
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .px(px(12.0))
                        .border_r_1()
                        .border_color(Palette::border())
                        .flex()
                        .items_center()
                        .justify_between()
                        .text_size(px(10.5))
                        .text_color(Palette::text_muted())
                        .child(left_label)
                        .child(
                            div()
                                .px(px(5.0))
                                .py(px(0.5))
                                .rounded(px(3.5))
                                .bg(Palette::control_bg())
                                .font_family("Menlo")
                                .text_size(px(9.5))
                                .text_color(Palette::text_muted())
                                .child(t("Read-only")),
                        ),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .px(px(12.0))
                        .flex()
                        .items_center()
                        .justify_between()
                        .text_size(px(10.5))
                        .text_color(Palette::text_muted())
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .children(sha_pill)
                                .child(right_label)
                                .children(ignore_ws_pill)
                                .children(horiz_pill),
                        )
                        .children(hunk_widget),
                ),
            DiffMode::Unified => div()
                .h(px(25.0))
                .w_full()
                .bg(Palette::subbar_bg())
                .border_b_1()
                .border_color(Palette::border())
                .px(px(12.0))
                .pr(px(22.0))
                .flex()
                .items_center()
                .justify_between()
                .text_size(px(10.5))
                .text_color(Palette::text_muted())
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .children(sha_pill)
                        .child(unified_label)
                        .children(ignore_ws_pill)
                        .children(horiz_pill),
                )
                .children(hunk_widget),
        }
    }

    fn horiz_geometry_with_fallback(&self, fallback_vp_w: f32) -> HorizScrollGeometry {
        let Some(diff) = self.current_diff.as_ref() else {
            return HorizScrollGeometry::compute(self.diff_mode, fallback_vp_w, 0, self.font_size);
        };
        let max_cols = match self.diff_mode {
            DiffMode::Split => diff.max_split_cols,
            DiffMode::Unified => diff.max_unified_cols,
        };
        let measured_w = self
            .diff_scroll
            .0
            .borrow()
            .last_item_size
            .map(|s| f32::from(s.item.width))
            .filter(|&w| w > 40.0)
            .or_else(|| {
                let bw: f32 = self.hscroll_bounds.get().size.width.into();
                (bw > 40.0).then_some(bw)
            })
            .unwrap_or(fallback_vp_w);
        HorizScrollGeometry::compute(self.diff_mode, measured_w, max_cols, self.font_size)
    }

    pub fn max_horiz_offset(&self) -> f32 {
        self.horiz_geometry_with_fallback(900.0).max_offset
    }

    pub fn scroll_diff_from_hscroll_x(&mut self, mouse_x: Pixels, cx: &mut Context<Self>) {
        let bounds = self.hscroll_bounds.get();
        let track_w: f32 = bounds.size.width.into();
        if track_w <= 4.0 {
            return;
        }
        let geom = self.horiz_geometry_with_fallback(track_w);
        if !geom.is_scrollable() {
            return;
        }
        let ox: f32 = bounds.origin.x.into();
        let local_x = f32::from(mouse_x) - ox;
        let next = geom.offset_for_local_x(track_w, local_x);
        if (next - self.horiz_offset).abs() > 0.1 {
            self.horiz_offset = next;
            cx.notify();
        }
    }

    fn render_horiz_scrollbar(
        &self,
        diff: &Arc<RenderedFileDiff>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let mode = self.diff_mode;
        let font_size = self.font_size;
        let horiz_offset = self.horiz_offset;
        let dragging = self.dragging_hscroll;
        let max_cols = match mode {
            DiffMode::Split => diff.max_split_cols,
            DiffMode::Unified => diff.max_unified_cols,
        };
        let bounds_cell = self.hscroll_bounds.clone();

        div()
            .h(px(10.0))
            .w_full()
            .flex_shrink_0()
            .bg(Palette::minimap_bg())
            .border_t_1()
            .border_color(Palette::border_subtle())
            .flex()
            .items_center()
            .child(
                div()
                    .id("diff-hscroll-track")
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .cursor_pointer()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, ev: &MouseDownEvent, _, cx| {
                            this.dragging_hscroll = true;
                            this.scroll_diff_from_hscroll_x(ev.position.x, cx);
                        }),
                    )
                    .child(
                        canvas(
                            move |bounds, _, _| {
                                bounds_cell.set(bounds);
                                bounds
                            },
                            move |bounds: Bounds<Pixels>, _, window, _| {
                                let track_w: f32 = bounds.size.width.into();
                                let track_h: f32 = bounds.size.height.into();
                                let ox: f32 = bounds.origin.x.into();
                                let oy: f32 = bounds.origin.y.into();
                                if track_w <= 4.0 || track_h <= 2.0 {
                                    return;
                                }
                                let geom =
                                    HorizScrollGeometry::compute(mode, track_w, max_cols, font_size);
                                let Some((thumb_x, thumb_w)) = geom.thumb(track_w, horiz_offset)
                                else {
                                    return;
                                };
                                let thumb_h = (track_h - 4.0).clamp(4.0, 6.0);
                                let thumb_y = oy + (track_h - thumb_h) * 0.5;
                                let color = if dragging {
                                    Palette::accent_text()
                                } else {
                                    Palette::minimap_viewport_border()
                                };
                                window.paint_quad(
                                    fill(
                                        Bounds::new(
                                            point(px(ox + thumb_x), px(thumb_y)),
                                            size(px(thumb_w), px(thumb_h)),
                                        ),
                                        color,
                                    )
                                    .corner_radii(px(thumb_h * 0.5)),
                                );
                            },
                        )
                        .size_full(),
                    ),
            )
            // Right corner spacer aligning with the 12px minimap
            .child(
                div()
                    .w(px(12.0))
                    .h_full()
                    .flex_shrink_0()
                    .border_l_1()
                    .border_color(Palette::border()),
            )
    }

    pub fn scroll_diff_from_minimap_y(&mut self, mouse_y: Pixels, cx: &mut Context<Self>) {
        let total_rows = self.active_diff_row_count();
        if total_rows == 0 {
            return;
        }
        let bounds = self.minimap_bounds.get();
        let viewport_h: f32 = bounds.size.height.into();
        if viewport_h <= 1.0 {
            return;
        }
        let fallback_row_h = (self.font_size * 1.65).round().max(18.0);
        let measured_content_h = self
            .diff_scroll
            .0
            .borrow()
            .last_item_size
            .map(|s| f32::from(s.contents.height));
        let geom = MinimapGeometry::new(viewport_h, total_rows, measured_content_h, fallback_row_h);
        if !geom.is_scrollable() {
            return;
        }
        let oy: f32 = bounds.origin.y.into();
        let local_y = f32::from(mouse_y) - oy;
        let target_scroll_y = geom.scroll_y_for_local_y(local_y);
        {
            let mut state = self.diff_scroll.0.borrow_mut();
            state.deferred_scroll_to_item = None;
            state
                .base_handle
                .set_offset(point(px(0.0), px(-target_scroll_y)));
        }
        cx.notify();
    }

    fn render_minimap(
        &self,
        diff: &Arc<RenderedFileDiff>,
        wrapped: Option<&Arc<WrappedDiffView>>,
        total_rows: usize,
        row_height: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let marks_slice: &[MinimapMark] = if let Some(w) = wrapped {
            &w.marks
        } else {
            match self.diff_mode {
                DiffMode::Split => &diff.split_marks,
                DiffMode::Unified => &diff.unified_marks,
            }
        };
        let mark_runs = Arc::new(merge_mark_runs(marks_slice));
        let active_hunk_range: Option<(usize, usize)> = if self.hunk_focus_active {
            let indices: &[usize] = if let Some(w) = wrapped {
                &w.hunk_indices
            } else {
                match self.diff_mode {
                    DiffMode::Split => &diff.split_hunk_indices,
                    DiffMode::Unified => &diff.unified_hunk_indices,
                }
            };
            indices.get(self.active_hunk_cursor).map(|&start| {
                let next_start = indices
                    .get(self.active_hunk_cursor + 1)
                    .copied()
                    .unwrap_or(total_rows);
                let end = next_start.saturating_sub(1).max(start);
                (start, end)
            })
        } else {
            None
        };
        let diff_scroll_paint = self.diff_scroll.clone();
        let bounds_cell = self.minimap_bounds.clone();

        div()
            .id("diff-minimap")
            .w(px(12.0))
            .h_full()
            .flex_shrink_0()
            .bg(Palette::minimap_bg())
            .border_l_1()
            .border_color(Palette::border())
            .cursor_pointer()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, ev: &MouseDownEvent, _, cx| {
                    this.dragging_minimap = true;
                    this.scroll_diff_from_minimap_y(ev.position.y, cx);
                }),
            )
            .child(
                canvas(
                    move |bounds, _, _| {
                        bounds_cell.set(bounds);
                        bounds
                    },
                    move |bounds: Bounds<Pixels>, _, window, _| {
                        if total_rows == 0 {
                            return;
                        }
                        let height_f: f32 = bounds.size.height.into();
                        let width_f: f32 = bounds.size.width.into();
                        let ox: f32 = bounds.origin.x.into();
                        let oy: f32 = bounds.origin.y.into();
                        if height_f <= 0.0 || width_f <= 0.0 {
                            return;
                        }

                        // Read live scroll state and measured content height at paint time so the
                        // overview ruler stays synchronized with the diff list on every frame.
                        let (scroll_y, measured_content_h) = {
                            let state = diff_scroll_paint.0.borrow();
                            let off_y: f32 = state.base_handle.offset().y.into();
                            let content_h = state
                                .last_item_size
                                .map(|s| f32::from(s.contents.height));
                            ((-off_y).max(0.0), content_h)
                        };

                        let geom =
                            MinimapGeometry::new(height_f, total_rows, measured_content_h, row_height);

                        // Paint viewport indicator rectangle only when content overflows the viewport.
                        if let Some((vp_rel_y, vp_h)) = geom.viewport_thumb(scroll_y) {
                            let vp_y = oy + vp_rel_y;
                            window.paint_quad(fill(
                                Bounds::new(point(px(ox), px(vp_y)), size(px(width_f), px(vp_h))),
                                Palette::minimap_viewport(),
                            ));
                            window.paint_quad(fill(
                                Bounds::new(point(px(ox), px(vp_y)), size(px(width_f), px(1.0))),
                                Palette::minimap_viewport_border(),
                            ));
                            window.paint_quad(fill(
                                Bounds::new(
                                    point(px(ox), px(vp_y + vp_h - 1.0)),
                                    size(px(width_f), px(1.0)),
                                ),
                                Palette::minimap_viewport_border(),
                            ));
                        }

                        let mark_w = (width_f - 4.0).max(4.0);
                        for &(start_row, end_row, kind) in mark_runs.iter() {
                            let color = match kind {
                                LineKind::Added => Palette::minimap_add(),
                                LineKind::Deleted => Palette::minimap_del(),
                                LineKind::Context => continue,
                            };
                            let (rel_y, h) = geom.run_rect(start_row, end_row);
                            if h <= 0.0 {
                                continue;
                            }
                            window.paint_quad(fill(
                                Bounds::new(
                                    point(px(ox + 2.0), px(oy + rel_y)),
                                    size(px(mark_w), px(h)),
                                ),
                                color,
                            ));
                        }

                        // Highlight the currently focused hunk range along the left edge of the minimap.
                        if let Some((start_row, end_row)) = active_hunk_range {
                            let (rel_y, h) = geom.run_rect(start_row, end_row);
                            if h > 0.0 {
                                window.paint_quad(fill(
                                    Bounds::new(
                                        point(px(ox), px(oy + rel_y)),
                                        size(px(2.5), px(h.max(4.0))),
                                    ),
                                    Palette::accent_text(),
                                ));
                            }
                        }
                    },
                )
                .size_full(),
            )
    }
}

fn render_split_row(
    ix: usize,
    row: &SplitRow,
    font_size: f32,
    row_height: f32,
    selected_line: Option<usize>,
    horiz_offset: f32,
    hunk_info: Option<(usize, usize, bool)>,
    selected_diff_lines: &HashSet<(usize, usize)>,
    cx: &mut Context<BatchDiffWorkspace>,
) -> gpui::AnyElement {
    match row {
        SplitRow::HunkHeader {
            header,
            expandable_lines,
        } => render_hunk_header(ix, header, *expandable_lines, row_height, hunk_info, cx),
        SplitRow::Notice(msg) => div()
            .w_full()
            .h(px(row_height + 6.0))
            .px(px(14.0))
            .flex()
            .items_center()
            .bg(Palette::subbar_bg())
            .text_size(px(11.5))
            .text_color(Palette::text_muted())
            .child(msg.clone())
            .into_any_element(),
        SplitRow::Pair { left, right } => {
            let line_target = right
                .as_ref()
                .map(|c| c.line_no)
                .or_else(|| left.as_ref().map(|c| c.line_no));
            let is_line_selected = line_target.is_some() && line_target == selected_line;
            let left_selected = left
                .as_ref()
                .is_some_and(|c| selected_diff_lines.contains(&(c.hunk_idx, c.raw_line_idx)));
            let right_selected = right
                .as_ref()
                .is_some_and(|c| selected_diff_lines.contains(&(c.hunk_idx, c.raw_line_idx)));

            div()
                .id(SharedString::from(format!("split-row-{ix}")))
                .h(px(row_height))
                .w_full()
                .flex()
                .overflow_hidden()
                .when(is_line_selected && !left_selected && !right_selected, |el| {
                    el.border_b_1().border_color(Palette::accent_soft_border())
                })
                .child(render_split_cell(
                    ix,
                    true,
                    left.as_ref(),
                    font_size,
                    horiz_offset,
                    true,
                    left_selected,
                    cx,
                ))
                .child(render_split_cell(
                    ix,
                    false,
                    right.as_ref(),
                    font_size,
                    horiz_offset,
                    false,
                    right_selected,
                    cx,
                ))
                .into_any_element()
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn render_split_cell(
    ix: usize,
    is_left: bool,
    cell: Option<&SplitCell>,
    font_size: f32,
    horiz_offset: f32,
    has_right_border: bool,
    is_diff_selected: bool,
    cx: &mut Context<BatchDiffWorkspace>,
) -> gpui::AnyElement {
    let base = div()
        .w_1_2()
        .min_w_0()
        .h_full()
        .flex()
        .items_center()
        .overflow_hidden()
        .when(has_right_border, |el| {
            el.border_r_1().border_color(Palette::border())
        });

    let Some(c) = cell else {
        return base.bg(Palette::empty_cell_bg()).into_any_element();
    };

    let (mut row_bg, mut gutter_bg, mut gutter_fg, sign, sign_fg) = match c.kind {
        LineKind::Context => (
            gpui::transparent_black(),
            Palette::gutter_bg(),
            Palette::line_number(),
            " ",
            Palette::line_number(),
        ),
        LineKind::Deleted => (
            Palette::del_row_bg(),
            Palette::del_gutter_bg(),
            Palette::del_gutter_text(),
            "-",
            Palette::del_text(),
        ),
        LineKind::Added => (
            Palette::add_row_bg(),
            Palette::add_gutter_bg(),
            Palette::add_gutter_text(),
            "+",
            Palette::add_text(),
        ),
    };
    if is_diff_selected {
        row_bg = Palette::accent_soft_bg();
        gutter_bg = Palette::accent_soft_bg();
        gutter_fg = Palette::accent_text();
    }

    let styled = if c.line.highlights.is_empty() {
        StyledText::new(c.line.text.clone())
    } else {
        StyledText::new(c.line.text.clone()).with_highlights(c.line.highlights.clone())
    };

    let hunk_idx = c.hunk_idx;
    let raw_line_idx = c.raw_line_idx;
    let kind = c.kind;
    let line_no = c.line_no;
    let cell_id = SharedString::from(format!(
        "split-cell-{}-{ix}",
        if is_left { "l" } else { "r" }
    ));

    base.id(cell_id)
        .bg(row_bg)
        .font_family("Menlo")
        .text_size(px(font_size))
        .when(kind != LineKind::Context, |el| el.cursor_pointer())
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, ev: &MouseDownEvent, _, cx| {
                this.handle_diff_line_click(hunk_idx, raw_line_idx, kind, Some(line_no), ev.modifiers, cx);
            }),
        )
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(move |this, ev: &MouseDownEvent, _, cx| {
                cx.stop_propagation();
                this.open_diff_context_menu(
                    hunk_idx,
                    (kind != LineKind::Context).then_some(raw_line_idx),
                    ev.position,
                    cx,
                );
            }),
        )
        .child(
            div()
                .w(px(2.0))
                .h_full()
                .flex_shrink_0()
                .bg(if is_diff_selected {
                    Palette::accent_text()
                } else {
                    gutter_bg
                }),
        )
        .child(
            div()
                .w(px(40.0))
                .h_full()
                .flex_shrink_0()
                .bg(gutter_bg)
                .pr(px(7.0))
                .flex()
                .items_center()
                .justify_end()
                .text_size(px((font_size - 1.5).max(9.5)))
                .text_color(gutter_fg)
                .child(if c.is_continuation {
                    String::new()
                } else {
                    c.line_no.to_string()
                }),
        )
        .child(
            div()
                .w(px(16.0))
                .h_full()
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_center()
                .font_weight(gpui::FontWeight::BOLD)
                .text_color(sign_fg)
                .child(if c.is_continuation { " " } else { sign }),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .pr(px(8.0))
                .overflow_hidden()
                .child(
                    div()
                        .ml(px(-horiz_offset))
                        .whitespace_nowrap()
                        .text_color(Palette::text_body())
                        .child(styled),
                ),
        )
        .into_any_element()
}

fn render_unified_row(
    ix: usize,
    row: &UnifiedRow,
    font_size: f32,
    row_height: f32,
    selected_line: Option<usize>,
    horiz_offset: f32,
    hunk_info: Option<(usize, usize, bool)>,
    selected_diff_lines: &HashSet<(usize, usize)>,
    cx: &mut Context<BatchDiffWorkspace>,
) -> gpui::AnyElement {
    match row {
        UnifiedRow::HunkHeader {
            header,
            expandable_lines,
        } => render_hunk_header(ix, header, *expandable_lines, row_height, hunk_info, cx),
        UnifiedRow::Notice(msg) => div()
            .w_full()
            .h(px(row_height + 6.0))
            .px(px(14.0))
            .flex()
            .items_center()
            .bg(Palette::subbar_bg())
            .text_size(px(11.5))
            .text_color(Palette::text_muted())
            .child(msg.clone())
            .into_any_element(),
        UnifiedRow::Line {
            kind,
            old_line,
            new_line,
            line,
            is_continuation,
            hunk_idx,
            raw_line_idx,
        } => {
            let line_target = new_line.or(*old_line);
            let is_line_selected = line_target.is_some() && line_target == selected_line;
            let is_diff_selected = selected_diff_lines.contains(&(*hunk_idx, *raw_line_idx));
            let (mut row_bg, mut gutter_bg, mut gutter_fg, sign, sign_fg) = match kind {
                LineKind::Context => (
                    gpui::transparent_black(),
                    Palette::gutter_bg(),
                    Palette::line_number(),
                    " ",
                    Palette::line_number(),
                ),
                LineKind::Deleted => (
                    Palette::del_row_bg(),
                    Palette::del_gutter_bg(),
                    Palette::del_gutter_text(),
                    "-",
                    Palette::del_text(),
                ),
                LineKind::Added => (
                    Palette::add_row_bg(),
                    Palette::add_gutter_bg(),
                    Palette::add_gutter_text(),
                    "+",
                    Palette::add_text(),
                ),
            };
            if is_diff_selected {
                row_bg = Palette::accent_soft_bg();
                gutter_bg = Palette::accent_soft_bg();
                gutter_fg = Palette::accent_text();
            }

            let styled = if line.highlights.is_empty() {
                StyledText::new(line.text.clone())
            } else {
                StyledText::new(line.text.clone()).with_highlights(line.highlights.clone())
            };

            let h_idx = *hunk_idx;
            let r_idx = *raw_line_idx;
            let l_kind = *kind;

            div()
                .id(SharedString::from(format!("uni-row-{ix}")))
                .h(px(row_height))
                .w_full()
                .bg(row_bg)
                .when(is_line_selected && !is_diff_selected, |el| {
                    el.border_b_1().border_color(Palette::accent_soft_border())
                })
                .when(l_kind != LineKind::Context, |el| el.cursor_pointer())
                .flex()
                .items_center()
                .overflow_hidden()
                .font_family("Menlo")
                .text_size(px(font_size))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, ev: &MouseDownEvent, _, cx| {
                        this.handle_diff_line_click(
                            h_idx,
                            r_idx,
                            l_kind,
                            line_target,
                            ev.modifiers,
                            cx,
                        );
                    }),
                )
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |this, ev: &MouseDownEvent, _, cx| {
                        cx.stop_propagation();
                        this.open_diff_context_menu(
                            h_idx,
                            (l_kind != LineKind::Context).then_some(r_idx),
                            ev.position,
                            cx,
                        );
                    }),
                )
                .child(
                    div()
                        .w(px(2.0))
                        .h_full()
                        .flex_shrink_0()
                        .bg(if is_diff_selected {
                            Palette::accent_text()
                        } else {
                            gutter_bg
                        }),
                )
                .child(
                    div()
                        .w(px(38.0))
                        .h_full()
                        .flex_shrink_0()
                        .bg(gutter_bg)
                        .pr(px(6.0))
                        .flex()
                        .items_center()
                        .justify_end()
                        .text_size(px((font_size - 1.5).max(9.5)))
                        .text_color(gutter_fg)
                        .child(if *is_continuation {
                            String::new()
                        } else {
                            old_line.map(|n| n.to_string()).unwrap_or_default()
                        }),
                )
                .child(
                    div()
                        .w(px(40.0))
                        .h_full()
                        .flex_shrink_0()
                        .bg(gutter_bg)
                        .border_r_1()
                        .border_color(Palette::border_subtle())
                        .pr(px(6.0))
                        .flex()
                        .items_center()
                        .justify_end()
                        .text_size(px((font_size - 1.5).max(9.5)))
                        .text_color(gutter_fg)
                        .child(if *is_continuation {
                            String::new()
                        } else {
                            new_line.map(|n| n.to_string()).unwrap_or_default()
                        }),
                )
                .child(
                    div()
                        .w(px(18.0))
                        .h_full()
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .font_weight(gpui::FontWeight::BOLD)
                        .text_color(sign_fg)
                        .child(if *is_continuation { " " } else { sign }),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .pr(px(12.0))
                        .overflow_hidden()
                        .child(
                            div()
                                .ml(px(-horiz_offset))
                                .whitespace_nowrap()
                                .text_color(Palette::text_body())
                                .child(styled),
                        ),
                )
                .into_any_element()
        }
    }
}

fn render_hunk_header(
    ix: usize,
    header: &str,
    expandable_lines: Option<usize>,
    row_height: f32,
    hunk_info: Option<(usize, usize, bool)>,
    cx: &mut Context<BatchDiffWorkspace>,
) -> gpui::AnyElement {
    let expand_label = match expandable_lines {
        Some(n) if n > 0 => {
            if is_zh() {
                format!("↕ 展开上下文（隐藏 {n} 行）")
            } else {
                format!("↕ Expand context ({n} hidden)")
            }
        }
        _ => t("↕ More context").to_string(),
    };
    let is_active = hunk_info.map(|(_, _, active)| active).unwrap_or(false);
    let active_badge = hunk_info.and_then(|(idx, total, active)| {
        active.then(|| format!("#{}/{total}", idx + 1))
    });
    let click_hunk_idx = hunk_info.map(|(idx, _, _)| idx);

    div()
        .id(SharedString::from(format!("hunk-hdr-{ix}")))
        .h(px(row_height))
        .w_full()
        .bg(if is_active {
            Palette::accent_soft_bg()
        } else {
            Palette::hunk_bg()
        })
        .border_y_1()
        .border_color(if is_active {
            Palette::accent_soft_border()
        } else {
            Palette::hunk_border()
        })
        .flex()
        .items_center()
        .cursor_pointer()
        .on_click(cx.listener(move |this, _, _, cx| {
            if let Some(hunk_idx) = click_hunk_idx {
                this.focus_hunk(hunk_idx, cx);
            }
        }))
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(move |this, ev: &MouseDownEvent, _, cx| {
                if let Some(hunk_idx) = click_hunk_idx {
                    cx.stop_propagation();
                    this.open_diff_context_menu(hunk_idx, None, ev.position, cx);
                }
            }),
        )
        .child(
            div()
                .w(px(3.0))
                .h_full()
                .flex_shrink_0()
                .bg(if is_active {
                    Palette::accent_text()
                } else {
                    gpui::transparent_black()
                }),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .h_full()
                .pl(px(7.0))
                .pr(px(10.0))
                .flex()
                .items_center()
                .justify_between()
                .gap(px(8.0))
                .font_family("Menlo")
                .text_size(px(10.5))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .items_center()
                        .gap(px(7.0))
                        .children(active_badge.map(|badge| {
                            div()
                                .px(px(5.0))
                                .py(px(0.5))
                                .rounded(px(3.5))
                                .bg(Palette::accent_soft_bg())
                                .border_1()
                                .border_color(Palette::accent_soft_border())
                                .flex_shrink_0()
                                .text_size(px(9.5))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(Palette::accent_text())
                                .child(badge)
                        }))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .when(is_active, |el| el.font_weight(gpui::FontWeight::MEDIUM))
                                .text_color(if is_active {
                                    Palette::accent_text()
                                } else {
                                    Palette::hunk_text()
                                })
                                .child(header.to_string()),
                        ),
                )
                .child(
                    div()
                        .id(SharedString::from(format!("hunk-expand-{ix}")))
                        .px(px(6.0))
                        .rounded(px(3.5))
                        .cursor_pointer()
                        .flex_shrink_0()
                        .text_size(px(10.0))
                        .text_color(Palette::text_muted())
                        .hover(|s| {
                            s.bg(Palette::control_hover())
                                .text_color(Palette::text_primary())
                        })
                        .on_click(cx.listener(|this, _, _, cx| {
                            cx.stop_propagation();
                            this.expand_context(cx);
                        }))
                        .child(expand_label),
                ),
        )
        .into_any_element()
}

#[derive(Debug, Clone, Copy)]
struct HorizScrollGeometry {
    code_w: f32,
    content_w: f32,
    max_offset: f32,
}

impl HorizScrollGeometry {
    fn compute(mode: DiffMode, viewport_w: f32, max_cols: usize, font_size: f32) -> Self {
        let viewport_w = viewport_w.max(120.0);
        let code_w = match mode {
            DiffMode::Split => (viewport_w * 0.5 - 42.0 - 16.0 - 12.0).max(80.0),
            DiffMode::Unified => (viewport_w - 40.0 - 40.0 - 18.0 - 16.0).max(80.0),
        };
        let content_w = if max_cols == 0 {
            0.0
        } else {
            max_cols as f32 * (font_size * 0.62) + 28.0
        };
        let max_offset = (content_w - code_w).max(0.0);
        Self {
            code_w,
            content_w,
            max_offset,
        }
    }

    fn is_scrollable(&self) -> bool {
        self.max_offset > 0.5
    }

    fn thumb(&self, track_w: f32, offset: f32) -> Option<(f32, f32)> {
        if !self.is_scrollable() || track_w <= 4.0 {
            return None;
        }
        let ratio = (self.code_w / self.content_w.max(1.0)).clamp(0.05, 1.0);
        let thumb_w = (ratio * track_w).clamp(32.0, track_w);
        let frac = (offset / self.max_offset).clamp(0.0, 1.0);
        let thumb_x = frac * (track_w - thumb_w);
        Some((thumb_x, thumb_w))
    }

    fn offset_for_local_x(&self, track_w: f32, local_x: f32) -> f32 {
        if !self.is_scrollable() || track_w <= 1.0 {
            return 0.0;
        }
        let Some((_, thumb_w)) = self.thumb(track_w, 0.0) else {
            return 0.0;
        };
        let usable = (track_w - thumb_w).max(1.0);
        let centered_x = (local_x - thumb_w * 0.5).clamp(0.0, usable);
        (centered_x / usable) * self.max_offset
    }
}

#[derive(Debug, Clone, Copy)]
struct MinimapGeometry {
    viewport_h: f32,
    row_h: f32,
    total_content_h: f32,
    scale_h: f32,
    max_scroll: f32,
}

impl MinimapGeometry {
    fn new(
        viewport_h: f32,
        total_rows: usize,
        measured_content_h: Option<f32>,
        fallback_row_h: f32,
    ) -> Self {
        let viewport_h = viewport_h.max(1.0);
        let fallback_row_h = fallback_row_h.max(1.0);
        let total_content_h = measured_content_h
            .filter(|&h| h > 0.0)
            .unwrap_or_else(|| total_rows as f32 * fallback_row_h)
            .max(0.0);
        let row_h = if total_rows > 0 {
            (total_content_h / total_rows as f32).max(1.0)
        } else {
            fallback_row_h
        };
        let scale_h = total_content_h.max(viewport_h).max(1.0);
        let max_scroll = (total_content_h - viewport_h).max(0.0);
        Self {
            viewport_h,
            row_h,
            total_content_h,
            scale_h,
            max_scroll,
        }
    }

    fn is_scrollable(&self) -> bool {
        self.max_scroll > 0.5
    }

    fn viewport_thumb(&self, scroll_y: f32) -> Option<(f32, f32)> {
        if !self.is_scrollable() {
            return None;
        }
        let vp_h = ((self.viewport_h / self.total_content_h) * self.viewport_h)
            .clamp(18.0, self.viewport_h);
        let scroll_ratio = (scroll_y / self.max_scroll).clamp(0.0, 1.0);
        let vp_y = scroll_ratio * (self.viewport_h - vp_h);
        Some((vp_y, vp_h))
    }

    fn run_rect(&self, start_row: usize, end_row: usize) -> (f32, f32) {
        let top = (start_row as f32 * self.row_h / self.scale_h) * self.viewport_h;
        let bottom = ((end_row + 1) as f32 * self.row_h / self.scale_h) * self.viewport_h;
        let y = top.clamp(0.0, self.viewport_h);
        let h = (bottom - top)
            .max(2.5)
            .min((self.viewport_h - y).max(0.0));
        (y, h)
    }

    fn scroll_y_for_local_y(&self, local_y: f32) -> f32 {
        if !self.is_scrollable() {
            return 0.0;
        }
        let local_y = local_y.clamp(0.0, self.viewport_h);
        let target_content_y = (local_y / self.viewport_h) * self.scale_h;
        (target_content_y - self.viewport_h * 0.5).clamp(0.0, self.max_scroll)
    }
}

fn merge_mark_runs(marks: &[MinimapMark]) -> Vec<(usize, usize, LineKind)> {
    let mut runs: Vec<(usize, usize, LineKind)> = Vec::new();
    for mark in marks {
        if mark.kind == LineKind::Context {
            continue;
        }
        if let Some(last) = runs.last_mut()
            && last.2 == mark.kind
            && mark.row_index == last.1 + 1
        {
            last.1 = mark.row_index;
        } else {
            runs.push((mark.row_index, mark.row_index, mark.kind));
        }
    }
    runs
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_file_aligns_marks_pixel_for_pixel_with_rows() {
        // 25 rows * 20px = 500px content inside an 800px viewport (fits without scrolling).
        let geom = MinimapGeometry::new(800.0, 25, Some(500.0), 20.0);
        assert!(!geom.is_scrollable());
        assert_eq!(geom.viewport_thumb(0.0), None);

        // Row 4 aligns exactly to y=80, height=20.
        let (y, h) = geom.run_rect(4, 4);
        assert!((y - 80.0).abs() < 0.01);
        assert!((h - 20.0).abs() < 0.01);

        // Rows 16..=22 align exactly to y=320, height=140 (does not stretch to bottom 800px).
        let (y, h) = geom.run_rect(16, 22);
        assert!((y - 320.0).abs() < 0.01);
        assert!((h - 140.0).abs() < 0.01);
    }

    #[test]
    fn scrollable_file_maps_marks_and_viewport_thumb_proportionally() {
        // 200 rows * 20px = 4000px content inside an 800px viewport.
        let geom = MinimapGeometry::new(800.0, 200, Some(4000.0), 20.0);
        assert!(geom.is_scrollable());

        // Top scroll: thumb starts at 0, height = 800/4000 * 800 = 160px.
        let (vp_y, vp_h) = geom.viewport_thumb(0.0).unwrap();
        assert!((vp_y - 0.0).abs() < 0.01);
        assert!((vp_h - 160.0).abs() < 0.01);

        // Bottom scroll: thumb bottom reaches 800px.
        let (vp_y, vp_h) = geom.viewport_thumb(3200.0).unwrap();
        assert!((vp_y + vp_h - 800.0).abs() < 0.01);

        // Row 100 (midpoint) maps to y = 400px.
        let (y, _) = geom.run_rect(100, 100);
        assert!((y - 400.0).abs() < 0.01);

        // Clicking midpoint (y=400) centers viewport at content y=2000 -> scroll_y=1600.
        assert!((geom.scroll_y_for_local_y(400.0) - 1600.0).abs() < 0.01);
    }

    #[test]
    fn merge_mark_runs_combines_adjacent_same_kind_rows() {
        let marks = vec![
            MinimapMark { row_index: 4, kind: LineKind::Added },
            MinimapMark { row_index: 12, kind: LineKind::Deleted },
            MinimapMark { row_index: 13, kind: LineKind::Deleted },
            MinimapMark { row_index: 14, kind: LineKind::Added },
            MinimapMark { row_index: 15, kind: LineKind::Added },
        ];
        assert_eq!(
            merge_mark_runs(&marks),
            vec![
                (4, 4, LineKind::Added),
                (12, 13, LineKind::Deleted),
                (14, 15, LineKind::Added),
            ]
        );
    }

    #[test]
    fn horiz_scroll_geometry_detects_overflow_and_maps_thumb() {
        // Short line fits in unified 900px viewport -> no scrollbar
        let short = HorizScrollGeometry::compute(DiffMode::Unified, 900.0, 60, 12.0);
        assert!(!short.is_scrollable());
        assert_eq!(short.thumb(900.0, 0.0), None);

        // Long 180-col line overflows unified 900px viewport -> scrollbar appears
        let long = HorizScrollGeometry::compute(DiffMode::Unified, 900.0, 180, 12.0);
        assert!(long.is_scrollable());
        let (x0, w) = long.thumb(900.0, 0.0).unwrap();
        assert!((x0 - 0.0).abs() < 0.01);
        assert!(w >= 32.0 && w < 900.0);

        // At max offset, thumb reaches exact right edge
        let (x_end, w_end) = long.thumb(900.0, long.max_offset).unwrap();
        assert!((x_end + w_end - 900.0).abs() < 0.01);

        // Clicking midpoint centers thumb -> offset is half of max_offset
        let mid_off = long.offset_for_local_x(900.0, 450.0);
        assert!((mid_off - long.max_offset * 0.5).abs() < 0.5);
    }
}
