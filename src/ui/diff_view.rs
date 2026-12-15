use std::sync::Arc;

use gpui::prelude::FluentBuilder;
use gpui::{
    Bounds, Context, InteractiveElement, IntoElement, MouseButton, MouseDownEvent, ParentElement,
    Pixels, ScrollStrategy, SharedString, StatefulInteractiveElement, Styled, StyledText, Window,
    canvas, div, fill, point, px, size, svg, uniform_list,
};

use crate::locale::{is_zh, t};
use crate::model::{
    DiffMode, DiffScope, LineKind, MinimapMark, RenderedFileDiff, SplitCell, SplitRow, UnifiedRow,
};
use crate::theme::Palette;
use crate::ui::app_view::BatchDiffWorkspace;

impl BatchDiffWorkspace {
    pub fn render_diff_pane(
        &mut self,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let selected = self.selected_file().cloned();
        let file_idx = self.selected_file_index().unwrap_or(0);
        let file_total = self.visible_files.len();
        let batch_id = self
            .active_batch()
            .map(|b| b.id.clone())
            .unwrap_or_default();

        let branch_name = selected
            .as_ref()
            .and_then(|f| {
                self.active_batch().and_then(|b| {
                    b.repos
                        .iter()
                        .find(|r| r.repo_name == f.key.repo_name)
                        .map(|r| r.branch.clone())
                })
            })
            .unwrap_or_else(|| "HEAD".to_string());

        let is_reviewed = selected
            .as_ref()
            .map(|f| self.store.is_reviewed(&batch_id, &f.key))
            .unwrap_or(false);

        let diff_arc = self.current_diff.clone();
        let row_count = diff_arc
            .as_ref()
            .map(|d| match self.diff_mode {
                DiffMode::Split => d.split_rows.len(),
                DiffMode::Unified => d.unified_rows.len(),
            })
            .unwrap_or(0);

        let row_height = (self.font_size * 1.65).round().max(18.0);
        let scope_tag = match self.diff_scope {
            DiffScope::Unstaged => t("Unstaged"),
            DiffScope::Untracked => t("Untracked"),
            DiffScope::All => t("HEAD → Working Tree"),
        };

        let hunk_total = diff_arc
            .as_ref()
            .map(|d| match self.diff_mode {
                DiffMode::Split => d.split_hunk_indices.len(),
                DiffMode::Unified => d.unified_hunk_indices.len(),
            })
            .unwrap_or(0);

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
            // Column Subbar (HEAD vs Working Tree + Hunk Stepper)
            .when(selected.is_some(), |el| {
                el.child(self.render_diff_subbar(&branch_name, scope_tag, hunk_total, cx))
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
                                let mode = self.diff_mode;
                                let font_size = self.font_size;
                                let sel_line = self.selected_line_no;
                                let horiz_offset = self.horiz_offset;

                                el.child(
                                    uniform_list(
                                        "diff-virtual-list",
                                        row_count,
                                        cx.processor(move |_this, range: std::ops::Range<usize>, _window, cx| {
                                            range
                                                .map(|ix| match mode {
                                                    DiffMode::Split => render_split_row(
                                                        ix,
                                                        &diff_for_list.split_rows[ix],
                                                        font_size,
                                                        row_height,
                                                        sel_line,
                                                        horiz_offset,
                                                        cx,
                                                    ),
                                                    DiffMode::Unified => render_unified_row(
                                                        ix,
                                                        &diff_for_list.unified_rows[ix],
                                                        font_size,
                                                        row_height,
                                                        sel_line,
                                                        horiz_offset,
                                                        cx,
                                                    ),
                                                })
                                                .collect()
                                        }),
                                    )
                                    .track_scroll(self.diff_scroll.clone())
                                    .size_full(),
                                )
                            }),
                    )
                    // Right-edge interactive Minimap
                    .when(row_count > 0, |el| {
                        el.child(self.render_minimap(
                            diff_arc.as_ref().unwrap(),
                            row_count,
                            row_height,
                            cx,
                        ))
                    }),
            )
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
                            .bg(Palette::accent_soft_bg())
                            .border_1()
                            .border_color(Palette::accent_soft_border())
                            .text_size(px(10.5))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(Palette::accent_text())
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
                                    .child(format!("+{}", file.additions)),
                            )
                            .child(
                                div()
                                    .text_color(Palette::del_text())
                                    .child(format!("-{}", file.deletions)),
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
                    // Copy path:line button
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
                    // Open in external editor button
                    .child(
                        div()
                            .id("btn-open-editor")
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
                                this.open_selected_in_editor(cx);
                            }))
                            .child(
                                svg()
                                    .path("icons/external.svg")
                                    .size(px(11.0))
                                    .text_color(Palette::text_muted()),
                            )
                            .child(t("Open")),
                    )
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
        scope_tag: &'static str,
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
                            .font_family("Menlo")
                            .text_size(px(9.5))
                            .text_color(Palette::text_muted())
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
                        .child(format!("HEAD ({branch})"))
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
                                .child(t("Working Tree"))
                                .children(horiz_pill),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .children(hunk_widget)
                                .child(
                                    div()
                                        .px(px(5.0))
                                        .py(px(0.5))
                                        .rounded(px(3.5))
                                        .bg(Palette::add_row_bg())
                                        .font_family("Menlo")
                                        .text_size(px(9.5))
                                        .text_color(Palette::untracked_text())
                                        .child(scope_tag),
                                ),
                        ),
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
                        .child(if is_zh() {
                            format!("HEAD ({branch}) → 工作区")
                        } else {
                            format!("HEAD ({branch}) → Working Tree")
                        })
                        .children(horiz_pill),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .children(hunk_widget)
                        .child(
                            div()
                                .px(px(5.0))
                                .py(px(0.5))
                                .rounded(px(3.5))
                                .bg(Palette::add_row_bg())
                                .font_family("Menlo")
                                .text_size(px(9.5))
                                .text_color(Palette::untracked_text())
                                .child(format!("{} · {scope_tag}", t("Unified"))),
                        ),
                ),
        }
    }

    fn render_minimap(
        &self,
        diff: &Arc<RenderedFileDiff>,
        total_rows: usize,
        row_height: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let marks: Vec<MinimapMark> = match self.diff_mode {
            DiffMode::Split => diff.split_marks.clone(),
            DiffMode::Unified => diff.unified_marks.clone(),
        };
        let marks_paint = Arc::new(marks);
        let scroll_y: f32 = {
            let off = self.diff_scroll.0.borrow().base_handle.offset();
            let y: f32 = off.y.into();
            (-y).max(0.0)
        };
        let total_content_h = (total_rows as f32 * row_height).max(1.0);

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
                cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                    let win_h: f32 = window.viewport_size().height.into();
                    let top_offset = 38.0 + 36.0 + 25.0;
                    let usable_h = (win_h - top_offset - 24.0).max(1.0);
                    let y: f32 = ev.position.y.into();
                    let frac = ((y - top_offset) / usable_h).clamp(0.0, 1.0);
                    let target_row =
                        ((frac * total_rows as f32) as usize).min(total_rows.saturating_sub(1));
                    this.diff_scroll
                        .scroll_to_item(target_row, ScrollStrategy::Center);
                    cx.notify();
                }),
            )
            .child(
                canvas(
                    move |bounds, _, _| bounds,
                    move |bounds: Bounds<Pixels>, _, window, _| {
                        if total_rows == 0 {
                            return;
                        }
                        let height_f: f32 = bounds.size.height.into();
                        let width_f: f32 = bounds.size.width.into();
                        let ox: f32 = bounds.origin.x.into();
                        let oy: f32 = bounds.origin.y.into();

                        // Paint viewport indicator rectangle
                        let vp_top_frac = (scroll_y / total_content_h).clamp(0.0, 1.0);
                        let vp_h_frac = (height_f / total_content_h).clamp(0.06, 1.0);
                        let vp_y = oy + vp_top_frac * height_f;
                        let vp_h = (vp_h_frac * height_f).min(height_f - (vp_y - oy)).max(14.0);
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

                        for mark in marks_paint.iter() {
                            let frac = mark.row_index as f32 / total_rows as f32;
                            let y = oy + frac * height_f;
                            let h = (height_f / total_rows as f32).clamp(2.5, 6.0);
                            let color = match mark.kind {
                                LineKind::Added => Palette::minimap_add(),
                                LineKind::Deleted => Palette::minimap_del(),
                                LineKind::Context => continue,
                            };
                            window.paint_quad(fill(
                                Bounds::new(
                                    point(px(ox + 2.0), px(y)),
                                    size(px((width_f - 4.0).max(4.0)), px(h)),
                                ),
                                color,
                            ));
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
    cx: &mut Context<BatchDiffWorkspace>,
) -> gpui::AnyElement {
    match row {
        SplitRow::HunkHeader {
            header,
            expandable_lines,
        } => render_hunk_header(ix, header, *expandable_lines, row_height, cx),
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

            div()
                .id(SharedString::from(format!("split-row-{ix}")))
                .h(px(row_height))
                .w_full()
                .flex()
                .overflow_hidden()
                .when(is_line_selected, |el| {
                    el.border_b_1().border_color(Palette::accent_soft_border())
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.selected_line_no = line_target;
                    cx.notify();
                }))
                .child(render_split_cell(left.as_ref(), font_size, horiz_offset, true))
                .child(render_split_cell(right.as_ref(), font_size, horiz_offset, false))
                .into_any_element()
        }
    }
}

fn render_split_cell(
    cell: Option<&SplitCell>,
    font_size: f32,
    horiz_offset: f32,
    has_right_border: bool,
) -> impl IntoElement {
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
        return base.bg(Palette::empty_cell_bg());
    };

    let (row_bg, gutter_bg, gutter_fg, sign, sign_fg) = match c.kind {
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

    let styled = if c.line.highlights.is_empty() {
        StyledText::new(c.line.text.clone())
    } else {
        StyledText::new(c.line.text.clone()).with_highlights(c.line.highlights.clone())
    };

    base.bg(row_bg)
        .font_family("Menlo")
        .text_size(px(font_size))
        .child(
            div()
                .w(px(42.0))
                .h_full()
                .flex_shrink_0()
                .bg(gutter_bg)
                .pr(px(7.0))
                .flex()
                .items_center()
                .justify_end()
                .text_size(px((font_size - 1.5).max(9.5)))
                .text_color(gutter_fg)
                .child(c.line_no.to_string()),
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
                .child(sign),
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
}

fn render_unified_row(
    ix: usize,
    row: &UnifiedRow,
    font_size: f32,
    row_height: f32,
    selected_line: Option<usize>,
    horiz_offset: f32,
    cx: &mut Context<BatchDiffWorkspace>,
) -> gpui::AnyElement {
    match row {
        UnifiedRow::HunkHeader {
            header,
            expandable_lines,
        } => render_hunk_header(ix, header, *expandable_lines, row_height, cx),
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
        } => {
            let line_target = new_line.or(*old_line);
            let is_line_selected = line_target.is_some() && line_target == selected_line;
            let (row_bg, gutter_bg, gutter_fg, sign, sign_fg) = match kind {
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

            let styled = if line.highlights.is_empty() {
                StyledText::new(line.text.clone())
            } else {
                StyledText::new(line.text.clone()).with_highlights(line.highlights.clone())
            };

            div()
                .id(SharedString::from(format!("uni-row-{ix}")))
                .h(px(row_height))
                .w_full()
                .bg(row_bg)
                .when(is_line_selected, |el| {
                    el.border_b_1().border_color(Palette::accent_soft_border())
                })
                .flex()
                .items_center()
                .overflow_hidden()
                .font_family("Menlo")
                .text_size(px(font_size))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.selected_line_no = line_target;
                    cx.notify();
                }))
                .child(
                    div()
                        .w(px(40.0))
                        .h_full()
                        .flex_shrink_0()
                        .bg(gutter_bg)
                        .pr(px(6.0))
                        .flex()
                        .items_center()
                        .justify_end()
                        .text_size(px((font_size - 1.5).max(9.5)))
                        .text_color(gutter_fg)
                        .child(old_line.map(|n| n.to_string()).unwrap_or_default()),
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
                        .child(new_line.map(|n| n.to_string()).unwrap_or_default()),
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
                        .child(sign),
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

    div()
        .id(SharedString::from(format!("hunk-hdr-{ix}")))
        .h(px(row_height))
        .w_full()
        .bg(Palette::hunk_bg())
        .border_y_1()
        .border_color(Palette::hunk_border())
        .px(px(10.0))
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
                .truncate()
                .text_color(Palette::hunk_text())
                .child(header.to_string()),
        )
        .child(
            div()
                .id(SharedString::from(format!("hunk-expand-{ix}")))
                .px(px(6.0))
                .rounded(px(3.5))
                .cursor_pointer()
                .text_size(px(10.0))
                .text_color(Palette::text_muted())
                .hover(|s| {
                    s.bg(Palette::control_hover())
                        .text_color(Palette::text_primary())
                })
                .on_click(cx.listener(|this, _, _, cx| {
                    this.expand_context(cx);
                }))
                .child(expand_label),
        )
        .into_any_element()
}
