use std::process::Command;

use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, Context, ImageSource, InteractiveElement, IntoElement, MouseButton, ParentElement,
    Resource, SharedString, StatefulInteractiveElement, Styled, Window, div, img,
    linear_color_stop, linear_gradient, px, rgb, rgba, svg,
};
use gpui_component::input::Input;

use crate::locale::{Language, is_zh, t};
use crate::model::ExternalEditor;
use crate::theme::Palette;
use crate::ui::app_view::{BatchDiffWorkspace, PreferencesTab};
use crate::updates::{FEED_URL, RELEASES_URL, UpdateState, VERSION};
use crate::workspace_theme::{ThemeMode, WorkspaceTheme};

impl BatchDiffWorkspace {
    pub fn render_preferences_modal(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let active_tab = self.preferences_tab;
        let is_dark = self.resolved_is_dark(window);

        div()
            .id("preferences-backdrop")
            .occlude()
            .absolute()
            .top(px(0.0))
            .left(px(0.0))
            .right(px(0.0))
            .bottom(px(0.0))
            .bg(if is_dark {
                gpui::rgba(0x06080d99)
            } else {
                gpui::rgba(0x0f172a45)
            })
            .flex()
            .items_center()
            .justify_center()
            .on_click(cx.listener(|this, _, window, cx| {
                this.show_preferences = false;
                this.focus.focus(window);
                cx.notify();
            }))
            .child(
                div()
                    .id("preferences-modal")
                    .w(px(680.0))
                    .h(px(560.0))
                    .bg(Palette::popover_bg())
                    .border_1()
                    .border_color(Palette::border_strong())
                    .rounded(px(12.0))
                    .shadow_lg()
                    .flex()
                    .overflow_hidden()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| {
                        cx.stop_propagation();
                    })
                    // Left Preferences Sidebar
                    .child(
                        div()
                            .w(px(172.0))
                            .h_full()
                            .flex_shrink_0()
                            .bg(Palette::sidebar_bg())
                            .border_r_1()
                            .border_color(Palette::border())
                            .p(px(12.0))
                            .flex()
                            .flex_col()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .px(px(8.0))
                                    .py(px(6.0))
                                    .text_size(px(13.0))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(Palette::text_primary())
                                    .child(t("Preferences")),
                            )
                            .child(self.render_pref_nav_item(
                                PreferencesTab::Appearance,
                                "appearance",
                                t("Appearance"),
                                cx,
                            ))
                            .child(self.render_pref_nav_item(
                                PreferencesTab::ExternalEditor,
                                "editor",
                                t("External Editor"),
                                cx,
                            ))
                            .child(self.render_pref_nav_item(
                                PreferencesTab::AutoMatch,
                                "auto-match",
                                t("Auto-Match"),
                                cx,
                            ))
                            .child(self.render_pref_nav_item(
                                PreferencesTab::Updates,
                                "updates",
                                t("Updates"),
                                cx,
                            )),
                    )
                    // Right Preferences Content
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .flex()
                            .flex_col()
                            .bg(Palette::editor_bg())
                            // Top close bar
                            .child(
                                div()
                                    .h(px(40.0))
                                    .px(px(16.0))
                                    .border_b_1()
                                    .border_color(Palette::border_subtle())
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .child(
                                        div()
                                            .text_size(px(13.0))
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(Palette::text_primary())
                                            .child(match active_tab {
                                                PreferencesTab::Appearance => t("Appearance"),
                                                PreferencesTab::ExternalEditor => {
                                                    t("External Editor")
                                                }
                                                PreferencesTab::AutoMatch => t("Auto-Match Rules"),
                                                PreferencesTab::Updates => t("Updates"),
                                            }),
                                    )
                                    .child(
                                        div()
                                            .id("btn-pref-close")
                                            .w(px(22.0))
                                            .h(px(22.0))
                                            .rounded(px(5.0))
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .cursor_pointer()
                                            .text_size(px(14.0))
                                            .text_color(Palette::text_muted())
                                            .hover(|s| {
                                                s.bg(Palette::row_hover())
                                                    .text_color(Palette::text_primary())
                                            })
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.show_preferences = false;
                                                this.focus.focus(window);
                                                cx.notify();
                                            }))
                                            .child("×"),
                                    ),
                            )
                            // Active Tab Body
                            .child(
                                div()
                                    .id("pref-body-scroll")
                                    .flex_1()
                                    .min_h_0()
                                    .overflow_y_scroll()
                                    .p(px(18.0))
                                    .child(match active_tab {
                                        PreferencesTab::Appearance => {
                                            self.render_appearance_tab(is_dark, cx).into_any_element()
                                        }
                                        PreferencesTab::ExternalEditor => {
                                            self.render_external_editor_tab(cx).into_any_element()
                                        }
                                        PreferencesTab::AutoMatch => {
                                            self.render_auto_match_tab(is_dark, cx).into_any_element()
                                        }
                                        PreferencesTab::Updates => {
                                            self.render_updates_tab(is_dark, cx).into_any_element()
                                        }
                                    }),
                            ),
                    ),
            )
    }

    fn render_pref_nav_item(
        &self,
        tab: PreferencesTab,
        id_suffix: &'static str,
        title: &'static str,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let active = self.preferences_tab == tab;
        div()
            .id(SharedString::from(format!("pref-nav-{id_suffix}")))
            .w_full()
            .px(px(10.0))
            .py(px(8.0))
            .rounded(px(7.0))
            .cursor_pointer()
            .bg(if active {
                Palette::seg_active_bg()
            } else {
                gpui::transparent_black()
            })
            .border_1()
            .border_color(if active {
                Palette::seg_active_border()
            } else {
                gpui::transparent_black()
            })
            .hover(|s| {
                s.bg(if active {
                    Palette::seg_active_bg()
                } else {
                    Palette::row_hover()
                })
            })
            .flex()
            .items_center()
            .on_click(cx.listener(move |this, _, window, cx| {
                this.preferences_tab = tab;
                if tab == PreferencesTab::AutoMatch {
                    this.prepare_auto_match_prefs(window, cx);
                }
                cx.notify();
            }))
            .child(
                div()
                    .text_size(px(12.5))
                    .font_weight(if active {
                        gpui::FontWeight::SEMIBOLD
                    } else {
                        gpui::FontWeight::MEDIUM
                    })
                    .text_color(if active {
                        Palette::seg_active_text()
                    } else {
                        Palette::text_secondary()
                    })
                    .child(title),
            )
    }

    fn render_external_editor_tab(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let current = self.store.external_editor;
        let current_label = current.display_name(&self.store.custom_editor_command, is_zh());

        // Sort editors: System Default first, then installed presets, then remaining presets, Custom last.
        let mut editors: Vec<(ExternalEditor, bool)> = ExternalEditor::ALL
            .iter()
            .copied()
            .map(|ed| (ed, ed.is_installed()))
            .collect();
        editors.sort_by_key(|(ed, installed)| match ed {
            ExternalEditor::System => 0u8,
            ExternalEditor::Custom => 3u8,
            _ if *installed => 1u8,
            _ => 2u8,
        });

        let rows: Vec<Vec<(ExternalEditor, bool)>> =
            editors.chunks(3).map(|c| c.to_vec()).collect();

        div()
            .flex()
            .flex_col()
            .gap(px(14.0))
            // Summary header card
            .child(
                div()
                    .p(px(14.0))
                    .rounded(px(9.0))
                    .bg(Palette::sidebar_bg())
                    .border_1()
                    .border_color(Palette::border())
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(12.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(3.0))
                            .child(
                                div()
                                    .text_size(px(12.5))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(Palette::text_primary())
                                    .child(t("External Editor")),
                            )
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .text_color(Palette::text_muted())
                                    .child(t(
                                        "Used when right-clicking a repo folder or opening a diff file (⌘O).",
                                    )),
                            ),
                    )
                    .child(
                        div()
                            .px(px(9.0))
                            .py(px(4.0))
                            .rounded(px(6.0))
                            .bg(Palette::control_bg())
                            .border_1()
                            .border_color(Palette::border_strong())
                            .flex_shrink_0()
                            .text_size(px(11.0))
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(Palette::text_primary())
                            .child(format!("{}: {}", t("Active editor"), current_label)),
                    ),
            )
            // 3-column selectable grid of editors
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .children(rows.into_iter().map(|chunk| {
                        let missing = 3usize.saturating_sub(chunk.len());
                        div()
                            .flex()
                            .gap(px(8.0))
                            .children(chunk.into_iter().map(|(ed, installed)| {
                                let selected = ed == current;
                                let is_preset = !matches!(
                                    ed,
                                    ExternalEditor::System | ExternalEditor::Custom
                                );
                                let title = match ed {
                                    ExternalEditor::System => t("System Default"),
                                    ExternalEditor::Custom => t("Custom Editor"),
                                    _ => ed.label(),
                                };
                                let subtitle = if !is_preset {
                                    if ed == ExternalEditor::System {
                                        if is_zh() {
                                            "macOS open"
                                        } else {
                                            "macOS open"
                                        }
                                    } else if is_zh() {
                                        "命令 / .app"
                                    } else {
                                        "CLI / .app"
                                    }
                                } else if installed {
                                    t("Installed")
                                } else {
                                    t("Not detected")
                                };

                                div()
                                    .id(SharedString::from(format!("pref-editor-{}", ed.id())))
                                    .flex_1()
                                    .min_w_0()
                                    .px(px(11.0))
                                    .py(px(9.0))
                                    .rounded(px(8.0))
                                    .cursor_pointer()
                                    .bg(if selected {
                                        Palette::seg_active_bg()
                                    } else {
                                        Palette::sidebar_bg()
                                    })
                                    .border_1()
                                    .border_color(if selected {
                                        Palette::seg_active_border()
                                    } else {
                                        Palette::border()
                                    })
                                    .hover(|s| {
                                        if selected {
                                            s
                                        } else {
                                            s.bg(Palette::row_hover())
                                                .border_color(Palette::border_strong())
                                        }
                                    })
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.set_external_editor(ed, window, cx);
                                    }))
                                    .flex()
                                    .flex_col()
                                    .gap(px(3.0))
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .justify_between()
                                            .gap(px(4.0))
                                            .child(
                                                div()
                                                    .truncate()
                                                    .text_size(px(11.5))
                                                    .font_weight(if selected {
                                                        gpui::FontWeight::SEMIBOLD
                                                    } else {
                                                        gpui::FontWeight::MEDIUM
                                                    })
                                                    .text_color(if selected {
                                                        Palette::seg_active_text()
                                                    } else if !installed {
                                                        Palette::text_muted()
                                                    } else {
                                                        Palette::text_primary()
                                                    })
                                                    .child(title),
                                            )
                                            .when(is_preset && installed, |el| {
                                                el.child(
                                                    div()
                                                        .w(px(6.0))
                                                        .h(px(6.0))
                                                        .rounded(px(3.0))
                                                        .flex_shrink_0()
                                                        .bg(Palette::add_text()),
                                                )
                                            }),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(10.0))
                                            .text_color(if selected {
                                                Palette::seg_active_text()
                                            } else if is_preset && installed {
                                                Palette::text_secondary()
                                            } else {
                                                Palette::text_dim()
                                            })
                                            .child(subtitle),
                                    )
                            }))
                            .children((0..missing).map(|_| div().flex_1().min_w_0()))
                    })),
            )
            // Custom command input card (highlighted when Custom is selected)
            .when(current == ExternalEditor::Custom, |el| {
                el.child(
                    div()
                        .p(px(14.0))
                        .rounded(px(9.0))
                        .bg(Palette::sidebar_bg())
                        .border_1()
                        .border_color(Palette::border_strong())
                        .flex()
                        .flex_col()
                        .gap(px(8.0))
                        .child(
                            div()
                                .text_size(px(12.0))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(Palette::text_primary())
                                .child(t("Custom Editor Command or App")),
                        )
                        .child(
                            div()
                                .h(px(30.0))
                                .px(px(10.0))
                                .rounded(px(6.5))
                                .bg(Palette::input_bg())
                                .border_1()
                                .border_color(Palette::border_strong())
                                .flex()
                                .items_center()
                                .child(
                                    Input::new(&self.custom_editor_input)
                                        .appearance(false)
                                        .px_0()
                                        .py_0()
                                        .h_full()
                                        .text_size(px(12.0))
                                        .w_full(),
                                ),
                        )
                        .child(
                            div()
                                .text_size(px(10.5))
                                .text_color(Palette::text_muted())
                                .child(t(
                                    "Accepts a macOS app name (e.g. Cursor), .app path, or CLI command (e.g. code, zed, goland).",
                                )),
                        ),
                )
            })
    }

    fn render_appearance_tab(&self, is_dark: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let current_mode = self.theme_mode;
        let current_theme = self.workspace_theme;
        let current_lang = self.language;

        div()
            .flex()
            .flex_col()
            .gap(px(16.0))
            // 0. Language (简体中文 / English)
            .child(
                div()
                    .p(px(14.0))
                    .rounded(px(9.0))
                    .bg(Palette::sidebar_bg())
                    .border_1()
                    .border_color(Palette::border())
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(12.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .text_size(px(12.5))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(Palette::text_primary())
                                    .child(t("Language")),
                            )
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .text_color(Palette::text_muted())
                                    .child(t("Choose interface language.")),
                            ),
                    )
                    .child(
                        div()
                            .w(px(164.0))
                            .flex_shrink_0()
                            .flex()
                            .items_center()
                            .bg(Palette::pill_track_bg())
                            .border_1()
                            .border_color(Palette::border())
                            .rounded(px(7.0))
                            .p(px(2.5))
                            .gap(px(2.0))
                            .children(Language::ALL.into_iter().map(|lang| {
                                let active = current_lang == lang;
                                div()
                                    .id(SharedString::from(format!("lang-opt-{}", lang.label())))
                                    .h(px(24.0))
                                    .px(px(6.0))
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
                                    .text_size(px(11.0))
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
                                        this.set_language(lang, window, cx);
                                    }))
                                    .child(lang.label())
                            })),
                    ),
            )
            // 1. Display Mode (System / Light / Dark)
            .child(
                div()
                    .p(px(14.0))
                    .rounded(px(9.0))
                    .bg(Palette::sidebar_bg())
                    .border_1()
                    .border_color(Palette::border())
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(12.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .text_size(px(12.5))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(Palette::text_primary())
                                    .child(t("Display mode")),
                            )
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .text_color(Palette::text_muted())
                                    .child(if is_zh() {
                                        format!(
                                            "当前生效：{} · {}",
                                            if is_dark { t("Dark") } else { t("Light") },
                                            t(current_theme.label())
                                        )
                                    } else {
                                        format!(
                                            "Active: {} · {}",
                                            if is_dark { t("Dark") } else { t("Light") },
                                            t(current_theme.label())
                                        )
                                    }),
                            ),
                    )
                    .child(
                        div()
                            .w(px(216.0))
                            .flex_shrink_0()
                            .flex()
                            .items_center()
                            .bg(Palette::pill_track_bg())
                            .border_1()
                            .border_color(Palette::border())
                            .rounded(px(7.0))
                            .p(px(2.5))
                            .gap(px(2.0))
                            .children(
                                [ThemeMode::System, ThemeMode::Light, ThemeMode::Dark]
                                    .into_iter()
                                    .map(|mode| {
                                        let active = current_mode == mode;
                                        div()
                                            .id(SharedString::from(format!(
                                                "theme-mode-{}",
                                                mode.label()
                                            )))
                                            .h(px(24.0))
                                            .px(px(6.0))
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
                                            .text_size(px(11.0))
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
                                                this.set_theme_mode(mode, window, cx);
                                            }))
                                            .child(t(mode.label()))
                                    }),
                            ),
                    ),
            )
            // 1b. Frosted Glass Blur toggle (same as MonoTerm)
            .child(
                div()
                    .p(px(14.0))
                    .rounded(px(9.0))
                    .bg(Palette::sidebar_bg())
                    .border_1()
                    .border_color(Palette::border())
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(12.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .text_size(px(12.5))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(Palette::text_primary())
                                    .child(t("Glass")),
                            )
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .text_color(Palette::text_muted())
                                    .child(if is_dark {
                                        t("Native window blur in dark mode.")
                                    } else {
                                        t("Dark mode only; preference kept.")
                                    }),
                            ),
                    )
                    .child(
                        div()
                            .id("toggle-glass-blur")
                            .w(px(38.0))
                            .h(px(22.0))
                            .flex_shrink_0()
                            .rounded_full()
                            .p(px(2.0))
                            .cursor_pointer()
                            .flex()
                            .items_center()
                            .bg(if self.glass && is_dark {
                                Palette::accent()
                            } else if self.glass {
                                Palette::accent_soft_border()
                            } else {
                                Palette::control_bg()
                            })
                            .border_1()
                            .border_color(if self.glass {
                                Palette::accent()
                            } else {
                                Palette::border_strong()
                            })
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.toggle_glass(window, cx);
                            }))
                            .child(
                                div()
                                    .w(px(16.0))
                                    .h(px(16.0))
                                    .rounded_full()
                                    .bg(gpui::rgb(0xffffff))
                                    .ml(px(if self.glass { 16.0 } else { 0.0 })),
                            ),
                    ),
            )
            // 2. MonoTerm 11 Workspace Themes Grid
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(10.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_size(px(12.5))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(Palette::text_primary())
                                    .child(t("Workspace theme")),
                            )
                            .child(
                                div()
                                    .text_size(px(10.5))
                                    .text_color(Palette::text_dim())
                                    .child(t("Light & dark palettes included.")),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap(px(8.0))
                            .children(WorkspaceTheme::ALL.into_iter().map(|theme| {
                                let colors = theme.colors(is_dark);
                                let selected = current_theme == theme;

                                div()
                                    .id(SharedString::from(format!("ws-theme-{}", theme.label())))
                                    .relative()
                                    .w(px(71.0))
                                    .h(px(118.0))
                                    .flex()
                                    .flex_col()
                                    .overflow_hidden()
                                    .rounded(px(8.0))
                                    .border_1()
                                    .border_color(rgb(if selected {
                                        colors.accent
                                    } else {
                                        colors.surface
                                    }))
                                    .bg(rgb(colors.surface))
                                    .cursor_pointer()
                                    .hover(move |s| s.border_color(rgb(colors.link)))
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.set_workspace_theme(theme, window, cx);
                                    }))
                                    .child(
                                        div()
                                            .px(px(6.0))
                                            .h(px(24.0))
                                            .flex()
                                            .items_center()
                                            .text_size(px(10.0))
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .truncate()
                                            .text_color(rgb(colors.text))
                                            .child(t(theme.label())),
                                    )
                                    .child(div().flex_1().bg(linear_gradient(
                                        155.0,
                                        linear_color_stop(rgb(colors.surface), 0.1),
                                        linear_color_stop(rgb(colors.accent), 1.0),
                                    )))
                                    .children(
                                        [
                                            (colors.panel, 7.0),
                                            (colors.text, 8.0),
                                            (colors.accent, 8.0),
                                            (colors.link, 9.0),
                                        ]
                                        .into_iter()
                                        .map(|(color, height)| div().h(px(height)).bg(rgb(color))),
                                    )
                                    .when(selected, |card| {
                                        card.child(
                                            div()
                                                .absolute()
                                                .bottom(px(5.0))
                                                .right(px(5.0))
                                                .size(px(16.0))
                                                .rounded_full()
                                                .bg(rgb(colors.text))
                                                .flex()
                                                .items_center()
                                                .justify_center()
                                                .child(
                                                    svg()
                                                        .path("icons/check.svg")
                                                        .size(px(10.0))
                                                        .text_color(rgb(colors.surface)),
                                                ),
                                        )
                                    })
                            })),
                    ),
            )
    }

    fn render_updates_tab(&self, is_dark: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let status = self.updater.read(cx).status.clone();
        let icon_asset = if is_dark {
            "app-icon-dark.png"
        } else {
            "app-icon-light.png"
        };

        let title = match status.state {
            UpdateState::Ready => t("Ready to check for updates"),
            UpdateState::Checking => t("Checking for updates…"),
            UpdateState::Available => t("An update is available"),
            UpdateState::Current => t("You’re up to date"),
            UpdateState::InstallPending => t("Preparing to restart…"),
            UpdateState::Disabled => t("Updates are disabled in test windows"),
            UpdateState::Unavailable => t("In-app updates are unavailable here"),
            UpdateState::Error => t("The update could not complete"),
        };

        let detail = match status.state {
            UpdateState::Available => status
                .version
                .as_ref()
                .map(|v| {
                    if is_zh() {
                        format!("可用版本：{v}")
                    } else {
                        format!("Available version: {v}")
                    }
                })
                .unwrap_or_else(|| status.message.clone()),
            UpdateState::Unavailable => {
                if is_zh() {
                    format!(
                        "{}（完成 Ed25519 公钥配置并发布到 GitHub Releases 后即可应用内更新）",
                        status.message
                    )
                } else {
                    format!(
                        "{} (Configure Ed25519 public key and publish to GitHub Releases to enable in-app updates.)",
                        status.message
                    )
                }
            }
            UpdateState::Error => status.message.clone(),
            _ => status.message.clone(),
        };

        let can_check = status.can_check;

        div()
            .flex()
            .flex_col()
            .gap(px(18.0))
            // App identity card
            .child(
                div()
                    .p(px(16.0))
                    .rounded(px(10.0))
                    .bg(Palette::sidebar_bg())
                    .border_1()
                    .border_color(Palette::border())
                    .flex()
                    .items_center()
                    .gap(px(16.0))
                    .child(
                        img(ImageSource::Resource(Resource::Embedded(
                            icon_asset.into(),
                        )))
                        .size(px(64.0))
                        .flex_shrink_0(),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(4.0))
                            .child(
                                div()
                                    .text_size(px(17.0))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(Palette::text_primary())
                                    .child("BatchDiff · ONES"),
                            )
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .font_family("Menlo")
                                    .text_color(Palette::text_muted())
                                    .child(if is_zh() {
                                        format!("版本 {VERSION}")
                                    } else {
                                        format!("Version {VERSION}")
                                    }),
                            )
                            .child(
                                div()
                                    .text_size(px(11.5))
                                    .text_color(Palette::text_dim())
                                    .child(t("Native macOS multi-repo worktree diff reviewer · GPUI + Sparkle 2.10")),
                            ),
                    ),
            )
            // Update status card
            .child(
                div()
                    .p(px(16.0))
                    .rounded(px(10.0))
                    .bg(Palette::sidebar_bg())
                    .border_1()
                    .border_color(Palette::border())
                    .flex()
                    .flex_col()
                    .gap(px(12.0))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(4.0))
                            .child(
                                div()
                                    .text_size(px(13.5))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(Palette::text_primary())
                                    .child(title),
                            )
                            .when(!detail.is_empty(), |el| {
                                el.child(
                                    div()
                                        .text_size(px(11.5))
                                        .text_color(Palette::text_muted())
                                        .child(detail),
                                )
                            }),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(10.0))
                            .child(
                                div()
                                    .id("btn-check-updates")
                                    .h(px(30.0))
                                    .px(px(13.0))
                                    .rounded(px(6.5))
                                    .border_1()
                                    .border_color(if can_check {
                                        Palette::accent()
                                    } else {
                                        Palette::border_strong()
                                    })
                                    .bg(if can_check {
                                        Palette::accent_soft_bg()
                                    } else {
                                        Palette::control_bg()
                                    })
                                    .flex()
                                    .items_center()
                                    .text_size(px(11.5))
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(if can_check {
                                        Palette::accent_text()
                                    } else {
                                        Palette::text_dim()
                                    })
                                    .when(can_check, |el| {
                                        el.cursor_pointer()
                                            .hover(|s| s.bg(Palette::row_selected()))
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.updater.update(cx, |u, cx| u.check(cx));
                                            }))
                                    })
                                    .child(t("Check for updates")),
                            )
                            .child(
                                div()
                                    .id("btn-open-releases")
                                    .h(px(30.0))
                                    .px(px(13.0))
                                    .rounded(px(6.5))
                                    .border_1()
                                    .border_color(Palette::border_strong())
                                    .bg(Palette::control_bg())
                                    .cursor_pointer()
                                    .hover(|s| s.bg(Palette::control_hover()))
                                    .flex()
                                    .items_center()
                                    .gap(px(5.0))
                                    .text_size(px(11.5))
                                    .text_color(Palette::text_primary())
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        let _ = Command::new("open").arg(RELEASES_URL).spawn();
                                        this.set_toast(t("Opened GitHub Releases"), cx);
                                    }))
                                    .child(t("Releases & downloads"))
                                    .child(
                                        svg()
                                            .path("icons/external.svg")
                                            .size(px(11.0))
                                            .text_color(Palette::text_muted()),
                                    ),
                            ),
                    ),
            )
            // Feed metadata footnote
            .child(
                div()
                    .px(px(4.0))
                    .flex()
                    .flex_col()
                    .gap(px(3.0))
                    .text_size(px(10.5))
                    .text_color(Palette::text_dim())
                    .child(if is_zh() {
                        format!("更新源：{FEED_URL}")
                    } else {
                        format!("Update Feed: {FEED_URL}")
                    })
                    .child(t("Updates use the same release flow as MonoTerm: scripts/package-release.sh builds a signed archive and appcast.xml for GitHub Releases.")),
            )
    }

    fn render_template_tokens(template: &str) -> Vec<AnyElement> {
        let parts: Vec<&str> = template
            .trim()
            .split('/')
            .enumerate()
            .filter(|(idx, s)| *idx == 0 || !s.is_empty())
            .map(|(_, s)| s)
            .collect();
        let mut out: Vec<AnyElement> = Vec::with_capacity(parts.len() * 2);
        for (idx, seg) in parts.iter().enumerate() {
            if idx > 0 {
                out.push(
                    div()
                        .px(px(1.5))
                        .font_family("Menlo")
                        .text_size(px(10.5))
                        .text_color(Palette::text_dim())
                        .child("/")
                        .into_any_element(),
                );
            }
            let el = match *seg {
                "{repo}" => div()
                    .px(px(5.0))
                    .py(px(0.5))
                    .rounded(px(4.0))
                    .bg(Palette::remote_ahead_bg())
                    .border_1()
                    .border_color(Palette::remote_ahead_border())
                    .font_family("Menlo")
                    .text_size(px(10.0))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(Palette::remote_ahead_text())
                    .child("{repo}")
                    .into_any_element(),
                "{iteration}" => div()
                    .px(px(5.0))
                    .py(px(0.5))
                    .rounded(px(4.0))
                    .bg(Palette::add_row_bg())
                    .border_1()
                    .border_color(Palette::reviewed_border())
                    .font_family("Menlo")
                    .text_size(px(10.0))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(Palette::tree_add())
                    .child("{iteration}")
                    .into_any_element(),
                "*" => div()
                    .px(px(5.0))
                    .py(px(0.5))
                    .rounded(px(4.0))
                    .bg(Palette::remote_behind_bg())
                    .border_1()
                    .border_color(Palette::remote_behind_border())
                    .font_family("Menlo")
                    .text_size(px(10.0))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(Palette::remote_behind_text())
                    .child("*")
                    .into_any_element(),
                other => div()
                    .font_family("Menlo")
                    .text_size(px(10.5))
                    .text_color(Palette::text_secondary())
                    .child(other.to_string())
                    .into_any_element(),
            };
            out.push(el);
        }
        out
    }

    fn render_auto_match_tab(&self, _is_dark: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let rules = self.store.auto_match_rules.clone();
        let editing_id = self.editing_rule_id.clone();
        let current_tpl = self.rule_template_input.read(cx).value().to_string();
        let preview = self.rule_preview.clone();
        let can_delete = rules.len() > 1;

        let editor_heading = match editing_id
            .as_ref()
            .and_then(|eid| rules.iter().find(|r| &r.id == eid))
        {
            Some(r) => format!("{} · {}", t("Edit Rule"), r.name),
            None => t("New Auto-Match Rule").to_string(),
        };

        div()
            .flex()
            .flex_col()
            .gap(px(14.0))
            // 1. Configured Rules List
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(7.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(Palette::text_secondary())
                                    .child(t(
                                        "Configured rules (scanned in order, merging same-named batches)",
                                    )),
                            )
                            .child(
                                div()
                                    .id("btn-new-rule")
                                    .px(px(8.0))
                                    .py(px(3.0))
                                    .rounded(px(5.5))
                                    .bg(Palette::accent_soft_bg())
                                    .border_1()
                                    .border_color(Palette::accent_soft_border())
                                    .cursor_pointer()
                                    .text_size(px(10.5))
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(Palette::accent_text())
                                    .hover(|s| s.bg(Palette::seg_active_bg()))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.start_new_rule_draft(window, cx);
                                    }))
                                    .child(t("+ New Rule")),
                            ),
                    )
                    .children(rules.into_iter().enumerate().map(|(ix, rule)| {
                        let is_editing = editing_id.as_deref() == Some(rule.id.as_str());
                        let rule_for_click = rule.clone();
                        let rid_toggle = rule.id.clone();
                        let rid_del = rule.id.clone();
                        let (b_cnt, r_cnt) = self
                            .rule_hit_counts
                            .get(&rule.id)
                            .copied()
                            .unwrap_or((0, 0));
                        let hits_label = if !rule.enabled {
                            t("Disabled").to_string()
                        } else if is_zh() {
                            format!("{b_cnt} 批次 · {r_cnt} 仓库")
                        } else {
                            format!("{b_cnt} batches · {r_cnt} repos")
                        };

                        div()
                            .id(SharedString::from(format!("rule-card-{ix}")))
                            .px(px(10.0))
                            .py(px(8.0))
                            .rounded(px(8.0))
                            .bg(if is_editing {
                                Palette::seg_active_bg()
                            } else {
                                Palette::subbar_bg()
                            })
                            .border_1()
                            .border_color(if is_editing {
                                Palette::seg_active_border()
                            } else {
                                Palette::border()
                            })
                            .cursor_pointer()
                            .hover(|s| {
                                if is_editing {
                                    s
                                } else {
                                    s.bg(Palette::row_hover())
                                }
                            })
                            .flex()
                            .items_center()
                            .gap(px(9.0))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.load_rule_into_editor(&rule_for_click, window, cx);
                            }))
                            // Enable / disable toggle switch
                            .child(
                                div()
                                    .id(SharedString::from(format!("rule-toggle-{ix}")))
                                    .w(px(28.0))
                                    .h(px(16.0))
                                    .rounded_full()
                                    .flex_shrink_0()
                                    .bg(if rule.enabled {
                                        Palette::accent()
                                    } else {
                                        Palette::control_bg()
                                    })
                                    .border_1()
                                    .border_color(if rule.enabled {
                                        Palette::accent()
                                    } else {
                                        Palette::border_strong()
                                    })
                                    .p(px(2.0))
                                    .flex()
                                    .items_center()
                                    .when(rule.enabled, |el| el.justify_end())
                                    .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                        cx.stop_propagation();
                                    })
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.toggle_rule_enabled(&rid_toggle, cx);
                                    }))
                                    .child(
                                        div()
                                            .w(px(10.0))
                                            .h(px(10.0))
                                            .rounded_full()
                                            .bg(rgba(0xffffffff)),
                                    ),
                            )
                            // Rule title + tokenized template
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .flex_col()
                                    .gap(px(4.0))
                                    .when(!rule.enabled, |el| el.opacity(0.55))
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
                                                    .truncate()
                                                    .child(rule.name.clone()),
                                            )
                                            .when(!rule.display_prefix.is_empty(), |el| {
                                                el.child(
                                                    div()
                                                        .px(px(4.5))
                                                        .py(px(0.5))
                                                        .rounded(px(3.5))
                                                        .bg(Palette::remote_local_bg())
                                                        .text_size(px(9.0))
                                                        .text_color(Palette::remote_local_text())
                                                        .child(rule.display_prefix.clone()),
                                                )
                                            })
                                            .when(!rule.exclude_patterns.is_empty(), |el| {
                                                let n = rule.exclude_patterns.len();
                                                el.child(
                                                    div()
                                                        .px(px(4.5))
                                                        .py(px(0.5))
                                                        .rounded(px(3.5))
                                                        .bg(Palette::control_bg())
                                                        .text_size(px(9.0))
                                                        .text_color(Palette::text_muted())
                                                        .child(if is_zh() {
                                                            format!("忽略 {n}")
                                                        } else {
                                                            format!("excl {n}")
                                                        }),
                                                )
                                            }),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .flex_wrap()
                                            .gap(px(1.5))
                                            .children(Self::render_template_tokens(&rule.template)),
                                    ),
                            )
                            // Hit count pill + optional delete
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(6.0))
                                    .flex_shrink_0()
                                    .child(
                                        div()
                                            .px(px(6.0))
                                            .py(px(2.0))
                                            .rounded(px(4.5))
                                            .bg(if rule.enabled {
                                                Palette::add_row_bg()
                                            } else {
                                                Palette::control_bg()
                                            })
                                            .border_1()
                                            .border_color(if rule.enabled {
                                                Palette::reviewed_border()
                                            } else {
                                                Palette::border()
                                            })
                                            .font_family("Menlo")
                                            .text_size(px(9.5))
                                            .text_color(if rule.enabled {
                                                Palette::tree_add()
                                            } else {
                                                Palette::text_dim()
                                            })
                                            .child(hits_label),
                                    )
                                    .when(can_delete, |el| {
                                        el.child(
                                            div()
                                                .id(SharedString::from(format!("rule-del-{ix}")))
                                                .w(px(20.0))
                                                .h(px(20.0))
                                                .rounded(px(4.5))
                                                .flex()
                                                .items_center()
                                                .justify_center()
                                                .text_size(px(12.0))
                                                .text_color(Palette::text_dim())
                                                .hover(|s| {
                                                    s.bg(Palette::del_row_bg())
                                                        .text_color(Palette::del_text())
                                                })
                                                .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                                    cx.stop_propagation();
                                                })
                                                .on_click(cx.listener(move |this, _, window, cx| {
                                                    this.delete_rule_by_id(&rid_del, window, cx);
                                                }))
                                                .child("×"),
                                        )
                                    }),
                            )
                    })),
            )
            // 2. Request-style Rule Editor
            .child(
                div()
                    .p(px(14.0))
                    .rounded(px(9.0))
                    .bg(Palette::subbar_bg())
                    .border_1()
                    .border_color(Palette::border())
                    .flex()
                    .flex_col()
                    .gap(px(10.0))
                    // Editor heading + quick presets
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .text_size(px(11.5))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(Palette::text_primary())
                                    .child(editor_heading),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(4.0))
                                    .child(self.render_rule_preset_btn(
                                        "preset-t3",
                                        t("T3 Default"),
                                        "~/.t3/worktrees/{repo}/{iteration}",
                                        cx,
                                    ))
                                    .child(self.render_rule_preset_btn(
                                        "preset-iter",
                                        t("Iter First"),
                                        "~/worktrees/{iteration}/{repo}",
                                        cx,
                                    ))
                                    .child(self.render_rule_preset_btn(
                                        "preset-branch",
                                        t("By Branch"),
                                        "~/Workspace/*/{repo}",
                                        cx,
                                    )),
                            ),
                    )
                    // PATH URL-bar style input
                    .child(
                        div()
                            .h(px(30.0))
                            .rounded(px(6.5))
                            .bg(Palette::input_bg())
                            .border_1()
                            .border_color(Palette::accent_soft_border())
                            .flex()
                            .items_center()
                            .overflow_hidden()
                            .child(
                                div()
                                    .h_full()
                                    .px(px(8.0))
                                    .bg(Palette::accent_soft_bg())
                                    .border_r_1()
                                    .border_color(Palette::border_subtle())
                                    .flex()
                                    .items_center()
                                    .font_family("Menlo")
                                    .text_size(px(10.0))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(Palette::accent_text())
                                    .flex_shrink_0()
                                    .child("PATH"),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .px(px(8.0))
                                    .child(
                                        Input::new(&self.rule_template_input)
                                            .appearance(false)
                                            .px_0()
                                            .py_0()
                                            .h_full()
                                            .text_size(px(12.0)),
                                    ),
                            )
                            .child(
                                div()
                                    .id("btn-rule-browse")
                                    .h_full()
                                    .px(px(9.0))
                                    .bg(Palette::control_bg())
                                    .border_l_1()
                                    .border_color(Palette::border_subtle())
                                    .cursor_pointer()
                                    .hover(|s| s.bg(Palette::control_hover()))
                                    .flex()
                                    .items_center()
                                    .text_size(px(10.5))
                                    .text_color(Palette::text_secondary())
                                    .flex_shrink_0()
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.browse_folder_for_rule(window, cx);
                                    }))
                                    .child(t("Browse…")),
                            ),
                    )
                    // Variable insert chips + live tokenized preview
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(5.0))
                                    .child(
                                        div()
                                            .text_size(px(10.0))
                                            .text_color(Palette::text_muted())
                                            .child(t("Insert variable:")),
                                    )
                                    .child(self.render_var_insert_chip(
                                        "ins-repo",
                                        "{repo}",
                                        Palette::remote_ahead_bg(),
                                        Palette::remote_ahead_border(),
                                        Palette::remote_ahead_text(),
                                        cx,
                                    ))
                                    .child(self.render_var_insert_chip(
                                        "ins-iter",
                                        "{iteration}",
                                        Palette::add_row_bg(),
                                        Palette::reviewed_border(),
                                        Palette::tree_add(),
                                        cx,
                                    ))
                                    .child(self.render_var_insert_chip(
                                        "ins-wild",
                                        "*",
                                        Palette::remote_behind_bg(),
                                        Palette::remote_behind_border(),
                                        Palette::remote_behind_text(),
                                        cx,
                                    )),
                            )
                            .when(!current_tpl.trim().is_empty(), |el| {
                                el.child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .flex_wrap()
                                        .gap(px(1.5))
                                        .children(Self::render_template_tokens(&current_tpl)),
                                )
                            }),
                    )
                    // Extracted Variables semantics table
                    .child(
                        div()
                            .rounded(px(6.5))
                            .bg(Palette::input_bg())
                            .border_1()
                            .border_color(Palette::border_subtle())
                            .overflow_hidden()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .px(px(9.0))
                                    .py(px(4.5))
                                    .bg(Palette::control_bg())
                                    .flex()
                                    .items_center()
                                    .gap(px(8.0))
                                    .text_size(px(9.5))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(Palette::text_muted())
                                    .child(div().w(px(86.0)).child(t("Path Variable")))
                                    .child(div().flex_1().child(t("Mapping & Example"))),
                            )
                            .when(preview.has_repo, |el| {
                                el.child(self.render_var_param_row(
                                    "{repo}",
                                    Palette::remote_ahead_bg(),
                                    Palette::remote_ahead_border(),
                                    Palette::remote_ahead_text(),
                                    t("Repository name (verified via .git)"),
                                    "ones-project-api",
                                ))
                            })
                            .child(if preview.has_iteration {
                                self.render_var_param_row(
                                    "{iteration}",
                                    Palette::add_row_bg(),
                                    Palette::reviewed_border(),
                                    Palette::tree_add(),
                                    t("Batch grouping key (merged across repos)"),
                                    "p5056 → P5056",
                                )
                            } else {
                                self.render_var_param_row(
                                    "{branch}",
                                    Palette::remote_local_bg(),
                                    Palette::remote_local_border(),
                                    Palette::remote_local_text(),
                                    t("No {iteration} — auto-grouped by Git branch"),
                                    "feat/p5056",
                                )
                            })
                            .when(preview.has_wildcard, |el| {
                                el.child(self.render_var_param_row(
                                    "*",
                                    Palette::remote_behind_bg(),
                                    Palette::remote_behind_border(),
                                    Palette::remote_behind_text(),
                                    t("Matches any single directory level"),
                                    "Work / Personal",
                                ))
                            }),
                    )
                    // Rule Name + Display Prefix (2-column compact row)
                    .child(
                        div()
                            .flex()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .flex_col()
                                    .gap(px(4.0))
                                    .child(
                                        div()
                                            .text_size(px(10.0))
                                            .text_color(Palette::text_muted())
                                            .child(t("Rule Name")),
                                    )
                                    .child(
                                        div()
                                            .h(px(26.0))
                                            .px(px(8.0))
                                            .rounded(px(5.5))
                                            .bg(Palette::input_bg())
                                            .border_1()
                                            .border_color(Palette::border())
                                            .flex()
                                            .items_center()
                                            .child(
                                                Input::new(&self.rule_name_input)
                                                    .appearance(false)
                                                    .px_0()
                                                    .py_0()
                                                    .h_full()
                                                    .text_size(px(12.0)),
                                            ),
                                    ),
                            )
                            .child(
                                div()
                                    .w(px(160.0))
                                    .flex_shrink_0()
                                    .flex()
                                    .flex_col()
                                    .gap(px(4.0))
                                    .child(
                                        div()
                                            .text_size(px(10.0))
                                            .text_color(Palette::text_muted())
                                            .child(t("Display Prefix (optional)")),
                                    )
                                    .child(
                                        div()
                                            .h(px(26.0))
                                            .px(px(8.0))
                                            .rounded(px(5.5))
                                            .bg(Palette::input_bg())
                                            .border_1()
                                            .border_color(Palette::border())
                                            .flex()
                                            .items_center()
                                            .child(
                                                Input::new(&self.rule_prefix_input)
                                                    .appearance(false)
                                                    .px_0()
                                                    .py_0()
                                                    .h_full()
                                                    .text_size(px(12.0)),
                                            ),
                                    ),
                            ),
                    )
                    // Exclude Patterns row
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(4.0))
                            .child(
                                div()
                                    .text_size(px(10.0))
                                    .text_color(Palette::text_muted())
                                    .child(t("Exclude Patterns (optional, comma-separated)")),
                            )
                            .child(
                                div()
                                    .h(px(26.0))
                                    .px(px(8.0))
                                    .rounded(px(5.5))
                                    .bg(Palette::input_bg())
                                    .border_1()
                                    .border_color(Palette::border())
                                    .flex()
                                    .items_center()
                                    .child(
                                        Input::new(&self.rule_exclude_input)
                                            .appearance(false)
                                            .px_0()
                                            .py_0()
                                            .h_full()
                                            .text_size(px(12.0)),
                                    ),
                            ),
                    )
                    // Live Match Preview Box
                    .child(
                        div()
                            .px(px(10.0))
                            .py(px(8.0))
                            .rounded(px(6.5))
                            .bg(if preview.valid {
                                Palette::add_row_bg()
                            } else {
                                Palette::remote_behind_bg()
                            })
                            .border_1()
                            .border_color(if preview.valid {
                                Palette::reviewed_border()
                            } else {
                                Palette::remote_behind_border()
                            })
                            .flex()
                            .flex_col()
                            .gap(px(4.0))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .text_size(px(10.5))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(if preview.valid {
                                        Palette::tree_add()
                                    } else {
                                        Palette::remote_behind_text()
                                    })
                                    .child(if preview.valid {
                                        if is_zh() {
                                            format!(
                                                "✓ 规则有效 · 实时命中 {} 个批次 / {} 个仓库",
                                                preview.batch_count, preview.repo_count
                                            )
                                        } else {
                                            format!(
                                                "✓ Valid · Matched {} batch(es) / {} repo(s)",
                                                preview.batch_count, preview.repo_count
                                            )
                                        }
                                    } else {
                                        format!(
                                            "⚠ {}",
                                            preview.error.as_deref().unwrap_or("Invalid template")
                                        )
                                    })
                                    .when(preview.valid, |el| {
                                        el.child(
                                            div()
                                                .font_family("Menlo")
                                                .text_size(px(9.5))
                                                .child(if preview.has_iteration {
                                                    if is_zh() {
                                                        "分组键: {iteration}"
                                                    } else {
                                                        "Group: {iteration}"
                                                    }
                                                } else if is_zh() {
                                                    "分组键: {branch}"
                                                } else {
                                                    "Group: {branch}"
                                                }),
                                        )
                                    }),
                            )
                            .children(preview.samples.into_iter().map(|(path_s, batch_s)| {
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap(px(8.0))
                                    .font_family("Menlo")
                                    .text_size(px(10.0))
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .truncate()
                                            .text_color(Palette::text_secondary())
                                            .child(path_s),
                                    )
                                    .child(
                                        div()
                                            .flex_shrink_0()
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(Palette::tree_add())
                                            .child(format!("→ {batch_s}")),
                                    )
                            })),
                    )
                    // Footer actions
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .pt(px(2.0))
                            .child(
                                div()
                                    .id("btn-reset-rules")
                                    .px(px(9.0))
                                    .py(px(4.0))
                                    .rounded(px(5.5))
                                    .border_1()
                                    .border_color(Palette::border())
                                    .cursor_pointer()
                                    .text_size(px(10.5))
                                    .text_color(Palette::text_muted())
                                    .hover(|s| {
                                        s.bg(Palette::row_hover())
                                            .text_color(Palette::text_primary())
                                    })
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.reset_rules_to_default(window, cx);
                                    }))
                                    .child(t("Reset Default")),
                            )
                            .child(
                                div()
                                    .id("btn-save-rule")
                                    .px(px(12.0))
                                    .py(px(4.5))
                                    .rounded(px(6.0))
                                    .bg(Palette::accent())
                                    .cursor_pointer()
                                    .text_size(px(11.0))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(rgba(0xffffffff))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.save_editing_rule(window, cx);
                                    }))
                                    .child(t("Save & Apply")),
                            ),
                    ),
            )
    }

    fn render_rule_preset_btn(
        &self,
        id: &'static str,
        label: &'static str,
        template: &'static str,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        div()
            .id(id)
            .px(px(6.5))
            .py(px(2.0))
            .rounded(px(4.5))
            .bg(Palette::input_bg())
            .border_1()
            .border_color(Palette::border())
            .cursor_pointer()
            .text_size(px(9.5))
            .text_color(Palette::text_muted())
            .hover(|s| {
                s.bg(Palette::control_hover())
                    .text_color(Palette::text_primary())
            })
            .on_click(cx.listener(move |this, _, window, cx| {
                this.apply_rule_preset(template, window, cx);
            }))
            .child(label)
    }

    fn render_var_insert_chip(
        &self,
        id: &'static str,
        token: &'static str,
        bg: gpui::Hsla,
        border: gpui::Hsla,
        fg: gpui::Hsla,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        div()
            .id(id)
            .px(px(6.5))
            .py(px(2.0))
            .rounded(px(4.5))
            .bg(bg)
            .border_1()
            .border_color(border)
            .cursor_pointer()
            .font_family("Menlo")
            .text_size(px(10.0))
            .font_weight(gpui::FontWeight::SEMIBOLD)
            .text_color(fg)
            .on_click(cx.listener(move |this, _, window, cx| {
                this.insert_rule_variable(token, window, cx);
            }))
            .child(format!("+ {token}"))
    }

    fn render_var_param_row(
        &self,
        token: &'static str,
        bg: gpui::Hsla,
        border: gpui::Hsla,
        fg: gpui::Hsla,
        desc: &'static str,
        example: &'static str,
    ) -> impl IntoElement {
        div()
            .px(px(9.0))
            .py(px(5.0))
            .border_t_1()
            .border_color(Palette::border_subtle())
            .flex()
            .items_center()
            .gap(px(8.0))
            .child(
                div().w(px(86.0)).flex_shrink_0().flex().child(
                    div()
                        .px(px(5.0))
                        .py(px(0.5))
                        .rounded(px(4.0))
                        .bg(bg)
                        .border_1()
                        .border_color(border)
                        .font_family("Menlo")
                        .text_size(px(9.5))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(fg)
                        .child(token),
                ),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_size(px(10.5))
                    .text_color(Palette::text_secondary())
                    .truncate()
                    .child(desc),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .font_family("Menlo")
                    .text_size(px(9.5))
                    .text_color(Palette::text_muted())
                    .child(example),
            )
    }
}
