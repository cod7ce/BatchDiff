use std::cell::Cell;

use gpui::{Hsla, rgba};

use crate::workspace_theme::{ThemeMode, WorkspaceColors, WorkspaceTheme};

fn mix_rgb(base: u32, tint: u32, amount: f32) -> u32 {
    let channel = |shift: u32| {
        let b = ((base >> shift) & 0xff) as f32;
        let t = ((tint >> shift) & 0xff) as f32;
        (b + (t - b) * amount).round().clamp(0.0, 255.0) as u32
    };
    (channel(16) << 16) | (channel(8) << 8) | channel(0)
}

fn hex_rgba(rgb_hex: u32, alpha: u8) -> Hsla {
    rgba((rgb_hex << 8) | (alpha as u32)).into()
}

/// Resolved dynamic palette derived from `(ThemeMode, WorkspaceTheme, system_is_dark, glass)`.
#[derive(Clone, Copy, Debug)]
pub struct ThemePalette {
    pub dark: bool,
    pub glass: bool,
    pub window_bg: Hsla,
    pub titlebar_bg: Hsla,
    pub sidebar_bg: Hsla,
    pub editor_bg: Hsla,
    pub subbar_bg: Hsla,
    pub statusbar_bg: Hsla,
    pub pill_track_bg: Hsla,
    pub input_bg: Hsla,
    pub control_bg: Hsla,
    pub control_hover: Hsla,
    pub seg_active_bg: Hsla,
    pub seg_active_border: Hsla,
    pub seg_active_text: Hsla,
    pub row_hover: Hsla,
    pub row_selected: Hsla,
    pub popover_bg: Hsla,

    pub border: Hsla,
    pub border_subtle: Hsla,
    pub border_strong: Hsla,

    pub text_primary: Hsla,
    pub text_body: Hsla,
    pub text_secondary: Hsla,
    pub text_muted: Hsla,
    pub text_dim: Hsla,
    pub line_number: Hsla,

    pub accent: Hsla,
    pub accent_soft_bg: Hsla,
    pub accent_soft_border: Hsla,
    pub accent_text: Hsla,
    pub chip_active_bg: Hsla,
    pub chip_active_border: Hsla,
    pub chip_active_text: Hsla,

    pub add_text: Hsla,
    pub del_text: Hsla,
    pub untracked_text: Hsla,
    pub renamed_text: Hsla,

    pub add_row_bg: Hsla,
    pub add_gutter_bg: Hsla,
    pub add_gutter_text: Hsla,

    pub del_row_bg: Hsla,
    pub del_gutter_bg: Hsla,
    pub del_gutter_text: Hsla,

    pub empty_cell_bg: Hsla,
    pub gutter_bg: Hsla,

    pub hunk_bg: Hsla,
    pub hunk_border: Hsla,
    pub hunk_text: Hsla,

    pub reviewed_bg: Hsla,
    pub reviewed_border: Hsla,
    pub reviewed_dot_border: Hsla,

    pub minimap_bg: Hsla,
    pub minimap_viewport: Hsla,
    pub minimap_viewport_border: Hsla,
    pub minimap_add: Hsla,
    pub minimap_del: Hsla,

    pub tree_guide: Hsla,
    pub tree_guide_active: Hsla,
    pub tree_mod: Hsla,
    pub tree_add: Hsla,
    pub tree_del: Hsla,
    pub tree_ren: Hsla,
    pub tree_dir_dot_mod: Hsla,
    pub tree_dir_dot_add: Hsla,
    pub tree_dir_dot_del: Hsla,

    pub remote_ahead_bg: Hsla,
    pub remote_ahead_border: Hsla,
    pub remote_ahead_text: Hsla,
    pub remote_behind_bg: Hsla,
    pub remote_behind_border: Hsla,
    pub remote_behind_text: Hsla,
    pub remote_diverged_bg: Hsla,
    pub remote_local_bg: Hsla,
    pub remote_local_border: Hsla,
    pub remote_local_text: Hsla,
}

