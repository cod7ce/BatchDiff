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
    FocusFilter, FontSizeDown, FontSizeReset, FontSizeUp, NextFile, NextHunk, NextTab,
    OpenInEditor, OpenPreferences, OpenTabLauncher, PrevFile, PrevHunk, PrevTab, Quit,
    RefreshBatch, ScrollHorizReset, ScrollLeft, ScrollRight, ToggleNotesPanel, ToggleReviewed,
    ToggleSidebar, ToggleSplitMode,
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
            "icons/notes.svg" => Ok(Some(Cow::Borrowed(include_bytes!(
                "../assets/icons/notes.svg"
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
    if let Some(root) = git::discovery::default_worktrees_root() {
        batches.extend(git::discovery::discover_batches_in_root(&root));
    }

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
                    let raw = git::diff::load_file_diff(f, model::DiffScope::Unstaged, 3);
                    let rendered = syntax::build_rendered_diff(
                        f.key.clone(),
                        model::DiffScope::Unstaged,
                        3,
                        raw,
                        true,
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
                MenuItem::action(m("Toggle AI Review Notes"), ToggleNotesPanel),
                MenuItem::separator(),
                MenuItem::action(m("Next File"), NextFile),
                MenuItem::action(m("Previous File"), PrevFile),
                MenuItem::action(m("Next Hunk"), NextHunk),
                MenuItem::action(m("Previous Hunk"), PrevHunk),
                MenuItem::action(m("Toggle Reviewed"), ToggleReviewed),
                MenuItem::separator(),
                MenuItem::action(m("Increase Font Size"), FontSizeUp),
                MenuItem::action(m("Decrease Font Size"), FontSizeDown),
                MenuItem::action(m("Reset Font Size"), FontSizeReset),
            ],
        },
    ]);
}

fn bind_shortcuts(cx: &mut App) {
    cx.on_action(|_: &Quit, cx| cx.quit());
    cx.on_action(|_: &CloseWindow, cx| {
        if let Some(win) = cx.active_window() {
            let _ = win.update(cx, |_, window, _| window.remove_window());
        }
    });

    cx.bind_keys([
        KeyBinding::new("cmd-q", Quit, None),
        KeyBinding::new("cmd-,", OpenPreferences, None),
        KeyBinding::new("cmd-t", OpenTabLauncher, None),
        KeyBinding::new("cmd-w", CloseActiveTab, None),
        KeyBinding::new("cmd-shift-]", NextTab, None),
        KeyBinding::new("cmd-shift-[", PrevTab, None),
        KeyBinding::new("cmd-b", ToggleSidebar, None),
        KeyBinding::new("cmd-k", FocusFilter, None),
        KeyBinding::new("cmd-f", FocusFilter, None),
        KeyBinding::new("cmd-r", RefreshBatch, None),
        KeyBinding::new("cmd-down", NextFile, Some("Workspace")),
        KeyBinding::new("cmd-up", PrevFile, Some("Workspace")),
        KeyBinding::new("j", NextFile, Some("Workspace")),
        KeyBinding::new("k", PrevFile, Some("Workspace")),
        KeyBinding::new("]", NextHunk, Some("Workspace")),
        KeyBinding::new("[", PrevHunk, Some("Workspace")),
        KeyBinding::new("r", ToggleReviewed, Some("Workspace")),
        KeyBinding::new("s", ToggleSplitMode, Some("Workspace")),
        KeyBinding::new("e", ExpandContext, Some("Workspace")),
        KeyBinding::new("cmd-shift-n", ToggleNotesPanel, None),
        KeyBinding::new("cmd-shift-c", CopyAiReview, None),
        KeyBinding::new("cmd-o", OpenInEditor, None),
        KeyBinding::new("cmd-=", FontSizeUp, None),
        KeyBinding::new("cmd-+", FontSizeUp, None),
        KeyBinding::new("cmd--", FontSizeDown, None),
        KeyBinding::new("cmd-0", FontSizeReset, None),
        KeyBinding::new("h", ScrollLeft, Some("Workspace")),
        KeyBinding::new("l", ScrollRight, Some("Workspace")),
        KeyBinding::new("left", ScrollLeft, Some("Workspace")),
        KeyBinding::new("right", ScrollRight, Some("Workspace")),
        KeyBinding::new("0", ScrollHorizReset, Some("Workspace")),
        KeyBinding::new("escape", CloseOverlay, Some("Workspace")),
    ]);

    let lang = state::AppStateStore::load().language;
    locale::set_language(lang);
    apply_app_menus(lang, cx);
}

fn main() {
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
