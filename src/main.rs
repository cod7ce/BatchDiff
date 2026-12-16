mod cli_install;
mod control;
mod git;
mod locale;
mod model;
mod state;
mod syntax;
mod theme;
mod ui;
mod updates;
mod watcher;
mod window_style;
mod workspace_theme;

use std::borrow::Cow;
use std::path::PathBuf;

use gpui::{
    App, AppContext, Application, AssetSource, Bounds, KeyBinding, Menu, MenuItem, OsAction,
    Result, SharedString, TitlebarOptions, WindowBackgroundAppearance, WindowBounds, WindowOptions,
    point, px, size,
};
use gpui_component::Root;
use gpui_component::theme::{Theme, ThemeMode};
use gpui_component_assets::Assets as ComponentAssets;

use ui::app_view::BatchDiffWorkspace;
use ui::{
    CheckForUpdates, CloseActiveTab, CloseOverlay, CloseWindow, CopyAiReview, ExpandContext,
    FocusFilter, FontSizeDown, FontSizeReset, FontSizeUp, InstallCli, NextFile, NextHunk,
    NextScope, NextTab, OpenInEditor, OpenPreferences, OpenTabLauncher, PrevFile, PrevHunk,
    PrevScope, PrevTab, Quit,
    RefreshBatch, ScrollHorizReset, ScrollLeft, ScrollRight, SelectTab1, SelectTab2, SelectTab3,
    SelectTab4, SelectTab5, SelectTab6, SelectTab7, SelectTab8, SelectTab9, StageSelectedFile,
    ToggleIgnoreWhitespace, ToggleNotesPanel, ToggleReviewed, ToggleShortcuts,
    ToggleShowWhitespace, ToggleSidebar, ToggleSoftWrap, ToggleSplitMode, UnstageSelectedFile,
};

const APP_NAME: &str = "BatchDiff · ONES";
const TITLEBAR_CENTER_Y: f32 = 19.0;

struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        match path {
            "app-icon-dark.png" => Ok(Some(Cow::Borrowed(include_bytes!(
                "../assets/app-icon-dark.png"
            )))),
            "app-icon-light.png" => Ok(Some(Cow::Borrowed(include_bytes!(
                "../assets/app-icon-light.png"
            )))),
            "app-logo-dark.png" => Ok(Some(Cow::Borrowed(include_bytes!(
                "../assets/app-logo-dark.png"
            )))),
            "app-logo-light.png" => Ok(Some(Cow::Borrowed(include_bytes!(
                "../assets/app-logo-light.png"
            )))),
            "icons/sidebar.svg" => Ok(Some(Cow::Borrowed(include_bytes!(
                "../assets/icons/sidebar.svg"
            )))),
            "icons/refresh.svg" => Ok(Some(Cow::Borrowed(include_bytes!(
                "../assets/icons/refresh.svg"
            )))),
            "icons/settings.svg" => Ok(Some(Cow::Borrowed(include_bytes!(
                "../assets/icons/settings.svg"
            )))),
            "icons/search.svg" => Ok(Some(Cow::Borrowed(include_bytes!(
                "../assets/icons/search.svg"
            )))),
            "icons/check.svg" => Ok(Some(Cow::Borrowed(include_bytes!(
                "../assets/icons/check.svg"
            )))),
            "icons/copy.svg" => Ok(Some(Cow::Borrowed(include_bytes!(
                "../assets/icons/copy.svg"
            )))),
            "icons/external.svg" => Ok(Some(Cow::Borrowed(include_bytes!(
                "../assets/icons/external.svg"
            )))),
            "icons/folder.svg" => Ok(Some(Cow::Borrowed(include_bytes!(
                "../assets/icons/folder.svg"
            )))),
            "icons/notes.svg" => Ok(Some(Cow::Borrowed(include_bytes!(
                "../assets/icons/notes.svg"
            )))),
            "icons/diff-split.svg" => Ok(Some(Cow::Borrowed(include_bytes!(
                "../assets/icons/diff-split.svg"
            )))),
            "icons/diff-unified.svg" => Ok(Some(Cow::Borrowed(include_bytes!(
                "../assets/icons/diff-unified.svg"
            )))),
            "icons/sliders.svg" => Ok(Some(Cow::Borrowed(include_bytes!(
                "../assets/icons/sliders.svg"
            )))),
            "icons/wrap-text.svg" => Ok(Some(Cow::Borrowed(include_bytes!(
                "../assets/icons/wrap-text.svg"
            )))),
            "icons/whitespace.svg" => Ok(Some(Cow::Borrowed(include_bytes!(
                "../assets/icons/whitespace.svg"
            )))),
            "icons/ignore-whitespace.svg" => Ok(Some(Cow::Borrowed(include_bytes!(
                "../assets/icons/ignore-whitespace.svg"
            )))),
            "icons/chevron-down.svg" => Ok(Some(Cow::Borrowed(include_bytes!(
                "../assets/icons/chevron-down.svg"
            )))),
            "icons/chevron-right.svg" => Ok(Some(Cow::Borrowed(include_bytes!(
                "../assets/icons/chevron-right.svg"
            )))),
            "icons/fold-all.svg" => Ok(Some(Cow::Borrowed(include_bytes!(
                "../assets/icons/fold-all.svg"
            )))),
            "icons/file-rust.svg" => Ok(Some(Cow::Borrowed(include_bytes!(
                "../assets/icons/file-rust.svg"
            )))),
            "icons/file-go.svg" => Ok(Some(Cow::Borrowed(include_bytes!(
                "../assets/icons/file-go.svg"
            )))),
            "icons/file-code.svg" => Ok(Some(Cow::Borrowed(include_bytes!(
                "../assets/icons/file-code.svg"
            )))),
            "icons/file-json.svg" => Ok(Some(Cow::Borrowed(include_bytes!(
                "../assets/icons/file-json.svg"
            )))),
            "icons/file-yaml.svg" => Ok(Some(Cow::Borrowed(include_bytes!(
                "../assets/icons/file-yaml.svg"
            )))),
            "icons/file-md.svg" => Ok(Some(Cow::Borrowed(include_bytes!(
                "../assets/icons/file-md.svg"
            )))),
            "icons/file-shell.svg" => Ok(Some(Cow::Borrowed(include_bytes!(
                "../assets/icons/file-shell.svg"
            )))),
            "icons/file-generic.svg" => Ok(Some(Cow::Borrowed(include_bytes!(
                "../assets/icons/file-generic.svg"
            )))),
            _ => ComponentAssets.load(path),
        }
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let mut paths = ComponentAssets.list(path)?;
        for asset in [
            "app-icon-dark.png",
            "app-icon-light.png",
            "app-logo-dark.png",
            "app-logo-light.png",
            "icons/sidebar.svg",
            "icons/refresh.svg",
            "icons/settings.svg",
            "icons/search.svg",
            "icons/check.svg",
            "icons/copy.svg",
            "icons/external.svg",
            "icons/notes.svg",
            "icons/diff-split.svg",
            "icons/diff-unified.svg",
            "icons/sliders.svg",
            "icons/wrap-text.svg",
            "icons/whitespace.svg",
            "icons/ignore-whitespace.svg",
            "icons/chevron-down.svg",
            "icons/chevron-right.svg",
            "icons/fold-all.svg",
            "icons/file-rust.svg",
            "icons/file-go.svg",
            "icons/file-code.svg",
            "icons/file-json.svg",
            "icons/file-yaml.svg",
            "icons/file-md.svg",
            "icons/file-shell.svg",
            "icons/file-generic.svg",
        ] {
            if asset.starts_with(path) {
                paths.push(asset.into());
            }
        }
        Ok(paths)
    }
}

fn parse_cli_args() -> (bool, Option<String>, Vec<PathBuf>) {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut dump_mode = false;
    let mut paths = Vec::new();
    let mut hint: Option<String> = None;

    for arg in args {
        if arg == "--dump" {
            dump_mode = true;
            continue;
        }
        if arg.starts_with('-') {
            continue;
        }
        let p = PathBuf::from(&arg);
        if p.exists() && p.is_dir() {
            paths.push(p);
        } else if hint.is_none() {
            hint = Some(arg);
        }
    }

    (dump_mode, hint, paths)
}