impl ThemePalette {
    pub fn from_appearance(
        mode: ThemeMode,
        workspace_theme: WorkspaceTheme,
        system_is_dark: bool,
        glass_pref: bool,
    ) -> Self {
        let dark = mode.is_dark(system_is_dark);
        let glass = glass_pref;
        let WorkspaceColors {
            surface,
            panel,
            solid,
            text,
            accent,
            link,
        } = workspace_theme.colors(dark);

        if dark {
            // Refined frosted glass tuned for crisp code legibility and whisper-quiet
            // dividers while keeping genuine macOS translucency:
            // - sidebar_bg = 0.91 (232 / 0xe8)
            // - editor_bg / chrome = 0.95 (242 / 0xf2)
            const GLASS_OUTER_ALPHA: f32 = 0.91;
            const GLASS_SHELL_ALPHA: f32 = 0.95;

            let editor = if glass {
                mix_rgb(surface, panel, 0.45)
            } else {
                surface
            };
            let sidebar = solid;
            let titlebar = if glass {
                editor
            } else {
                mix_rgb(editor, text, 0.02)
            };
            let subbar = mix_rgb(surface, panel, 0.45);
            let statusbar = if glass {
                editor
            } else {
                mix_rgb(surface, solid, 0.25)
            };
            let pill_track = mix_rgb(sidebar, panel, 0.42);
            let input = mix_rgb(sidebar, panel, 0.35);
            let control = mix_rgb(solid, text, 0.08);
            let control_hover = mix_rgb(solid, text, 0.13);
            let seg_active = mix_rgb(solid, text, 0.12);
            let row_hover = mix_rgb(sidebar, text, 0.06);
            let row_selected = mix_rgb(sidebar, accent, 0.22);
            let popover = solid;
            let tint = mix_rgb(accent, text, 0.18);
            let frost = mix_rgb(text, accent, 0.10);

            let border = mix_rgb(surface, text, 0.12);
            let border_subtle = mix_rgb(surface, text, 0.08);
            let border_strong = mix_rgb(surface, text, 0.19);

            let outer_a: u8 = if glass {
                (GLASS_OUTER_ALPHA * 255.0).round() as u8 // 0xd9 (217)
            } else {
                0xff
            };
            let shell_a: u8 = if glass {
                (GLASS_SHELL_ALPHA * 255.0).round() as u8 // 0xe3 (227)
            } else {
                0xff
            };

            Self {
                dark: true,
                glass,
                window_bg: if glass {
                    gpui::transparent_black()
                } else {
                    hex_rgba(editor, 0xff)
                },
                titlebar_bg: hex_rgba(titlebar, shell_a),
                sidebar_bg: hex_rgba(sidebar, outer_a),
                editor_bg: hex_rgba(editor, shell_a),
                subbar_bg: if glass {
                    hex_rgba(text, 6)
                } else {
                    hex_rgba(subbar, 0xff)
                },
                statusbar_bg: hex_rgba(statusbar, shell_a),
                pill_track_bg: if glass {
                    hex_rgba(text, 10)
                } else {
                    hex_rgba(pill_track, 0xff)
                },
                input_bg: if glass {
                    hex_rgba(text, 11)
                } else {
                    hex_rgba(input, 0xff)
                },
                control_bg: if glass {
                    hex_rgba(frost, 13)
                } else {
                    hex_rgba(control, 0xff)
                },
                control_hover: if glass {
                    hex_rgba(frost, 22)
                } else {
                    hex_rgba(control_hover, 0xff)
                },
                seg_active_bg: if glass {
                    hex_rgba(accent, 22)
                } else {
                    hex_rgba(mix_rgb(seg_active, accent, 0.28), 0xff)
                },
                seg_active_border: if glass {
                    hex_rgba(accent, 92)
                } else {
                    hex_rgba(mix_rgb(solid, accent, 0.52), 0xff)
                },
                seg_active_text: hex_rgba(mix_rgb(link, 0xffffff, 0.35), 0xff),
                row_hover: if glass {
                    hex_rgba(tint, 13)
                } else {
                    hex_rgba(row_hover, 0xff)
                },
                row_selected: if glass {
                    hex_rgba(tint, 24)
                } else {
                    hex_rgba(row_selected, 0xff)
                },
                popover_bg: hex_rgba(popover, 0xff),

                border: if glass {
                    hex_rgba(text, 24)
                } else {
                    hex_rgba(border, 0xff)
                },
                border_subtle: if glass {
                    hex_rgba(text, 14)
                } else {
                    hex_rgba(border_subtle, 0xff)
                },
                border_strong: if glass {
                    hex_rgba(text, 40)
                } else {
                    hex_rgba(border_strong, 0xff)
                },

                text_primary: hex_rgba(mix_rgb(text, 0xffffff, 0.25), 0xff),
                text_body: hex_rgba(text, 0xff),
                text_secondary: hex_rgba(mix_rgb(surface, text, 0.85), 0xff),
                text_muted: hex_rgba(mix_rgb(surface, text, 0.68), 0xff),
                text_dim: hex_rgba(mix_rgb(surface, text, 0.52), 0xff),
                line_number: hex_rgba(mix_rgb(editor, text, 0.43), 0xff),

                accent: hex_rgba(accent, 0xff),
                accent_soft_bg: hex_rgba(accent, if glass { 22 } else { 0x24 }),
                accent_soft_border: hex_rgba(accent, if glass { 52 } else { 0x52 }),
                accent_text: hex_rgba(link, 0xff),
                chip_active_bg: if glass {
                    hex_rgba(accent, 24)
                } else {
                    hex_rgba(mix_rgb(sidebar, accent, 0.22), 0xff)
                },
                chip_active_border: if glass {
                    hex_rgba(accent, 92)
                } else {
                    hex_rgba(mix_rgb(sidebar, accent, 0.45), 0xff)
                },
                chip_active_text: hex_rgba(link, 0xff),

                add_text: rgba(0x4ac26bff).into(),
                del_text: rgba(0xf47067ff).into(),
                untracked_text: rgba(0x56d364ff).into(),
                renamed_text: hex_rgba(link, 0xff),

                add_row_bg: if glass {
                    rgba(0x2ea04320).into()
                } else {
                    rgba(0x2ea04326).into()
                },
                add_gutter_bg: if glass {
                    rgba(0x2ea0432a).into()
                } else {
                    rgba(0x2ea04335).into()
                },
                add_gutter_text: rgba(0x67bd79ff).into(),

                del_row_bg: if glass {
                    rgba(0xf851491e).into()
                } else {
                    rgba(0xf8514924).into()
                },
                del_gutter_bg: if glass {
                    rgba(0xf8514928).into()
                } else {
                    rgba(0xf8514930).into()
                },
                del_gutter_text: rgba(0xd67a75ff).into(),

                empty_cell_bg: if glass {
                    hex_rgba(0x000000, 10)
                } else {
                    hex_rgba(mix_rgb(editor, 0x000000, 0.28), 0xff)
                },
                gutter_bg: if glass {
                    hex_rgba(0x000000, 8)
                } else {
                    hex_rgba(mix_rgb(editor, 0x000000, 0.22), 0xff)
                },

                hunk_bg: hex_rgba(accent, if glass { 18 } else { 0x1d }),
                hunk_border: hex_rgba(accent, if glass { 44 } else { 0x3b }),
                hunk_text: hex_rgba(link, 0xff),

                reviewed_bg: if glass {
                    rgba(0x2ea0431e).into()
                } else {
                    rgba(0x2ea04333).into()
                },
                reviewed_border: if glass {
                    rgba(0x3fb95055).into()
                } else {
                    rgba(0x3fb95080).into()
                },
                reviewed_dot_border: rgba(0x3fb950ff).into(),

                minimap_bg: if glass {
                    hex_rgba(0x000000, 8)
                } else {
                    hex_rgba(statusbar, 0xff)
                },
                minimap_viewport: rgba(0xffffff14).into(),
                minimap_viewport_border: rgba(0xffffff2a).into(),
                minimap_add: rgba(0x3fb950ff).into(),
                minimap_del: rgba(0xf47067ff).into(),

                tree_guide: rgba(0xffffff17).into(),
                tree_guide_active: rgba(0xffffff38).into(),
                tree_mod: rgba(0x38bdf8ff).into(),
                tree_add: rgba(0x2dd4bfff).into(),
                tree_del: rgba(0xf87171ff).into(),
                tree_ren: rgba(0xc084fcff).into(),
                tree_dir_dot_mod: rgba(0x1f8ea8ff).into(),
                tree_dir_dot_add: rgba(0x1e9e89ff).into(),
                tree_dir_dot_del: rgba(0xd9534fff).into(),

                remote_ahead_bg: rgba(0x38bdf824).into(),
                remote_ahead_border: rgba(0x38bdf857).into(),
                remote_ahead_text: rgba(0x38bdf8ff).into(),
                remote_behind_bg: rgba(0xf59e0b26).into(),
                remote_behind_border: rgba(0xf59e0b61).into(),
                remote_behind_text: rgba(0xfbbf24ff).into(),
                remote_diverged_bg: rgba(0xfb923c26).into(),
                remote_local_bg: rgba(0xa78bfa1f).into(),
                remote_local_border: rgba(0xa78bfa52).into(),
                remote_local_text: rgba(0xc4b5fdff).into(),
            }
        } else {
            // Refined frosted light glass tuned for crisp dark-on-light code legibility
            // with delicate ink hairline dividers:
            // - sidebar_bg = 0.88 (224 / 0xe0)
            // - editor_bg / chrome = 0.93 (237 / 0xed)
            const LIGHT_GLASS_OUTER_ALPHA: f32 = 0.88;
            const LIGHT_GLASS_SHELL_ALPHA: f32 = 0.93;

            let editor = solid;
            let sidebar = surface;
            let titlebar = mix_rgb(solid, surface, 0.45);
            let subbar = mix_rgb(solid, surface, 0.6);
            let statusbar = mix_rgb(solid, surface, 0.65);
            let input = solid;
            let control = mix_rgb(solid, text, 0.06);
            let control_hover = mix_rgb(solid, text, 0.11);
            let seg_active = solid;
            let row_hover = mix_rgb(sidebar, text, 0.05);
            let row_selected = mix_rgb(sidebar, accent, 0.16);
            let popover = solid;

            let border = mix_rgb(surface, text, 0.14);
            let border_subtle = mix_rgb(surface, text, 0.09);
            let border_strong = mix_rgb(surface, text, 0.22);

            let outer_a: u8 = if glass {
                (LIGHT_GLASS_OUTER_ALPHA * 255.0).round() as u8
            } else {
                0xff
            };
            let shell_a: u8 = if glass {
                (LIGHT_GLASS_SHELL_ALPHA * 255.0).round() as u8
            } else {
                0xff
            };

            Self {
                dark: false,
                glass,
                window_bg: if glass {
                    gpui::transparent_black()
                } else {
                    hex_rgba(editor, 0xff)
                },
                titlebar_bg: hex_rgba(titlebar, shell_a),
                sidebar_bg: hex_rgba(sidebar, outer_a),
                editor_bg: hex_rgba(editor, shell_a),
                subbar_bg: if glass {
                    hex_rgba(text, 8)
                } else {
                    hex_rgba(subbar, 0xff)
                },
                statusbar_bg: hex_rgba(statusbar, shell_a),
                pill_track_bg: if glass {
                    hex_rgba(text, 12)
                } else {
                    hex_rgba(statusbar, 0xff)
                },
                input_bg: if glass {
                    hex_rgba(0xffffff, 180)
                } else {
                    hex_rgba(input, 0xff)
                },
                control_bg: if glass {
                    hex_rgba(0xffffff, 140)
                } else {
                    hex_rgba(control, 0xff)
                },
                control_hover: if glass {
                    hex_rgba(0xffffff, 204)
                } else {
                    hex_rgba(control_hover, 0xff)
                },
                seg_active_bg: if glass {
                    hex_rgba(accent, 28)
                } else {
                    hex_rgba(mix_rgb(seg_active, accent, 0.14), 0xff)
                },
                seg_active_border: if glass {
                    hex_rgba(accent, 96)
                } else {
                    hex_rgba(mix_rgb(seg_active, accent, 0.46), 0xff)
                },
                seg_active_text: hex_rgba(link, 0xff),
                row_hover: if glass {
                    hex_rgba(text, 11)
                } else {
                    hex_rgba(row_hover, 0xff)
                },
                row_selected: if glass {
                    hex_rgba(accent, 30)
                } else {
                    hex_rgba(row_selected, 0xff)
                },
                popover_bg: hex_rgba(popover, 0xff),

                border: if glass {
                    hex_rgba(text, 24)
                } else {
                    hex_rgba(border, 0xff)
                },
                border_subtle: if glass {
                    hex_rgba(text, 14)
                } else {
                    hex_rgba(border_subtle, 0xff)
                },
                border_strong: if glass {
                    hex_rgba(text, 40)
                } else {
                    hex_rgba(border_strong, 0xff)
                },

                text_primary: hex_rgba(mix_rgb(text, 0x000000, 0.35), 0xff),
                text_body: hex_rgba(text, 0xff),
                text_secondary: hex_rgba(mix_rgb(surface, text, 0.80), 0xff),
                text_muted: hex_rgba(mix_rgb(surface, text, 0.58), 0xff),
                text_dim: hex_rgba(mix_rgb(surface, text, 0.42), 0xff),
                line_number: hex_rgba(mix_rgb(editor, text, 0.38), 0xff),

                accent: hex_rgba(accent, 0xff),
                accent_soft_bg: hex_rgba(accent, 0x1c),
                accent_soft_border: hex_rgba(accent, 0x45),
                accent_text: hex_rgba(link, 0xff),
                chip_active_bg: if glass {
                    hex_rgba(accent, 26)
                } else {
                    hex_rgba(mix_rgb(solid, accent, 0x14 as f32 / 255.0), 0xff)
                },
                chip_active_border: if glass {
                    hex_rgba(accent, 96)
                } else {
                    hex_rgba(mix_rgb(solid, accent, 0.42), 0xff)
                },
                chip_active_text: hex_rgba(link, 0xff),

                add_text: rgba(0x1a7f37ff).into(),
                del_text: rgba(0xcf222eff).into(),
                untracked_text: rgba(0x1a7f37ff).into(),
                renamed_text: hex_rgba(link, 0xff),

                add_row_bg: rgba(0x2da44e22).into(),
                add_gutter_bg: rgba(0x2da44e33).into(),
                add_gutter_text: rgba(0x1a7f37ff).into(),

                del_row_bg: rgba(0xcf222e1c).into(),
                del_gutter_bg: rgba(0xcf222e2b).into(),
                del_gutter_text: rgba(0xcf222eff).into(),

                empty_cell_bg: if glass {
                    hex_rgba(text, 10)
                } else {
                    hex_rgba(mix_rgb(editor, surface, 0.55), 0xff)
                },
                gutter_bg: if glass {
                    hex_rgba(text, 7)
                } else {
                    hex_rgba(mix_rgb(editor, surface, 0.45), 0xff)
                },

                hunk_bg: hex_rgba(accent, 0x16),
                hunk_border: hex_rgba(accent, 0x36),
                hunk_text: hex_rgba(link, 0xff),

                reviewed_bg: rgba(0x2da44e24).into(),
                reviewed_border: rgba(0x1a7f3766).into(),
                reviewed_dot_border: rgba(0x1a7f37ff).into(),

                minimap_bg: if glass {
                    hex_rgba(text, 6)
                } else {
                    hex_rgba(statusbar, 0xff)
                },
                minimap_viewport: rgba(0x00000012).into(),
                minimap_viewport_border: rgba(0x00000024).into(),
                minimap_add: rgba(0x2da44eff).into(),
                minimap_del: rgba(0xcf222eff).into(),

                tree_guide: rgba(0x0f172a1a).into(),
                tree_guide_active: rgba(0x0f172a45).into(),
                tree_mod: rgba(0x0284c7ff).into(),
                tree_add: rgba(0x0d9488ff).into(),
                tree_del: rgba(0xdc2626ff).into(),
                tree_ren: rgba(0x9333eaff).into(),
                tree_dir_dot_mod: rgba(0x0284c7ff).into(),
                tree_dir_dot_add: rgba(0x0d9488ff).into(),
                tree_dir_dot_del: rgba(0xdc2626ff).into(),

                remote_ahead_bg: rgba(0x0284c71c).into(),
                remote_ahead_border: rgba(0x0284c752).into(),
                remote_ahead_text: rgba(0x0284c7ff).into(),
                remote_behind_bg: rgba(0xd977061f).into(),
                remote_behind_border: rgba(0xd977065c).into(),
                remote_behind_text: rgba(0xb45309ff).into(),
                remote_diverged_bg: rgba(0xea580c1c).into(),
                remote_local_bg: rgba(0x7c3aed1a).into(),
                remote_local_border: rgba(0x7c3aed47).into(),
                remote_local_text: rgba(0x7c3aedff).into(),
            }
        }
    }
}

