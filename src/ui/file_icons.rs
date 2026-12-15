use gpui::{AnyElement, Hsla, IntoElement, ParentElement, Styled, div, px, rgba, svg};

use crate::theme::Palette;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum IconKind {
    Rust,
    SvgImage,
    Yaml,
    Json,
    JavaScript,
    TypeScript,
    Go,
    Python,
    Html,
    Css,
    Markdown,
    Shell,
    Config,
    Swift,
    CStyle,
    Generic,
}

fn classify_file(file_name: &str) -> IconKind {
    let lower = file_name.to_ascii_lowercase();
    if lower == "go.mod" || lower == "go.sum" || lower == "go.work" {
        return IconKind::Go;
    }
    if lower == "cargo.toml"
        || lower == "cargo.lock"
        || lower == "dockerfile"
        || lower == "makefile"
        || lower.starts_with(".env")
        || lower == ".gitignore"
        || lower == ".gitattributes"
    {
        return IconKind::Config;
    }

    let ext = lower.rsplit_once('.').map(|(_, e)| e).unwrap_or("");
    match ext {
        "rs" => IconKind::Rust,
        "svg" | "png" | "jpg" | "jpeg" | "gif" | "webp" | "ico" | "icns" => IconKind::SvgImage,
        "yaml" | "yml" => IconKind::Yaml,
        "json" | "jsonc" | "jsonl" => IconKind::Json,
        "js" | "mjs" | "cjs" | "jsx" => IconKind::JavaScript,
        "ts" | "mts" | "cts" | "tsx" => IconKind::TypeScript,
        "go" => IconKind::Go,
        "py" | "pyi" => IconKind::Python,
        "html" | "htm" | "xml" | "plist" | "vue" | "svelte" => IconKind::Html,
        "css" | "scss" | "sass" | "less" => IconKind::Css,
        "md" | "mdx" | "txt" => IconKind::Markdown,
        "sh" | "bash" | "zsh" | "fish" => IconKind::Shell,
        "toml" | "ini" | "conf" | "cfg" | "lock" | "properties" => IconKind::Config,
        "swift" => IconKind::Swift,
        "c" | "h" | "cc" | "cpp" | "cxx" | "hpp" | "m" | "mm" | "java" | "kt" | "proto" | "sql" => {
            IconKind::CStyle
        }
        _ => IconKind::Generic,
    }
}

fn badge(bg: Hsla, fg: Hsla, label: &'static str) -> AnyElement {
    div()
        .w(px(13.0))
        .h(px(13.0))
        .rounded(px(3.0))
        .bg(bg)
        .flex()
        .items_center()
        .justify_center()
        .font_family("Menlo")
        .text_size(px(7.5))
        .font_weight(gpui::FontWeight::EXTRA_BOLD)
        .text_color(fg)
        .child(label)
        .into_any_element()
}

/// Render a crisp 14x14 file-type icon matching the Option A tree aesthetic.
pub fn render_file_type_icon(file_name: &str) -> AnyElement {
    let dark = Palette::current().dark;
    match classify_file(file_name) {
        IconKind::Rust => svg()
            .path("icons/file-rust.svg")
            .size(px(14.0))
            .text_color(if dark {
                rgba(0xf59e56ff)
            } else {
                rgba(0xd96b27ff)
            })
            .into_any_element(),

        // Overlapping warm circle + rounded square matching the reference SVG icon
        IconKind::SvgImage => div()
            .w(px(14.0))
            .h(px(14.0))
            .relative()
            .child(
                div()
                    .absolute()
                    .top(px(1.5))
                    .left(px(1.5))
                    .w(px(7.0))
                    .h(px(7.0))
                    .rounded_full()
                    .bg(if dark {
                        rgba(0x9a6434ff)
                    } else {
                        rgba(0xc27838ff)
                    }),
            )
            .child(
                div()
                    .absolute()
                    .bottom(px(1.5))
                    .right(px(1.5))
                    .w(px(7.0))
                    .h(px(7.0))
                    .rounded(px(2.0))
                    .bg(if dark {
                        rgba(0xf59e56ff)
                    } else {
                        rgba(0xea8632ff)
                    }),
            )
            .into_any_element(),

        IconKind::Yaml => svg()
            .path("icons/file-yaml.svg")
            .size(px(14.0))
            .text_color(if dark {
                rgba(0xf472b6ff)
            } else {
                rgba(0xdb2777ff)
            })
            .into_any_element(),

        IconKind::Json => svg()
            .path("icons/file-json.svg")
            .size(px(14.0))
            .text_color(if dark {
                rgba(0xfbbf24ff)
            } else {
                rgba(0xd97706ff)
            })
            .into_any_element(),

        IconKind::JavaScript => badge(
            if dark {
                rgba(0xeab308ff).into()
            } else {
                rgba(0xca8a04ff).into()
            },
            rgba(0x18181bff).into(),
            "JS",
        ),

        IconKind::TypeScript => badge(
            if dark {
                rgba(0x3178c6ff).into()
            } else {
                rgba(0x2563ebff).into()
            },
            rgba(0xffffffff).into(),
            "TS",
        ),

        IconKind::Go => svg()
            .path("icons/file-go.svg")
            .size(px(15.0))
            .text_color(if dark {
                rgba(0x00add8ff)
            } else {
                rgba(0x007d9cff)
            })
            .into_any_element(),

        IconKind::Python => badge(
            if dark {
                rgba(0x3b82f6ff).into()
            } else {
                rgba(0x2563ebff).into()
            },
            rgba(0xfef08aff).into(),
            "PY",
        ),

        IconKind::Html => svg()
            .path("icons/file-code.svg")
            .size(px(14.0))
            .text_color(if dark {
                rgba(0xfb923cff)
            } else {
                rgba(0xea580cff)
            })
            .into_any_element(),

        IconKind::Css => svg()
            .path("icons/file-code.svg")
            .size(px(14.0))
            .text_color(if dark {
                rgba(0x38bdf8ff)
            } else {
                rgba(0x0284c7ff)
            })
            .into_any_element(),

        IconKind::Markdown => svg()
            .path("icons/file-md.svg")
            .size(px(14.0))
            .text_color(if dark {
                rgba(0x93c5fdff)
            } else {
                rgba(0x2563ebff)
            })
            .into_any_element(),

        IconKind::Shell => svg()
            .path("icons/file-shell.svg")
            .size(px(14.0))
            .text_color(if dark {
                rgba(0x4ade80ff)
            } else {
                rgba(0x16a34aff)
            })
            .into_any_element(),

        IconKind::Config => svg()
            .path("icons/settings.svg")
            .size(px(13.0))
            .text_color(if dark {
                rgba(0xa78bfaff)
            } else {
                rgba(0x7c3aedff)
            })
            .into_any_element(),

        IconKind::Swift => svg()
            .path("icons/file-code.svg")
            .size(px(14.0))
            .text_color(if dark {
                rgba(0xf97316ff)
            } else {
                rgba(0xea580cff)
            })
            .into_any_element(),

        IconKind::CStyle => svg()
            .path("icons/file-code.svg")
            .size(px(14.0))
            .text_color(if dark {
                rgba(0x60a5faff)
            } else {
                rgba(0x2563ebff)
            })
            .into_any_element(),

        IconKind::Generic => svg()
            .path("icons/file-generic.svg")
            .size(px(13.5))
            .text_color(Palette::text_muted())
            .into_any_element(),
    }
}
