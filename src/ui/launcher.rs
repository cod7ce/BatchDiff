use std::path::PathBuf;
use std::process::Command;

use gpui::prelude::FluentBuilder;
use gpui::{
    Context, Focusable, InteractiveElement, IntoElement, MouseButton, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, Window, div, px, svg,
};
use gpui_component::input::Input;
use gpui_component::tooltip::Tooltip;

use crate::git::discovery::{scan_git_repos_in_dir, shorten_home};
use crate::locale::{is_zh, t};
use crate::model::{BatchOrigin, CustomGroup, TabSpec};
use crate::theme::Palette;
use crate::ui::app_view::{BatchDiffWorkspace, LauncherTab, PreferencesTab};

impl BatchDiffWorkspace {
    pub fn open_launcher(&mut self, tab: LauncherTab, window: &mut Window, cx: &mut Context<Self>) {
        self.show_launcher = true;
        self.launcher_tab = tab;
        if tab == LauncherTab::AutoMatch {
            self.launcher_search_input
                .read(cx)
                .focus_handle(cx)
                .focus(window);
        } else if self.group_dir_input.read(cx).value().is_empty() {
            if let Some(home) = std::env::var_os("HOME") {
                let default_ws = PathBuf::from(home).join("Workspace");
                let initial = if default_ws.is_dir() {
                    shorten_home(&default_ws)
                } else {
                    "~/.t3/worktrees".to_string()
                };
                self.group_dir_input
                    .update(cx, |s, cx| s.set_value(initial, window, cx));
                self.scan_group_dir_input(cx);
            }
        }
        cx.notify();
    }

    pub fn start_new_group_draft(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.editing_group_id = None;
        self.draft_selected_paths.clear();
        self.group_name_input
            .update(cx, |s, cx| s.set_value("", window, cx));
        self.group_name_input
            .read(cx)
            .focus_handle(cx)
            .focus(window);
        cx.notify();
    }

    pub fn load_group_into_draft(
        &mut self,
        group: CustomGroup,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.editing_group_id = Some(group.id.clone());
        self.draft_selected_paths = group.repo_paths.clone();
        self.group_name_input
            .update(cx, |s, cx| s.set_value(group.name.clone(), window, cx));
        if let Some(dir) = group.base_dir.clone() {
            self.group_dir_input
                .update(cx, |s, cx| s.set_value(dir, window, cx));
            self.scan_group_dir_input(cx);
        }
        cx.notify();
    }

    pub fn edit_batch_as_custom_group(
        &mut self,
        batch_idx: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.show_launcher = true;
        self.show_preferences = false;
        self.launcher_tab = LauncherTab::CustomGroup;
        self.editing_group_id = None;

        if let Some(batch) = batch_idx.and_then(|ix| self.batches.get(ix)).cloned() {
            let initial_name = if matches!(batch.origin, BatchOrigin::AutoIteration) {
                batch.display_name.to_uppercase()
            } else {
                batch.display_name.clone()
            };
            self.group_name_input.update(cx, |s, cx| {
                s.set_value(initial_name, window, cx);
            });
            self.draft_selected_paths = batch.repos.iter().map(|r| r.path.clone()).collect();
            self.scanned_candidates = batch
                .repos
                .iter()
                .map(|r| crate::model::ScannedRepoCandidate {
                    display_name: r.repo_name.clone(),
                    path: r.path.clone(),
                    branch: r.branch.clone(),
                    dirty_count: r.files.len(),
                })
                .collect();
        } else {
            self.start_new_group_draft(window, cx);
            return;
        }
        self.group_name_input
            .read(cx)
            .focus_handle(cx)
            .focus(window);
        cx.notify();
    }

    pub fn scan_group_dir_path(&mut self, dir: PathBuf, cx: &mut Context<Self>) {
        self.is_scanning_dir = true;
        cx.notify();

        let task = cx.spawn(async move |this, cx| {
            let candidates = cx
                .background_executor()
                .spawn(async move { scan_git_repos_in_dir(&dir) })
                .await;

            let _ = this.update(cx, |this, cx| {
                this.is_scanning_dir = false;
                this.scanned_candidates = candidates;
                cx.notify();
            });
        });

        self._dir_scan_task = Some(task);
    }