thread_local! {
    static CURRENT_PALETTE: Cell<ThemePalette> = Cell::new(
        ThemePalette::from_appearance(ThemeMode::Dark, WorkspaceTheme::Default, true, true)
    );
}

/// Facade reading the active main-thread `ThemePalette`.
#[derive(Clone, Copy)]
pub struct Palette;

impl Palette {
    pub fn set_current(palette: ThemePalette) {
        CURRENT_PALETTE.with(|cell| cell.set(palette));
    }

    pub fn current() -> ThemePalette {
        CURRENT_PALETTE.with(|cell| cell.get())
    }

    pub fn window_bg() -> Hsla { Self::current().window_bg }
    pub fn titlebar_bg() -> Hsla { Self::current().titlebar_bg }
    pub fn sidebar_bg() -> Hsla { Self::current().sidebar_bg }
    pub fn editor_bg() -> Hsla { Self::current().editor_bg }
    pub fn subbar_bg() -> Hsla { Self::current().subbar_bg }
    pub fn statusbar_bg() -> Hsla { Self::current().statusbar_bg }
    pub fn pill_track_bg() -> Hsla { Self::current().pill_track_bg }
    pub fn input_bg() -> Hsla { Self::current().input_bg }
    pub fn control_bg() -> Hsla { Self::current().control_bg }
    pub fn control_hover() -> Hsla { Self::current().control_hover }
    pub fn seg_active_bg() -> Hsla { Self::current().seg_active_bg }
    pub fn seg_active_border() -> Hsla { Self::current().seg_active_border }
    pub fn seg_active_text() -> Hsla { Self::current().seg_active_text }
    pub fn row_hover() -> Hsla { Self::current().row_hover }
    pub fn row_selected() -> Hsla { Self::current().row_selected }
    pub fn popover_bg() -> Hsla { Self::current().popover_bg }