fn run_dump_mode(hint: Option<&str>, paths: &[PathBuf]) {
    let mut batches = Vec::new();
    if !paths.is_empty()
        && let Some(custom) = git::discovery::build_custom_batch(paths)
    {
        batches.push(custom);
    }
    let rules = state::AppStateStore::load().auto_match_rules;
    batches.extend(git::discovery::discover_batches_from_rules(&rules));

    println!("BatchDiff · ONES — Discovered {} batches", batches.len());
    for b in &batches {
        let dirty = b.dirty_repo_count(model::DiffScope::Unstaged);
        let files = b.file_count(model::DiffScope::Unstaged);
        let (add, del) = b.stats_in_scope(model::DiffScope::Unstaged);
        println!(
            "  - {:<36} {}/{} dirty repos · {:>3} unstaged files (+{} -{})",
            b.display_name,
            dirty,
            b.total_repo_count(),
            files,
            add,
            del
        );
    }

    let target = hint
        .and_then(|h| {
            let hl = h.to_lowercase();
            batches.iter().find(|b| b.id == hl)
        })
        .or_else(|| batches.first());

    if let Some(b) = target {
        println!("\nInspecting batch `{}` ({}):", b.display_name, b.source_label);
        for r in &b.repos {
            let cnt = r.files_in_scope(model::DiffScope::Unstaged);
            if cnt > 0 {
                println!("  [{}] branch={} ({} files)", r.repo_name, r.branch, cnt);
                for f in r.files.iter().filter(|f| f.matches_scope(model::DiffScope::Unstaged)).take(3) {
                    let raw = git::diff::load_file_diff(f, model::DiffScope::Unstaged, 3, false);
                    let rendered = syntax::build_rendered_diff(
                        f.key.clone(),
                        model::DiffScope::Unstaged,
                        3,
                        raw,
                        true,
                        false,
                    );
                    println!(
                        "     {} {} (+{} -{}) -> {} split rows, {} unified rows, {} hunks",
                        f.status.short_tag(),
                        f.key.rel_path,
                        f.additions,
                        f.deletions,
                        rendered.split_rows.len(),
                        rendered.unified_rows.len(),
                        rendered.split_hunk_indices.len(),
                    );
                }
            }
        }
    }
}

pub fn apply_app_menus(lang: locale::Language, cx: &mut App) {
    let m = |en: &'static str| lang.text(en);
    cx.set_menus(vec![
        Menu {
            name: APP_NAME.into(),
            items: vec![
                MenuItem::action(m("Settings…"), OpenPreferences),
                MenuItem::action(m("Check for Updates…"), CheckForUpdates),
                MenuItem::action(m("Install batchdiff CLI…"), InstallCli),
                MenuItem::separator(),
                MenuItem::action(m("Quit BatchDiff · ONES"), Quit),
            ],
        },
        Menu {
            name: m("File").into(),
            items: vec![
                MenuItem::action(m("New Tab / Custom Group…"), OpenTabLauncher),
                MenuItem::action(m("Close Tab"), CloseActiveTab),
                MenuItem::separator(),
                MenuItem::action(m("Open Current File in Editor"), OpenInEditor),
                MenuItem::action(m("Copy AI Review Notes (Markdown)"), CopyAiReview),
                MenuItem::separator(),
                MenuItem::action(m("Close Window"), CloseWindow),
            ],
        },
        Menu {
            name: m("Edit").into(),
            items: vec![
                MenuItem::os_action(m("Cut"), gpui_component::input::Cut, OsAction::Cut),
                MenuItem::os_action(m("Copy"), gpui_component::input::Copy, OsAction::Copy),
                MenuItem::os_action(m("Paste"), gpui_component::input::Paste, OsAction::Paste),
                MenuItem::os_action(
                    m("Select All"),
                    gpui_component::input::SelectAll,
                    OsAction::SelectAll,
                ),
            ],
        },
        Menu {
            name: m("View").into(),
            items: vec![
                MenuItem::action(m("Refresh Worktrees"), RefreshBatch),
                MenuItem::separator(),
                MenuItem::action(m("Toggle Sidebar"), ToggleSidebar),
                MenuItem::action(m("Toggle Split / Unified"), ToggleSplitMode),
                MenuItem::action(m("Soft Wrap"), ToggleSoftWrap),
                MenuItem::action(m("Show Whitespace"), ToggleShowWhitespace),
                MenuItem::action(m("Ignore Whitespace"), ToggleIgnoreWhitespace),
                MenuItem::action(m("Toggle AI Review Notes"), ToggleNotesPanel),
                MenuItem::separator(),
                MenuItem::action(m("Next File"), NextFile),
                MenuItem::action(m("Previous File"), PrevFile),
                MenuItem::action(m("Next Hunk"), NextHunk),
                MenuItem::action(m("Previous Hunk"), PrevHunk),
                MenuItem::action(m("Toggle Reviewed"), ToggleReviewed),
                MenuItem::action(m("Stage File"), StageSelectedFile),
                MenuItem::action(m("Unstage File"), UnstageSelectedFile),
                MenuItem::separator(),
                MenuItem::action(m("Increase Font Size"), FontSizeUp),
                MenuItem::action(m("Decrease Font Size"), FontSizeDown),
                MenuItem::action(m("Reset Font Size"), FontSizeReset),
            ],
        },
    ]);
}