    pub fn scan_group_dir_input(&mut self, cx: &mut Context<Self>) {
        let raw = self.group_dir_input.read(cx).value().trim().to_string();
        if raw.is_empty() {
            self.scanned_candidates.clear();
            cx.notify();
            return;
        }
        let expanded = expand_tilde(&raw);
        self.scan_group_dir_path(expanded, cx);
    }

    pub fn browse_folder_for_group(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let current_raw = self.group_dir_input.read(cx).value().trim().to_string();
        let default_loc = if !current_raw.is_empty() {
            let p = expand_tilde(&current_raw);
            if p.is_dir() { Some(p) } else { None }
        } else {
            None
        };

        let task = cx.spawn_in(window, async move |this, cx| {
            let picked = cx
                .background_executor()
                .spawn(async move {
                    let script = match default_loc {
                        Some(p) => format!(
                            "POSIX path of (choose folder with prompt \"Select folder containing Git repos\" default location (POSIX file \"{}\"))",
                            p.display().to_string().replace('"', "\\\"")
                        ),
                        None => "POSIX path of (choose folder with prompt \"Select folder containing Git repos\")".to_string(),
                    };
                    let out = Command::new("osascript")
                        .arg("-e")
                        .arg(script)
                        .output()
                        .ok()?;
                    if !out.status.success() {
                        return None;
                    }
                    let path_str = String::from_utf8_lossy(&out.stdout).trim().to_string();
                    if path_str.is_empty() {
                        None
                    } else {
                        Some(PathBuf::from(path_str.trim_end_matches('/')))
                    }
                })
                .await;

            if let Some(dir) = picked {
                let _ = this.update_in(cx, |this, window, cx| {
                    let display = shorten_home(&dir);
                    this.group_dir_input
                        .update(cx, |s, cx| s.set_value(display, window, cx));
                    this.scan_group_dir_path(dir, cx);
                });
            }
        });

        self._dir_scan_task = Some(task);
    }

    pub fn save_draft_group_and_open(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.draft_selected_paths.is_empty() {
            self.set_toast(t("Select at least one Git repo first"), cx);
            return;
        }
        let mut name = self.group_name_input.read(cx).value().trim().to_string();
        if name.is_empty() {
            let dir_val = self.group_dir_input.read(cx).value().trim().to_string();
            let fallback = PathBuf::from(dir_val.trim_end_matches('/'))
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| format!("Group {}", self.store.custom_groups.len() + 1));
            name = fallback;
        }

        let base_dir = {
            let v = self.group_dir_input.read(cx).value().trim().to_string();
            if v.is_empty() { None } else { Some(v) }
        };

        let group_id = self.editing_group_id.clone().unwrap_or_else(|| {
            format!("grp-{}", chrono::Utc::now().timestamp_millis())
        });

        let group = CustomGroup {
            id: group_id.clone(),
            name: name.clone(),
            base_dir,
            repo_paths: self.draft_selected_paths.clone(),
        };

        self.store.upsert_custom_group(group.clone());
        self.editing_group_id = None;
        self.draft_selected_paths.clear();
        self.group_name_input
            .update(cx, |s, cx| s.set_value("", window, cx));
        self.show_launcher = false;
        self.focus.focus(window);