    pub fn border() -> Hsla { Self::current().border }
    pub fn border_subtle() -> Hsla { Self::current().border_subtle }
    pub fn border_strong() -> Hsla { Self::current().border_strong }

    pub fn text_primary() -> Hsla { Self::current().text_primary }
    pub fn text_body() -> Hsla { Self::current().text_body }
    pub fn text_secondary() -> Hsla { Self::current().text_secondary }
    pub fn text_muted() -> Hsla { Self::current().text_muted }
    pub fn text_dim() -> Hsla { Self::current().text_dim }
    pub fn line_number() -> Hsla { Self::current().line_number }

    pub fn accent() -> Hsla { Self::current().accent }
    pub fn accent_soft_bg() -> Hsla { Self::current().accent_soft_bg }
    pub fn accent_soft_border() -> Hsla { Self::current().accent_soft_border }
    pub fn accent_text() -> Hsla { Self::current().accent_text }
    pub fn chip_active_bg() -> Hsla { Self::current().chip_active_bg }
    pub fn chip_active_border() -> Hsla { Self::current().chip_active_border }
    pub fn chip_active_text() -> Hsla { Self::current().chip_active_text }

    pub fn add_text() -> Hsla { Self::current().add_text }
    pub fn del_text() -> Hsla { Self::current().del_text }
    pub fn untracked_text() -> Hsla { Self::current().untracked_text }
    pub fn renamed_text() -> Hsla { Self::current().renamed_text }

