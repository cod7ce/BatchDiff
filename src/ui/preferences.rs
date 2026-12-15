use std::process::Command;

use gpui::prelude::FluentBuilder;
use gpui::{
    Context, ImageSource, InteractiveElement, IntoElement, MouseButton, ParentElement, Resource,
    SharedString, StatefulInteractiveElement, Styled, Window, div, img, linear_color_stop,
    linear_gradient, px, rgb, svg,
};

use crate::locale::{Language, is_zh, t};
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
            .on_click(cx.listener(move |this, _, _, cx| {
                this.preferences_tab = tab;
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
}