        self.load_and_open_custom_group(group, cx);
    }

    pub fn render_launcher_modal(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let mode = self.launcher_tab;

        div()
            .id("launcher-backdrop")
            .occlude()
            .absolute()
            .top(px(38.0))
            .left(px(0.0))
            .right(px(0.0))
            .bottom(px(0.0))
            .bg(gpui::rgba(0x090b10aa))
            .flex()
            .items_start()
            .justify_center()
            .pt(px(28.0))
            .on_click(cx.listener(|this, _, window, cx| {
                this.show_launcher = false;
                this.focus.focus(window);
                cx.notify();
            }))
            .child(
                div()
                    .id("launcher-modal")
                    .w(px(700.0))
                    .h(px(530.0))
                    .bg(Palette::popover_bg())
                    .border_1()
                    .border_color(Palette::border_strong())
                    .rounded(px(12.0))
                    .shadow_lg()
                    .flex()
                    .flex_col()
                    .overflow_hidden()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| {
                        cx.stop_propagation();
                    })
                    // Modal Header with Mode Switcher
                    .child(
                        div()
                            .h(px(44.0))
                            .px(px(14.0))
                            .bg(Palette::titlebar_bg())
                            .border_b_1()
                            .border_color(Palette::border())
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .w(px(396.0))
                                    .flex()
                                    .items_center()
                                    .bg(Palette::pill_track_bg())
                                    .border_1()
                                    .border_color(Palette::border())
                                    .rounded(px(7.0))
                                    .p(px(2.0))
                                    .gap(px(2.0))
                                    .child(self.render_launcher_tab_btn(
                                        LauncherTab::AutoMatch,
                                        t("Auto-Match Iterations"),
                                        cx,
                                    ))
                                    .child(self.render_launcher_tab_btn(
                                        LauncherTab::CustomGroup,
                                        t("Custom Groups"),
                                        cx,
                                    )),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.0))
                                    .child(
                                        div()
                                            .id("btn-launcher-reset-rev")
                                            .px(px(7.0))
                                            .py(px(3.0))
                                            .rounded(px(5.0))
                                            .text_size(px(10.5))
                                            .text_color(Palette::text_muted())
                                            .cursor_pointer()
                                            .hover(|s| {
                                                s.bg(Palette::row_hover())
                                                    .text_color(Palette::text_primary())
                                            })
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                if let Some(batch_id) =
                                                    this.active_batch().map(|b| b.id.clone())
                                                {
                                                    this.store.clear_batch_reviewed(&batch_id);
                                                    this.rebuild_sidebar_rows(cx);
                                                    this.set_toast(
                                                        t("Reset reviewed state for active batch"),
                                                        cx,
                                                    );
                                                }
                                            }))
                                            .child(t("Reset ✓")),
                                    )
                                    .child(
                                        div()
                                            .id("btn-launcher-rescan")
                                            .px(px(7.0))
                                            .py(px(3.0))
                                            .rounded(px(5.0))
                                            .text_size(px(10.5))
                                            .text_color(Palette::accent_text())
                                            .cursor_pointer()
                                            .hover(|s| s.bg(Palette::row_hover()))
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.start_initial_scan(cx);
                                            }))
                                            .child(t("Rescan")),
                                    )
                                    .child(
                                        div()
                                            .id("btn-launcher-close")
                                            .w(px(22.0))
                                            .h(px(22.0))
                                            .rounded(px(5.0))
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .cursor_pointer()
                                            .text_size(px(13.0))
                                            .text_color(Palette::text_muted())
                                            .hover(|s| {
                                                s.bg(Palette::row_hover())
                                                    .text_color(Palette::text_primary())
                                            })
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.show_launcher = false;
                                                this.focus.focus(window);
                                                cx.notify();
                                            }))
                                            .child("×"),
                                    ),
                            ),
                    )
                    // Modal Body
                    .child(match mode {
                        LauncherTab::AutoMatch => self.render_auto_match_body(cx).into_any_element(),
                        LauncherTab::CustomGroup => {
                            self.render_custom_group_body(cx).into_any_element()
                        }
                    }),
            )
    }

    fn render_launcher_tab_btn(
        &self,
        tab: LauncherTab,
        label: &'static str,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let active = self.launcher_tab == tab;
        div()
            .id(SharedString::from(format!("launcher-tab-{label}")))
            .h(px(24.0))
            .px(px(8.0))
            .rounded(px(5.0))
            .cursor_pointer()
            .flex_1()
            .min_w_0()
            .flex()
            .items_center()
            .justify_center()
            .whitespace_nowrap()
            .bg(if active {
                Palette::seg_active_bg()
            } else {
                gpui::transparent_black()
            })
            .text_size(px(11.5))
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
            .on_click(cx.listener(move |this, _, window, cx| {
                this.open_launcher(tab, window, cx);
            }))
            .child(label)
    }

    fn render_auto_match_body(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let scope = self.diff_scope;
        let query = self.launcher_query.trim().to_lowercase();

        let auto_batches: Vec<(usize, _)> = self
            .batches
            .iter()
            .enumerate()
            .filter(|(_, b)| matches!(b.origin, BatchOrigin::AutoIteration))
            .filter(|(_, b)| {
                query.is_empty()
                    || b.display_name.to_lowercase().contains(&query)
                    || b.repos
                        .iter()
                        .any(|r| r.repo_name.to_lowercase().contains(&query))
            })
            .collect();

        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .p(px(12.0))
            .gap(px(10.0))
            // Search box
            .child(
                div()
                    .h(px(30.0))
                    .px(px(9.0))
                    .rounded(px(7.0))
                    .bg(Palette::input_bg())
                    .border_1()
                    .border_color(Palette::border_strong())
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .child(
                        svg()
                            .path("icons/search.svg")
                            .size(px(13.0))
                            .text_color(Palette::text_dim()),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(
                                Input::new(&self.launcher_search_input)
                                    .appearance(false)
                                    .px_0()
                                    .py_0()
                                    .h_full()
                                    .text_size(px(12.0)),
                            ),
                    )
                    .child(
                        div()
                            .id("btn-launcher-rules")
                            .px(px(6.0))
                            .py(px(2.0))
                            .rounded(px(4.5))
                            .bg(Palette::control_bg())
                            .border_1()
                            .border_color(Palette::border_subtle())
                            .cursor_pointer()
                            .hover(|s| {
                                s.bg(Palette::control_hover())
                                    .border_color(Palette::border_strong())
                            })
                            .flex()
                            .items_center()
                            .gap(px(4.0))
                            .flex_shrink_0()
                            .tooltip(|window, cx| {
                                Tooltip::new(t("Configure auto-match rules")).build(window, cx)
                            })
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.open_preferences_tab(PreferencesTab::AutoMatch, window, cx);
                            }))
                            .child(
                                div()
                                    .font_family("Menlo")
                                    .text_size(px(9.5))
                                    .text_color(Palette::text_muted())
                                    .child(self.active_rules_summary()),
                            )
                            .child(
                                svg()
                                    .path("icons/settings.svg")
                                    .size(px(10.5))
                                    .text_color(Palette::text_dim()),
                            ),
                    ),
            )
            // Iteration list
            .child(
                div()
                    .id("auto-match-list")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .gap(px(3.0))
                    .when(auto_batches.is_empty(), |el| {
                        el.child(
                            div()
                                .p(px(20.0))
                                .text_size(px(12.0))
                                .text_color(Palette::text_dim())
                                .child(t("No matching batches found for active auto-match rules.")),
                        )
                    })
                    .children(auto_batches.into_iter().map(|(_, b)| {
                        let bid = b.id.clone();
                        let dirty = b.dirty_repo_count(scope);
                        let total = b.total_repo_count();
                        let files = b.file_count(scope);
                        let (add, del) = b.stats_in_scope(scope);
                        let is_open = self.open_tabs.iter().any(|t| {
                            matches!(t, TabSpec::AutoBatch { batch_id } if batch_id == &bid)
                        });
                        let repo_preview: String = b
                            .repos
                            .iter()
                            .take(4)
                            .map(|r| r.repo_name.as_str())
                            .collect::<Vec<_>>()
                            .join(", ");

                        div()
                            .id(SharedString::from(format!("auto-batch-row-{bid}")))
                            .px(px(10.0))
                            .py(px(8.0))
                            .rounded(px(7.0))
                            .cursor_pointer()
                            .bg(Palette::editor_bg())
                            .border_1()
                            .border_color(if is_open {
                                Palette::accent_soft_border()
                            } else {
                                Palette::border_subtle()
                            })
                            .hover(|s| s.bg(Palette::row_hover()))
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(10.0))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.open_or_focus_tab(
                                    TabSpec::AutoBatch {
                                        batch_id: bid.clone(),
                                    },
                                    cx,
                                );
                                this.show_launcher = false;
                                this.focus.focus(window);
                            }))
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(2.0))
                                    .min_w_0()
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(px(6.0))
                                            .child(
                                                div()
                                                    .w(px(7.0))
                                                    .h(px(7.0))
                                                    .rounded_full()
                                                    .bg(if dirty > 0 {
                                                        Palette::add_text()
                                                    } else {
                                                        Palette::text_dim()
                                                    }),
                                            )
                                            .child(
                                                div()
                                                    .text_size(px(12.5))
                                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                                    .text_color(Palette::text_primary())
                                                    .child(b.display_name.to_uppercase()),
                                            )
                                            .when(is_open, |el| {
                                                el.child(
                                                    div()
                                                        .px(px(5.0))
                                                        .rounded(px(4.0))
                                                        .bg(Palette::accent_soft_bg())
                                                        .text_size(px(9.5))
                                                        .text_color(Palette::accent_text())
                                                        .child(t("Tab Open")),
                                                )
                                            }),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(10.5))
                                            .text_color(Palette::text_dim())
                                            .truncate()
                                            .child(if b.repos.len() > 4 {
                                                format!("{repo_preview} +{} more", b.repos.len() - 4)
                                            } else {
                                                repo_preview
                                            }),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.0))
                                    .flex_shrink_0()
                                    .font_family("Menlo")
                                    .text_size(px(10.5))
                                    .child(
                                        div()
                                            .text_color(Palette::text_muted())
                                            .child(if is_zh() {
                                                format!("{dirty}/{total} 仓库 · {files} 文件")
                                            } else {
                                                format!("{dirty}/{total} repos · {files} files")
                                            }),
                                    )
                                    .when(add > 0 || del > 0, |el| {
                                        el.child(
                                            div()
                                                .flex()
                                                .gap(px(4.0))
                                                .child(
                                                    div()
                                                        .text_color(Palette::add_text())
                                                        .child(format!("+{add}")),
                                                )
                                                .child(
                                                    div()
                                                        .text_color(Palette::del_text())
                                                        .child(format!("-{del}")),
                                                ),
                                        )
                                    }),
                            )
                    })),
            )
    }

    fn render_custom_group_body(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let groups = self.store.custom_groups.clone();
        let candidates = self.scanned_candidates.clone();
        let selected_count = self.draft_selected_paths.len();
        let is_editing = self.editing_group_id.is_some();

        div()
            .flex_1()
            .min_h_0()
            .flex()
            .overflow_hidden()
            // Left Column: Saved Groups
            .child(
                div()
                    .w(px(216.0))
                    .h_full()
                    .flex_shrink_0()
                    .bg(Palette::sidebar_bg())
                    .border_r_1()
                    .border_color(Palette::border())
                    .p(px(10.0))
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(Palette::text_muted())
                                    .child(if is_zh() {
                                        format!("已保存分组 ({})", groups.len())
                                    } else {
                                        format!("Saved Groups ({})", groups.len())
                                    }),
                            )
                            .child(
                                div()
                                    .id("btn-new-group-draft")
                                    .px(px(6.0))
                                    .py(px(2.0))
                                    .rounded(px(4.0))
                                    .bg(Palette::control_bg())
                                    .border_1()
                                    .border_color(Palette::border_strong())
                                    .cursor_pointer()
                                    .text_size(px(10.0))
                                    .text_color(Palette::accent_text())
                                    .hover(|s| s.bg(Palette::control_hover()))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.start_new_group_draft(window, cx);
                                    }))
                                    .child(t("+ New")),
                            ),
                    )
                    .child(
                        div()
                            .id("saved-groups-scroll")
                            .flex_1()
                            .min_h_0()
                            .overflow_y_scroll()
                            .flex()
                            .flex_col()
                            .gap(px(4.0))
                            .when(groups.is_empty(), |el| {
                                el.child(
                                    div()
                                        .p(px(8.0))
                                        .text_size(px(11.0))
                                        .text_color(Palette::text_dim())
                                        .child(t("No custom groups yet. Pick a directory on the right and check repositories to create one.")),
                                )
                            })
                            .children(groups.into_iter().map(|g| {
                                let g_open = g.clone();
                                let g_edit = g.clone();
                                let gid_del = g.id.clone();
                                let editing_this =
                                    self.editing_group_id.as_deref() == Some(g.id.as_str());

                                div()
                                    .id(SharedString::from(format!("saved-grp-{}", g.id)))
                                    .p(px(8.0))
                                    .rounded(px(6.0))
                                    .cursor_pointer()
                                    .bg(if editing_this {
                                        Palette::row_selected()
                                    } else {
                                        Palette::editor_bg()
                                    })
                                    .border_1()
                                    .border_color(if editing_this {
                                        Palette::accent_soft_border()
                                    } else {
                                        Palette::border_subtle()
                                    })
                                    .hover(|s| s.bg(Palette::row_hover()))
                                    .flex()
                                    .flex_col()
                                    .gap(px(4.0))
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.show_launcher = false;
                                        this.focus.focus(window);
                                        this.load_and_open_custom_group(g_open.clone(), cx);
                                    }))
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
                                                    .gap(px(5.0))
                                                    .min_w_0()
                                                    .child(
                                                        div()
                                                            .text_size(px(10.0))
                                                            .text_color(Palette::accent_text())
                                                            .child("◈"),
                                                    )
                                                    .child(
                                                        div()
                                                            .text_size(px(11.5))
                                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                                            .text_color(Palette::text_primary())
                                                            .truncate()
                                                            .child(g.name.clone()),
                                                    ),
                                            )
                                            .child(
                                                div()
                                                    .flex()
                                                    .items_center()
                                                    .gap(px(4.0))
                                                    .child(
                                                        div()
                                                            .id(SharedString::from(format!(
                                                                "grp-edit-{}",
                                                                g.id
                                                            )))
                                                            .px(px(4.0))
                                                            .rounded(px(3.0))
                                                            .text_size(px(9.5))
                                                            .text_color(Palette::text_muted())
                                                            .hover(|s| {
                                                                s.bg(Palette::control_hover())
                                                                    .text_color(
                                                                        Palette::text_primary(),
                                                                    )
                                                            })
                                                            .on_mouse_down(
                                                                MouseButton::Left,
                                                                |_, _, cx| cx.stop_propagation(),
                                                            )
                                                            .on_click(cx.listener(
                                                                move |this, _, window, cx| {
                                                                    this.load_group_into_draft(
                                                                        g_edit.clone(),
                                                                        window,
                                                                        cx,
                                                                    );
                                                                },
                                                            ))
                                                            .child(t("Edit")),
                                                    )
                                                    .child(
                                                        div()
                                                            .id(SharedString::from(format!(
                                                                "grp-del-{}",
                                                                g.id
                                                            )))
                                                            .px(px(3.0))
                                                            .text_size(px(11.0))
                                                            .text_color(Palette::text_dim())
                                                            .hover(|s| {
                                                                s.text_color(Palette::del_text())
                                                            })
                                                            .on_mouse_down(
                                                                MouseButton::Left,
                                                                |_, _, cx| cx.stop_propagation(),
                                                            )
                                                            .on_click(cx.listener(
                                                                move |this, _, _, cx| {
                                                                    this.delete_custom_group(
                                                                        &gid_del, cx,
                                                                    );
                                                                },
                                                            ))
                                                            .child("×"),
                                                    ),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(10.0))
                                            .text_color(Palette::text_dim())
                                            .child(if is_zh() {
                                                format!("{} 个仓库 · 点击打开标签页", g.repo_paths.len())
                                            } else {
                                                format!("{} repos · Click to open tab", g.repo_paths.len())
                                            }),
                                    )
                            })),
                    ),
            )
            // Right Column: Group Builder
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .p(px(12.0))
                    .flex()
                    .flex_col()
                    .gap(px(9.0))
                    // Step 1: Group Name
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(4.0))
                            .child(
                                div()
                                    .text_size(px(10.5))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(Palette::text_muted())
                                    .child(if is_editing {
                                        t("Edit Group Name")
                                    } else {
                                        t("1. Group Name")
                                    }),
                            )
                            .child(
                                div()
                                    .h(px(28.0))
                                    .px(px(8.0))
                                    .rounded(px(6.0))
                                    .bg(Palette::input_bg())
                                    .border_1()
                                    .border_color(Palette::border_strong())
                                    .flex()
                                    .items_center()
                                    .child(
                                        Input::new(&self.group_name_input)
                                            .appearance(false)
                                            .px_0()
                                            .py_0()
                                            .h_full()
                                            .text_size(px(12.0)),
                                    ),
                            ),
                    )
                    // Step 2: Directory Picker + Quick Presets
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(5.0))
                            .child(
                                div()
                                    .text_size(px(10.5))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(Palette::text_muted())
                                    .child(t("2. Scan Directory for Git Repos")),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(6.0))
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .h(px(28.0))
                                            .px(px(8.0))
                                            .rounded(px(6.0))
                                            .bg(Palette::input_bg())
                                            .border_1()
                                            .border_color(Palette::border_strong())
                                            .flex()
                                            .items_center()
                                            .child(
                                                Input::new(&self.group_dir_input)
                                                    .appearance(false)
                                                    .px_0()
                                                    .py_0()
                                                    .h_full()
                                                    .text_size(px(12.0)),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .id("btn-browse-dir")
                                            .h(px(28.0))
                                            .px(px(9.0))
                                            .rounded(px(6.0))
                                            .bg(Palette::control_bg())
                                            .border_1()
                                            .border_color(Palette::border_strong())
                                            .cursor_pointer()
                                            .flex()
                                            .items_center()
                                            .text_size(px(11.0))
                                            .text_color(Palette::text_primary())
                                            .hover(|s| s.bg(Palette::control_hover()))
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.browse_folder_for_group(window, cx);
                                            }))
                                            .child(t("Browse…")),
                                    )
                                    .child(
                                        div()
                                            .id("btn-scan-dir")
                                            .h(px(28.0))
                                            .px(px(9.0))
                                            .rounded(px(6.0))
                                            .bg(Palette::chip_active_bg())
                                            .border_1()
                                            .border_color(Palette::chip_active_border())
                                            .cursor_pointer()
                                            .flex()
                                            .items_center()
                                            .text_size(px(11.0))
                                            .text_color(Palette::chip_active_text())
                                            .hover(|s| s.bg(Palette::row_selected()))
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.scan_group_dir_input(cx);
                                            }))
                                            .child(t("Scan")),
                                    ),
                            )
                            // Quick path presets
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(5.0))
                                    .children(
                                        ["~/Workspace", "~/Workspace/Personal", "~/.t3/worktrees"]
                                            .into_iter()
                                            .map(|preset| {
                                                div()
                                                    .id(SharedString::from(format!(
                                                        "preset-{preset}"
                                                    )))
                                                    .px(px(6.0))
                                                    .py(px(1.5))
                                                    .rounded(px(4.0))
                                                    .bg(Palette::editor_bg())
                                                    .border_1()
                                                    .border_color(Palette::border())
                                                    .cursor_pointer()
                                                    .font_family("Menlo")
                                                    .text_size(px(9.5))
                                                    .text_color(Palette::text_muted())
                                                    .hover(|s| {
                                                        s.bg(Palette::row_hover())
                                                            .text_color(Palette::text_primary())
                                                    })
                                                    .on_click(cx.listener(
                                                        move |this, _, window, cx| {
                                                            this.group_dir_input.update(
                                                                cx,
                                                                |s, cx| {
                                                                    s.set_value(preset, window, cx)
                                                                },
                                                            );
                                                            this.scan_group_dir_input(cx);
                                                        },
                                                    ))
                                                    .child(preset)
                                            }),
                                    ),
                            ),
                    )
                    // Step 3: Repo checklist
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_size(px(10.5))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(Palette::text_muted())
                                    .child(if self.is_scanning_dir {
                                        t("Scanning…").to_string()
                                    } else if is_zh() {
                                        format!("3. 选择仓库（发现 {} 个）", candidates.len())
                                    } else {
                                        format!("3. Pick Repositories ({} found)", candidates.len())
                                    }),
                            )
                            .when(!candidates.is_empty(), |el| {
                                el.child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(8.0))
                                        .child(
                                            div()
                                                .id("btn-select-all-repos")
                                                .text_size(px(10.0))
                                                .text_color(Palette::accent_text())
                                                .cursor_pointer()
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    for c in &this.scanned_candidates {
                                                        if !this
                                                            .draft_selected_paths
                                                            .contains(&c.path)
                                                        {
                                                            this.draft_selected_paths
                                                                .push(c.path.clone());
                                                        }
                                                    }
                                                    cx.notify();
                                                }))
                                                .child(t("Select All")),
                                        )
                                        .child(
                                            div()
                                                .id("btn-clear-repos")
                                                .text_size(px(10.0))
                                                .text_color(Palette::text_muted())
                                                .cursor_pointer()
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.draft_selected_paths.clear();
                                                    cx.notify();
                                                }))
                                                .child(t("Clear")),
                                        ),
                                )
                            }),
                    )
                    .child(
                        div()
                            .id("scanned-repos-scroll")
                            .flex_1()
                            .min_h_0()
                            .overflow_y_scroll()
                            .rounded(px(7.0))
                            .bg(Palette::input_bg())
                            .border_1()
                            .border_color(Palette::border())
                            .p(px(5.0))
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .when(candidates.is_empty() && !self.is_scanning_dir, |el| {
                                el.child(
                                    div()
                                        .p(px(12.0))
                                        .text_size(px(11.0))
                                        .text_color(Palette::text_dim())
                                        .child(t("Click Browse… or enter a directory path and click Scan to discover Git repos/worktrees.")),
                                )
                            })
                            .children(candidates.into_iter().enumerate().map(|(ix, c)| {
                                let checked = self.draft_selected_paths.contains(&c.path);
                                let path_toggle = c.path.clone();

                                div()
                                    .id(SharedString::from(format!("cand-repo-{ix}")))
                                    .w_full()
                                    .h(px(28.0))
                                    .px(px(8.0))
                                    .rounded(px(5.0))
                                    .cursor_pointer()
                                    .bg(if checked {
                                        Palette::row_selected()
                                    } else {
                                        gpui::transparent_black()
                                    })
                                    .hover(|s| s.bg(Palette::row_hover()))
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap(px(8.0))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if let Some(pos) = this
                                            .draft_selected_paths
                                            .iter()
                                            .position(|p| p == &path_toggle)
                                        {
                                            this.draft_selected_paths.remove(pos);
                                        } else {
                                            this.draft_selected_paths.push(path_toggle.clone());
                                        }
                                        cx.notify();
                                    }))
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(px(7.0))
                                            .min_w_0()
                                            .child(
                                                div()
                                                    .w(px(14.0))
                                                    .h(px(14.0))
                                                    .rounded(px(3.5))
                                                    .border_1()
                                                    .border_color(if checked {
                                                        Palette::accent()
                                                    } else {
                                                        Palette::border_strong()
                                                    })
                                                    .bg(if checked {
                                                        Palette::accent()
                                                    } else {
                                                        gpui::transparent_black()
                                                    })
                                                    .flex()
                                                    .items_center()
                                                    .justify_center()
                                                    .when(checked, |el| {
                                                        el.child(
                                                            svg()
                                                                .path("icons/check.svg")
                                                                .size(px(10.0))
                                                                .text_color(Palette::window_bg()),
                                                        )
                                                    }),
                                            )
                                            .child(
                                                div()
                                                    .text_size(px(11.5))
                                                    .text_color(Palette::text_primary())
                                                    .truncate()
                                                    .child(c.display_name),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(px(6.0))
                                            .flex_shrink_0()
                                            .font_family("Menlo")
                                            .text_size(px(10.0))
                                            .child(
                                                div()
                                                    .px(px(5.0))
                                                    .rounded(px(3.5))
                                                    .bg(Palette::control_bg())
                                                    .text_color(Palette::text_muted())
                                                    .child(c.branch),
                                            )
                                            .when(c.dirty_count > 0, |el| {
                                                el.child(
                                                    div()
                                                        .text_color(Palette::add_text())
                                                        .child(format!("{}f", c.dirty_count)),
                                                )
                                            }),
                                    )
                            })),
                    )
                    // Footer CTA
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .pt(px(2.0))
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .text_color(Palette::text_muted())
                                    .child(if is_zh() {
                                        format!("已选 {selected_count} 个仓库（支持跨目录累加勾选）")
                                    } else {
                                        format!("Selected: {selected_count} repos (multi-folder supported)")
                                    }),
                            )
                            .child(
                                div()
                                    .id("btn-save-open-group")
                                    .h(px(28.0))
                                    .px(px(14.0))
                                    .rounded(px(6.0))
                                    .cursor_pointer()
                                    .bg(if selected_count > 0 {
                                        Palette::accent()
                                    } else {
                                        Palette::control_bg()
                                    })
                                    .flex()
                                    .items_center()
                                    .text_size(px(11.5))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(if selected_count > 0 {
                                        gpui::rgb(0xffffff).into()
                                    } else {
                                        Palette::text_dim()
                                    })
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.save_draft_group_and_open(window, cx);
                                    }))
                                    .child(if is_editing {
                                        t("Update & Open Tab")
                                    } else {
                                        t("Create & Open Tab")
                                    }),
                            ),
                    ),
            )
    }
}

fn expand_tilde(raw: &str) -> PathBuf {
    if let Some(rest) = raw.strip_prefix("~/")
        && let Some(home) = std::env::var_os("HOME")
    {
        return PathBuf::from(home).join(rest);
    }
    if raw == "~"
        && let Some(home) = std::env::var_os("HOME")
    {
        return PathBuf::from(home);
    }
    PathBuf::from(raw)
}