    pub fn add_row_bg() -> Hsla { Self::current().add_row_bg }
    pub fn add_gutter_bg() -> Hsla { Self::current().add_gutter_bg }
    pub fn add_gutter_text() -> Hsla { Self::current().add_gutter_text }

    pub fn del_row_bg() -> Hsla { Self::current().del_row_bg }
    pub fn del_gutter_bg() -> Hsla { Self::current().del_gutter_bg }
    pub fn del_gutter_text() -> Hsla { Self::current().del_gutter_text }

    pub fn empty_cell_bg() -> Hsla { Self::current().empty_cell_bg }
    pub fn gutter_bg() -> Hsla { Self::current().gutter_bg }

    pub fn hunk_bg() -> Hsla { Self::current().hunk_bg }
    pub fn hunk_border() -> Hsla { Self::current().hunk_border }
    pub fn hunk_text() -> Hsla { Self::current().hunk_text }

    pub fn reviewed_bg() -> Hsla { Self::current().reviewed_bg }
    pub fn reviewed_border() -> Hsla { Self::current().reviewed_border }
    pub fn reviewed_dot_border() -> Hsla { Self::current().reviewed_dot_border }

    pub fn minimap_bg() -> Hsla { Self::current().minimap_bg }
    pub fn minimap_viewport() -> Hsla { Self::current().minimap_viewport }
    pub fn minimap_viewport_border() -> Hsla { Self::current().minimap_viewport_border }
    pub fn minimap_add() -> Hsla { Self::current().minimap_add }
    pub fn minimap_del() -> Hsla { Self::current().minimap_del }