const WORKSPACE_NON_INPUT_CONTEXT: &str = "Workspace && !Input";

fn workspace_key_bindings() -> Vec<KeyBinding> {
    vec![
        KeyBinding::new("cmd-q", Quit, None),
        KeyBinding::new("cmd-,", OpenPreferences, None),
        KeyBinding::new("cmd-t", OpenTabLauncher, None),
        KeyBinding::new("cmd-w", CloseActiveTab, None),
        KeyBinding::new("cmd-shift-]", NextTab, None),
        KeyBinding::new("cmd-shift-[", PrevTab, None),
        KeyBinding::new("cmd-1", SelectTab1, None),
        KeyBinding::new("cmd-2", SelectTab2, None),
        KeyBinding::new("cmd-3", SelectTab3, None),
        KeyBinding::new("cmd-4", SelectTab4, None),
        KeyBinding::new("cmd-5", SelectTab5, None),
        KeyBinding::new("cmd-6", SelectTab6, None),
        KeyBinding::new("cmd-7", SelectTab7, None),
        KeyBinding::new("cmd-8", SelectTab8, None),
        KeyBinding::new("cmd-9", SelectTab9, None),
        KeyBinding::new("cmd-b", ToggleSidebar, None),
        KeyBinding::new("cmd-k", FocusFilter, None),
        KeyBinding::new("cmd-f", FocusFilter, None),
        KeyBinding::new("cmd-r", RefreshBatch, None),
        KeyBinding::new("cmd-down", NextFile, Some(WORKSPACE_NON_INPUT_CONTEXT)),
        KeyBinding::new("cmd-up", PrevFile, Some(WORKSPACE_NON_INPUT_CONTEXT)),
        KeyBinding::new("down", NextFile, Some(WORKSPACE_NON_INPUT_CONTEXT)),
        KeyBinding::new("up", PrevFile, Some(WORKSPACE_NON_INPUT_CONTEXT)),
        KeyBinding::new("j", NextFile, Some(WORKSPACE_NON_INPUT_CONTEXT)),
        KeyBinding::new("k", PrevFile, Some(WORKSPACE_NON_INPUT_CONTEXT)),
        KeyBinding::new("]", NextHunk, Some(WORKSPACE_NON_INPUT_CONTEXT)),
        KeyBinding::new("[", PrevHunk, Some(WORKSPACE_NON_INPUT_CONTEXT)),
        KeyBinding::new("tab", NextScope, Some(WORKSPACE_NON_INPUT_CONTEXT)),
        KeyBinding::new("shift-tab", PrevScope, Some(WORKSPACE_NON_INPUT_CONTEXT)),
        KeyBinding::new("r", ToggleReviewed, Some(WORKSPACE_NON_INPUT_CONTEXT)),
        KeyBinding::new("a", StageSelectedFile, Some(WORKSPACE_NON_INPUT_CONTEXT)),
        KeyBinding::new("u", UnstageSelectedFile, Some(WORKSPACE_NON_INPUT_CONTEXT)),
        KeyBinding::new("s", ToggleSplitMode, Some(WORKSPACE_NON_INPUT_CONTEXT)),
        KeyBinding::new("e", ExpandContext, Some(WORKSPACE_NON_INPUT_CONTEXT)),
        KeyBinding::new("?", ToggleShortcuts, Some(WORKSPACE_NON_INPUT_CONTEXT)),
        KeyBinding::new("shift-/", ToggleShortcuts, Some(WORKSPACE_NON_INPUT_CONTEXT)),
        KeyBinding::new("cmd-shift-n", ToggleNotesPanel, None),
        KeyBinding::new("cmd-shift-c", CopyAiReview, None),
        KeyBinding::new("cmd-o", OpenInEditor, None),
        KeyBinding::new("cmd-=", FontSizeUp, None),
        KeyBinding::new("cmd-+", FontSizeUp, None),
        KeyBinding::new("cmd--", FontSizeDown, None),
        KeyBinding::new("cmd-0", FontSizeReset, None),
        KeyBinding::new("h", ScrollLeft, Some(WORKSPACE_NON_INPUT_CONTEXT)),
        KeyBinding::new("l", ScrollRight, Some(WORKSPACE_NON_INPUT_CONTEXT)),
        KeyBinding::new("left", ScrollLeft, Some(WORKSPACE_NON_INPUT_CONTEXT)),
        KeyBinding::new("right", ScrollRight, Some(WORKSPACE_NON_INPUT_CONTEXT)),
        KeyBinding::new("0", ScrollHorizReset, Some(WORKSPACE_NON_INPUT_CONTEXT)),
        KeyBinding::new("escape", CloseOverlay, Some("Workspace")),
    ]
}