    pub fn tree_guide() -> Hsla { Self::current().tree_guide }
    pub fn tree_guide_active() -> Hsla { Self::current().tree_guide_active }
    pub fn tree_mod() -> Hsla { Self::current().tree_mod }
    pub fn tree_add() -> Hsla { Self::current().tree_add }
    pub fn tree_del() -> Hsla { Self::current().tree_del }
    pub fn tree_ren() -> Hsla { Self::current().tree_ren }
    pub fn tree_dir_dot_mod() -> Hsla { Self::current().tree_dir_dot_mod }
    pub fn tree_dir_dot_add() -> Hsla { Self::current().tree_dir_dot_add }
    pub fn tree_dir_dot_del() -> Hsla { Self::current().tree_dir_dot_del }

    pub fn remote_ahead_bg() -> Hsla { Self::current().remote_ahead_bg }
    pub fn remote_ahead_border() -> Hsla { Self::current().remote_ahead_border }
    pub fn remote_ahead_text() -> Hsla { Self::current().remote_ahead_text }
    pub fn remote_behind_bg() -> Hsla { Self::current().remote_behind_bg }
    pub fn remote_behind_border() -> Hsla { Self::current().remote_behind_border }
    pub fn remote_behind_text() -> Hsla { Self::current().remote_behind_text }
    pub fn remote_diverged_bg() -> Hsla { Self::current().remote_diverged_bg }
    pub fn remote_local_bg() -> Hsla { Self::current().remote_local_bg }
    pub fn remote_local_border() -> Hsla { Self::current().remote_local_border }
    pub fn remote_local_text() -> Hsla { Self::current().remote_local_text }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dark_glass_uses_subtle_frosted_opacity() {
        let glass = ThemePalette::from_appearance(ThemeMode::Dark, WorkspaceTheme::Default, true, true);
        assert!(glass.glass);
        assert_eq!(glass.window_bg.a, 0.0);
        // Refined frosted sidebar alpha = 0.91 (232 / 255)
        assert!((glass.sidebar_bg.a - (232.0 / 255.0)).abs() < 1e-4);
        // Refined frosted diff pane alpha = 0.95 (242 / 255)
        assert!((glass.editor_bg.a - (242.0 / 255.0)).abs() < 1e-4);
        assert!((glass.titlebar_bg.a - (242.0 / 255.0)).abs() < 1e-4);
        assert!((glass.statusbar_bg.a - (242.0 / 255.0)).abs() < 1e-4);
        // Subtle hairline glass borders (soft, non-harsh) and translucent controls
        assert!(glass.border.a >= 0.08 && glass.border.a <= 0.14);
        assert!(glass.border_subtle.a < glass.border.a);
        assert!(glass.border_strong.a > glass.border.a && glass.border_strong.a <= 0.20);

        let solid = ThemePalette::from_appearance(ThemeMode::Dark, WorkspaceTheme::Default, true, false);
        assert!(!solid.glass);
        assert_eq!(solid.sidebar_bg.a, 1.0);
        assert_eq!(solid.editor_bg.a, 1.0);

        let light_glass =
            ThemePalette::from_appearance(ThemeMode::Light, WorkspaceTheme::Default, false, true);
        assert!(light_glass.glass);
        assert_eq!(light_glass.window_bg.a, 0.0);
        assert!((light_glass.sidebar_bg.a - (224.0 / 255.0)).abs() < 1e-4);
        assert!((light_glass.editor_bg.a - (237.0 / 255.0)).abs() < 1e-4);
        assert!(light_glass.border.a >= 0.08 && light_glass.border.a <= 0.14);

        let light_solid =
            ThemePalette::from_appearance(ThemeMode::Light, WorkspaceTheme::Default, false, false);
        assert!(!light_solid.glass);
        assert_eq!(light_solid.sidebar_bg.a, 1.0);
        assert_eq!(light_solid.editor_bg.a, 1.0);
    }
}