fn bind_shortcuts(cx: &mut App) {
    cx.on_action(|_: &Quit, cx| cx.quit());
    cx.on_action(|_: &InstallCli, cx| cx.defer(cli_install::from_menu));
    cx.on_action(|_: &CloseWindow, cx| {
        if let Some(win) = cx.active_window() {
            let _ = win.update(cx, |_, window, _| window.remove_window());
        }
    });

    cx.bind_keys(workspace_key_bindings());

    let lang = state::AppStateStore::load().language;
    locale::set_language(lang);
    apply_app_menus(lang, cx);
}

fn main() {
    let raw_args: Vec<String> = std::env::args().skip(1).collect();
    if let Some((first, rest)) = raw_args.split_first() {
        let cli_slice: Option<&[String]> = if first == "--control-cli" {
            Some(rest)
        } else if matches!(
            first.as_str(),
            "group" | "tab" | "open" | "refresh" | "ping" | "help" | "--help" | "-h"
        ) {
            Some(&raw_args)
        } else {
            None
        };
        if let Some(cli_args) = cli_slice {
            if let Err(err) = control::run_cli(cli_args) {
                eprintln!("{err}");
                std::process::exit(1);
            }
            return;
        }
    }

    let (dump_mode, cli_hint, cli_paths) = parse_cli_args();
    if dump_mode {
        run_dump_mode(cli_hint.as_deref(), &cli_paths);
        return;
    }

    Application::new().with_assets(Assets).run(move |cx| {
        updates::set_update_termination_handler(|| true);
        gpui_component::init(cx);
        bind_shortcuts(cx);

        let bounds = Bounds::centered(None, size(px(1420.0), px(900.0)), cx);
        let result = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some(APP_NAME.into()),
                    appears_transparent: true,
                    traffic_light_position: Some(point(px(16.0), px(TITLEBAR_CENTER_Y - 7.0))),
                }),
                window_min_size: Some(size(px(760.0), px(520.0))),
                window_background: WindowBackgroundAppearance::Transparent,
                ..Default::default()
            },
            move |window, cx| {
                Theme::change(ThemeMode::Dark, Some(window), cx);
                let view =
                    cx.new(|cx| BatchDiffWorkspace::new(cli_hint.clone(), cli_paths.clone(), window, cx));
                view.update(cx, |ws, _cx| {
                    ws.focus.focus(window);
                });
                cx.new(|cx| Root::new(view, window, cx))
            },
        );

        if let Err(err) = result {
            eprintln!("Failed to open BatchDiff · ONES window: {err:#}");
            cx.quit();
        }
        cx.activate(true);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{KeyContext, Keymap, Keystroke};

    #[test]
    fn single_key_and_nav_shortcuts_do_not_match_inside_input() {
        let keymap = Keymap::new(workspace_key_bindings());
        let workspace_ctx = KeyContext::parse("Workspace").unwrap();
        let input_ctx = KeyContext::parse("Input").unwrap();

        let workspace_only = [workspace_ctx.clone()];
        let inside_input = [workspace_ctx, input_ctx];

        for key in [
            "j",
            "k",
            "]",
            "[",
            "tab",
            "shift-tab",
            "r",
            "a",
            "u",
            "s",
            "e",
            "?",
            "shift-/",
            "h",
            "l",
            "0",
            "left",
            "right",
            "up",
            "down",
            "cmd-down",
            "cmd-up",
        ] {
            let ks = Keystroke::parse(key).unwrap();
            let (ws_matches, _) = keymap.bindings_for_input(&[ks.clone()], &workspace_only);
            assert!(
                !ws_matches.is_empty(),
                "expected `{key}` to match in Workspace context"
            );

            let (input_matches, _) = keymap.bindings_for_input(&[ks], &inside_input);
            assert!(
                input_matches.is_empty(),
                "expected `{key}` NOT to match inside Input context, got {:?}",
                input_matches
                    .iter()
                    .map(|b| b.action().name())
                    .collect::<Vec<_>>()
            );
        }

        // Escape and global Cmd shortcuts remain available as fallbacks/app-level actions.
        for key in ["escape", "cmd-k", "cmd-f", "cmd-t", "cmd-,", "cmd-1", "cmd-9"] {
            let ks = Keystroke::parse(key).unwrap();
            let (input_matches, _) = keymap.bindings_for_input(&[ks], &inside_input);
            assert!(
                !input_matches.is_empty(),
                "expected `{key}` to remain bound inside Input context"
            );
        }
    }
}
