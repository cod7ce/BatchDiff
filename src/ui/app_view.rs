use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::process::Command;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::prelude::FluentBuilder;
use gpui::{
    App, AppContext, Bounds, ClipboardItem, Context, Entity, FocusHandle, Focusable,
    InteractiveElement, IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    ParentElement, Pixels, Point, Render, ScrollStrategy, SharedString, StatefulInteractiveElement,
    Styled, Subscription, Task, UniformListScrollHandle, Window, WindowAppearance, div, px, svg,
};
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::theme::{Theme as ComponentTheme, ThemeMode as ComponentThemeMode};
use gpui_component::tooltip::Tooltip;

use crate::git::diff::load_file_diff;
use crate::git::discovery::{
    RulePreviewResult, build_custom_batch, build_group_batch, discover_batches_from_rules,
    parse_exclude_list, preview_rule_matches, refresh_batch, shorten_home,
};
use crate::git::stage::{
    DiscardTargetFile, discard_files, discard_hunk_or_lines, stage_file, stage_hunk_or_lines,
    stage_paths, stage_repo, unstage_file, unstage_hunk_or_lines, unstage_paths, unstage_repo,
};
use crate::git::status::{fetch_repo, inspect_repo};
use crate::locale::{self, Language, is_zh, t};
use crate::model::{
    BatchOrigin, BranchRemoteInfo, ChangedFile, CommitEntry, CommittedViewMode, CustomGroup,
    DiffMode, DiffScope, ExternalEditor, FileKey, FileStatus, LineKind, RawHunk,
    RenderedFileDiff, ReviewComment, ScannedRepoCandidate, TabSpec, WorktreeBatch,
};
use crate::state::AppStateStore;
use crate::syntax::{WrappedDiffView, build_rendered_diff};
use crate::theme::{Palette, ThemePalette};
use crate::ui::{
    CheckForUpdates, CloseActiveTab, CloseOverlay, CopyAiReview, ExpandContext, FocusFilter,
    FontSizeDown, FontSizeReset, FontSizeUp, NextFile, NextHunk, NextScope, NextTab,
    OpenInEditor, OpenPreferences, OpenTabLauncher, PrevFile, PrevHunk, PrevScope, PrevTab,
    RefreshBatch, ScrollHorizReset,
    ScrollLeft, ScrollRight, SelectTab1, SelectTab2, SelectTab3, SelectTab4, SelectTab5,
    SelectTab6, SelectTab7, SelectTab8, SelectTab9, StageSelectedFile, ToggleIgnoreWhitespace,
    ToggleNotesPanel, ToggleReviewed, ToggleShortcuts, ToggleShowWhitespace, ToggleSidebar,
    ToggleSoftWrap, ToggleSplitMode, UnstageSelectedFile,
};
use crate::updates::Updater;
use crate::watcher::BatchWatcher;
use crate::workspace_theme::{ThemeMode, WorkspaceTheme};

#[derive(Debug, Clone)]
pub struct DiffContextMenuState {
    pub hunk_idx: usize,
    pub target_lines: Vec<usize>,
    pub pos: Point<Pixels>,
}

#[derive(Debug, Clone)]
pub enum DiscardConfirmAction {
    DiffHunk {
        repo_path: PathBuf,
        rel_path: String,
        hunk: RawHunk,
        selected_lines: Option<HashSet<usize>>,
    },
    Files {
        repo_path: PathBuf,
        files: Vec<DiscardTargetFile>,
        reset_staged: bool,
        single_untracked: bool,
    },
}

#[derive(Debug, Clone)]
pub struct DiscardConfirmDialog {
    pub title: String,
    pub subtitle: Option<String>,
    /// `(status_tag, rel_path, additions, deletions, is_untracked)`
    pub preview_files: Vec<(String, String, usize, usize, bool)>,
    pub untracked_count: usize,
    pub include_untracked: bool,
    pub action: DiscardConfirmAction,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LauncherTab {
    AutoMatch,
    CustomGroup,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PreferencesTab {
    Appearance,
    ExternalEditor,
    AutoMatch,
    Updates,
}

/// Flattened item inside the virtualized multi-repo sidebar tree.
#[derive(Debug, Clone)]
pub enum SidebarRow {
    RepoHeader {
        repo_name: String,
        repo_path: PathBuf,
        branch: String,
        remote: BranchRemoteInfo,
        file_count: usize,
        collapsed: bool,
        is_clean: bool,
        has_error: bool,
    },
    CommitHeader {
        repo_name: String,
        hash: String,
        short_hash: String,
        subject: String,
        file_count: usize,
        collapsed: bool,
    },
    DirHeader {
        repo_name: String,
        display_name: String,
        full_path: String,
        depth: usize,
        #[allow(dead_code)]
        file_count: usize,
        dot_status: FileStatus,
        collapsed: bool,
    },
    FileItem {
        file: ChangedFile,
        depth: usize,
    },
}

pub struct BatchDiffWorkspace {
    pub focus: FocusHandle,
    pub cli_batch_hint: Option<String>,
    pub cli_paths: Vec<PathBuf>,

    // Discovered batches (auto-iterations + loaded custom groups) & open tabs
    pub batches: Vec<WorktreeBatch>,
    pub open_tabs: Vec<TabSpec>,
    pub active_tab_idx: usize,
    pub active_batch_idx: Option<usize>,
    pub is_scanning: bool,
    pub fetching_repos: HashSet<PathBuf>,

    // View controls & filters
    pub diff_scope: DiffScope,
    pub committed_view_mode: CommittedViewMode,
    pub diff_mode: DiffMode,
    pub soft_wrap: bool,
    pub show_whitespace: bool,
    pub ignore_whitespace: bool,
    pub dirty_only: bool,
    pub unreviewed_only: bool,
    pub sidebar_collapsed: bool,
    pub sidebar_width: f32,
    pub dragging_sidebar: bool,
    pub font_size: f32,
    pub filter_query: String,
    pub closed_repos: HashSet<String>,
    pub closed_dirs: HashSet<(String, String)>,
    pub closed_commits: HashSet<(String, String)>,

    // Popovers / panels & Launcher / Preferences state
    pub show_launcher: bool,
    pub launcher_tab: LauncherTab,
    pub launcher_query: String,
    pub tab_context_menu: Option<(usize, Point<Pixels>)>,
    pub repo_context_menu: Option<(String, PathBuf, Point<Pixels>)>,
    pub dir_context_menu: Option<(String, String, Point<Pixels>)>,
    pub file_context_menu: Option<(ChangedFile, Point<Pixels>)>,
    pub diff_context_menu: Option<DiffContextMenuState>,
    pub discard_confirm: Option<DiscardConfirmDialog>,
    pub show_shortcuts_popover: bool,
    pub show_view_options_popover: bool,
    pub show_preferences: bool,
    pub preferences_tab: PreferencesTab,
    pub theme_mode: ThemeMode,
    pub workspace_theme: WorkspaceTheme,
    pub glass: bool,
    pub language: Language,
    pub last_rendered_dark: bool,
    pub last_applied_glass: bool,
    pub updater: Entity<Updater>,
    pub show_notes_panel: bool,
    pub editing_group_id: Option<String>,
    pub draft_selected_paths: Vec<PathBuf>,
    pub scanned_candidates: Vec<ScannedRepoCandidate>,
    pub is_scanning_dir: bool,

    // Flattened visible files & sidebar rows
    pub total_matching_files: usize,
    pub visible_files: Vec<ChangedFile>,
    pub sidebar_rows: Vec<SidebarRow>,
    pub selected_key: Option<FileKey>,
    pub selected_commit_hash: Option<String>,

    // Active file diff & cache
    pub current_diff: Option<Arc<RenderedFileDiff>>,
    pub wrapped_cache: Option<((usize, DiffMode, usize), Arc<WrappedDiffView>)>,
    pub diff_loading: bool,
    pub context_lines: usize,
    pub diff_cache:
        HashMap<(FileKey, DiffScope, Option<String>, usize, bool, bool), Arc<RenderedFileDiff>>,
    pub active_hunk_cursor: usize,
    pub hunk_focus_active: bool,
    pub selected_line_no: Option<usize>,
    pub selected_diff_lines: HashSet<(usize, usize)>,
    pub diff_selection_anchor: Option<(usize, usize)>,
    pub horiz_offset: f32,

    // Scroll handles & minimap / horizontal scrollbar interaction
    pub sidebar_scroll: UniformListScrollHandle,
    pub diff_scroll: UniformListScrollHandle,
    pub minimap_bounds: Rc<Cell<Bounds<Pixels>>>,
    pub dragging_minimap: bool,
    pub hscroll_bounds: Rc<Cell<Bounds<Pixels>>>,
    pub dragging_hscroll: bool,

    // Inputs & subscriptions
    pub filter_input: Entity<InputState>,
    pub note_input: Entity<InputState>,
    pub launcher_search_input: Entity<InputState>,
    pub group_name_input: Entity<InputState>,
    pub group_dir_input: Entity<InputState>,
    pub rule_name_input: Entity<InputState>,
    pub rule_template_input: Entity<InputState>,
    pub rule_exclude_input: Entity<InputState>,
    pub rule_prefix_input: Entity<InputState>,
    pub custom_editor_input: Entity<InputState>,
    pub editing_rule_id: Option<String>,
    pub rule_preview: RulePreviewResult,
    pub rule_hit_counts: HashMap<String, (usize, usize)>,
    pub _subscriptions: Vec<Subscription>,

    // Persistence, watcher, toast & async tasks
    pub store: AppStateStore,
    pub watcher: Option<BatchWatcher>,
    pub last_focus_refresh: Instant,
    pub toast_message: Option<(String, Instant)>,
    pub _scan_task: Option<Task<()>>,
    pub _fetch_tasks: HashMap<PathBuf, Task<()>>,
    pub _dir_scan_task: Option<Task<()>>,
    pub _diff_task: Option<Task<()>>,
    pub _watch_task: Option<Task<()>>,
    pub _control_endpoint: Option<crate::control::Endpoint>,
    pub _control_task: Option<Task<()>>,
}

impl Focusable for BatchDiffWorkspace {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl BatchDiffWorkspace {
    pub fn new(
        cli_batch_hint: Option<String>,
        cli_paths: Vec<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let store = AppStateStore::load();
        let initial_language = store.language;
        locale::set_language(initial_language);
        let focus = cx.focus_handle();

        let filter_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(t("Filter repo or file…"))
                .clean_on_escape()
        });
        let note_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(t("Add review note for AI (e.g. missing nil check)…"))
        });
        let launcher_search_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(t("Search iteration name or repo…"))
                .clean_on_escape()
        });
        let group_name_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(t("e.g. ONES Core Backend / P5056 Deliverables"))
        });
        let group_dir_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder(t("~/Workspace or any folder path…"))
        });
        let rule_name_input =
            cx.new(|cx| InputState::new(window, cx).placeholder(t("e.g. T3 Worktrees")));
        let rule_template_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("~/.t3/worktrees/{repo}/{iteration}")
        });
        let rule_exclude_input =
            cx.new(|cx| InputState::new(window, cx).placeholder(t("e.g. main, archive, temp*")));
        let rule_prefix_input =
            cx.new(|cx| InputState::new(window, cx).placeholder(t("e.g. Work ·")));
        let initial_custom_editor = store.custom_editor_command.clone();
        let custom_editor_input = cx.new(|cx| {
            let mut state = InputState::new(window, cx)
                .placeholder(t("e.g. Cursor, code, /Applications/MyEditor.app"));
            if !initial_custom_editor.is_empty() {
                state.set_value(initial_custom_editor, window, cx);
            }
            state
        });

        let sub_filter = cx.subscribe_in(
            &filter_input,
            window,
            |this, state, event: &InputEvent, _window, cx| match event {
                InputEvent::Change => {
                    this.filter_query = state.read(cx).value().to_string();
                    this.rebuild_sidebar_rows(cx);
                    cx.notify();
                }
                InputEvent::PressEnter { .. } => {
                    this.focus.focus(_window);
                    cx.notify();
                }
                _ => {}
            },
        );

        let sub_note = cx.subscribe_in(
            &note_input,
            window,
            |this, _state, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    this.submit_review_note(window, cx);
                }
            },
        );

        let sub_launcher_search = cx.subscribe_in(
            &launcher_search_input,
            window,
            |this, state, event: &InputEvent, _window, cx| {
                if matches!(event, InputEvent::Change) {
                    this.launcher_query = state.read(cx).value().to_string();
                    cx.notify();
                }
            },
        );

        let sub_group_dir = cx.subscribe_in(
            &group_dir_input,
            window,
            |this, _state, event: &InputEvent, _window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    this.scan_group_dir_input(cx);
                }
            },
        );

        let sub_rule_tpl = cx.subscribe_in(
            &rule_template_input,
            window,
            |this, _state, event: &InputEvent, _window, cx| {
                if matches!(event, InputEvent::Change) {
                    this.refresh_rule_editor_preview(cx);
                }
            },
        );
        let sub_rule_excl = cx.subscribe_in(
            &rule_exclude_input,
            window,
            |this, _state, event: &InputEvent, _window, cx| {
                if matches!(event, InputEvent::Change) {
                    this.refresh_rule_editor_preview(cx);
                }
            },
        );
        let sub_rule_prefix = cx.subscribe_in(
            &rule_prefix_input,
            window,
            |this, _state, event: &InputEvent, _window, cx| {
                if matches!(event, InputEvent::Change) {
                    this.refresh_rule_editor_preview(cx);
                }
            },
        );
        let sub_custom_editor = cx.subscribe_in(
            &custom_editor_input,
            window,
            |this, state, event: &InputEvent, _window, cx| {
                if matches!(event, InputEvent::Change) {
                    this.store.custom_editor_command = state.read(cx).value().to_string();
                    this.store.save();
                    cx.notify();
                }
            },
        );

        let initial_open_tabs = store.open_tabs.clone();
        let initial_active_tab = store.active_tab_idx;
        let initial_theme_mode = store.theme_mode;
        let initial_workspace_theme = store.workspace_theme;
        let initial_glass_pref = store.glass;
        let system_is_dark = !matches!(
            window.appearance(),
            WindowAppearance::Light | WindowAppearance::VibrantLight
        );
        let initial_palette = ThemePalette::from_appearance(
            initial_theme_mode,
            initial_workspace_theme,
            system_is_dark,
            initial_glass_pref,
        );
        Palette::set_current(initial_palette);
        crate::window_style::apply_material(window, initial_palette.glass);
        crate::window_style::apply_app_icon(initial_palette.dark);
        Self::sync_component_theme(initial_palette, window, cx);

        let sub_activation = cx.observe_window_activation(window, |this, window, cx| {
            if !window.is_window_active() {
                return;
            }
            if this.is_scanning || !this.fetching_repos.is_empty() {
                return;
            }
            if this.last_focus_refresh.elapsed() < Duration::from_millis(800) {
                return;
            }
            this.last_focus_refresh = Instant::now();
            this.trigger_refresh_active_batch(true, cx);
        });

        let updater = cx.new(|cx| Updater::new(true, cx));
        let sub_updater = cx.observe(&updater, |_, _, cx| cx.notify());

        let mut ws = Self {
            focus,
            cli_batch_hint,
            cli_paths,
            batches: Vec::new(),
            open_tabs: initial_open_tabs,
            active_tab_idx: initial_active_tab,
            active_batch_idx: None,
            is_scanning: true,
            fetching_repos: HashSet::new(),
            diff_scope: store.diff_scope,
            committed_view_mode: store.committed_view_mode,
            diff_mode: store.diff_mode,
            soft_wrap: store.soft_wrap,
            show_whitespace: store.show_whitespace,
            ignore_whitespace: store.ignore_whitespace,
            dirty_only: store.dirty_only,
            unreviewed_only: false,
            sidebar_collapsed: false,
            sidebar_width: store.sidebar_width.clamp(190.0, 440.0),
            dragging_sidebar: false,
            font_size: 12.0,
            filter_query: String::new(),
            closed_repos: HashSet::new(),
            closed_dirs: HashSet::new(),
            closed_commits: HashSet::new(),
            show_launcher: false,
            launcher_tab: LauncherTab::AutoMatch,
            launcher_query: String::new(),
            tab_context_menu: None,
            repo_context_menu: None,
            dir_context_menu: None,
            file_context_menu: None,
            diff_context_menu: None,
            discard_confirm: None,
            show_shortcuts_popover: false,
            show_view_options_popover: false,
            show_preferences: false,
            preferences_tab: PreferencesTab::Appearance,
            theme_mode: initial_theme_mode,
            workspace_theme: initial_workspace_theme,
            glass: initial_glass_pref,
            language: initial_language,
            last_rendered_dark: initial_palette.dark,
            last_applied_glass: initial_palette.glass,
            updater,
            show_notes_panel: false,
            editing_group_id: None,
            draft_selected_paths: Vec::new(),
            scanned_candidates: Vec::new(),
            is_scanning_dir: false,
            total_matching_files: 0,
            visible_files: Vec::new(),
            sidebar_rows: Vec::new(),
            selected_key: None,
            selected_commit_hash: None,
            current_diff: None,
            wrapped_cache: None,
            diff_loading: false,
            context_lines: 3,
            diff_cache: HashMap::new(),
            active_hunk_cursor: 0,
            hunk_focus_active: false,
            selected_line_no: None,
            selected_diff_lines: HashSet::new(),
            diff_selection_anchor: None,
            horiz_offset: 0.0,
            sidebar_scroll: UniformListScrollHandle::new(),
            diff_scroll: UniformListScrollHandle::new(),
            minimap_bounds: Rc::new(Cell::new(Bounds::default())),
            dragging_minimap: false,
            hscroll_bounds: Rc::new(Cell::new(Bounds::default())),
            dragging_hscroll: false,
            filter_input,
            note_input,
            launcher_search_input,
            group_name_input,
            group_dir_input,
            rule_name_input,
            rule_template_input,
            rule_exclude_input,
            rule_prefix_input,
            custom_editor_input,
            editing_rule_id: None,
            rule_preview: RulePreviewResult::default(),
            rule_hit_counts: HashMap::new(),
            _subscriptions: vec![
                sub_filter,
                sub_note,
                sub_launcher_search,
                sub_group_dir,
                sub_rule_tpl,
                sub_rule_excl,
                sub_rule_prefix,
                sub_custom_editor,
                sub_updater,
                sub_activation,
            ],
            store,
            watcher: None,
            last_focus_refresh: Instant::now(),
            toast_message: None,
            _scan_task: None,
            _fetch_tasks: HashMap::new(),
            _dir_scan_task: None,
            _diff_task: None,
            _watch_task: None,
            _control_endpoint: crate::control::Endpoint::start(),
            _control_task: None,
        };

        ws.start_initial_scan(cx);
        ws.start_watcher_poll_loop(cx);
        ws.start_control_poll_loop(cx);
        ws
    }

    pub fn resolved_is_dark(&self, window: &Window) -> bool {
        let system_is_dark = !matches!(
            window.appearance(),
            WindowAppearance::Light | WindowAppearance::VibrantLight
        );
        self.theme_mode.is_dark(system_is_dark)
    }

    pub fn set_theme_mode(
        &mut self,
        mode: ThemeMode,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.theme_mode == mode {
            return;
        }
        self.theme_mode = mode;
        self.store.theme_mode = mode;
        self.store.save();
        self.apply_theme_change(window, cx);
    }

    pub fn set_workspace_theme(
        &mut self,
        theme: WorkspaceTheme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.workspace_theme == theme {
            return;
        }
        self.workspace_theme = theme;
        self.store.workspace_theme = theme;
        self.store.save();
        self.apply_theme_change(window, cx);
    }

    pub fn toggle_glass(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.glass = !self.glass;
        self.store.glass = self.glass;
        self.store.save();
        self.apply_theme_change(window, cx);
    }

    pub fn set_language(
        &mut self,
        language: Language,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.language == language {
            return;
        }
        self.language = language;
        self.store.language = language;
        self.store.save();
        locale::set_language(language);
        crate::apply_app_menus(language, cx);

        self.filter_input.update(cx, |state, cx| {
            state.set_placeholder(t("Filter repo or file…"), window, cx);
        });
        self.note_input.update(cx, |state, cx| {
            state.set_placeholder(
                t("Add review note for AI (e.g. missing nil check)…"),
                window,
                cx,
            );
        });
        self.launcher_search_input.update(cx, |state, cx| {
            state.set_placeholder(t("Search iteration name or repo…"), window, cx);
        });
        self.group_name_input.update(cx, |state, cx| {
            state.set_placeholder(
                t("e.g. ONES Core Backend / P5056 Deliverables"),
                window,
                cx,
            );
        });
        self.group_dir_input.update(cx, |state, cx| {
            state.set_placeholder(t("~/Workspace or any folder path…"), window, cx);
        });
        self.rule_name_input.update(cx, |state, cx| {
            state.set_placeholder(t("e.g. T3 Worktrees"), window, cx);
        });
        self.rule_exclude_input.update(cx, |state, cx| {
            state.set_placeholder(t("e.g. main, archive, temp*"), window, cx);
        });
        self.rule_prefix_input.update(cx, |state, cx| {
            state.set_placeholder(t("e.g. Work ·"), window, cx);
        });
        cx.notify();
    }

    fn sync_component_theme(
        palette: ThemePalette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        ComponentTheme::change(
            if palette.dark {
                ComponentThemeMode::Dark
            } else {
                ComponentThemeMode::Light
            },
            Some(window),
            cx,
        );
        let theme = ComponentTheme::global_mut(cx);
        // Critical: gpui-component Root paints `theme.colors.background` over the whole window.
        // Make it transparent in glass mode so the 60pt macOS backdrop blur actually shows through!
        theme.colors.background = if palette.glass {
            gpui::transparent_black()
        } else {
            palette.window_bg
        };
        theme.colors.foreground = palette.text_body;
        theme.colors.caret = palette.accent;
        theme.colors.selection = palette.accent_soft_bg;
        theme.colors.muted_foreground = palette.text_dim;
    }

    fn apply_theme_change(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let system_is_dark = !matches!(
            window.appearance(),
            WindowAppearance::Light | WindowAppearance::VibrantLight
        );
        let palette = ThemePalette::from_appearance(
            self.theme_mode,
            self.workspace_theme,
            system_is_dark,
            self.glass,
        );
        Palette::set_current(palette);
        if palette.glass != self.last_applied_glass {
            self.last_applied_glass = palette.glass;
            crate::window_style::apply_material(window, palette.glass);
        }
        Self::sync_component_theme(palette, window, cx);
        if palette.dark != self.last_rendered_dark {
            self.last_rendered_dark = palette.dark;
            crate::window_style::apply_app_icon(palette.dark);
            self.diff_cache.clear();
            self.load_selected_diff(cx);
        }
        cx.notify();
    }

    pub fn active_batch(&self) -> Option<&WorktreeBatch> {
        self.active_batch_idx.and_then(|i| self.batches.get(i))
    }

    pub fn selected_file(&self) -> Option<&ChangedFile> {
        let key = self.selected_key.as_ref()?;
        self.visible_files
            .iter()
            .find(|f| &f.key == key && f.commit_hash == self.selected_commit_hash)
            .or_else(|| self.visible_files.iter().find(|f| &f.key == key))
            .or_else(|| {
                self.active_batch().and_then(|b| {
                    b.repos
                        .iter()
                        .flat_map(|r| r.files.iter())
                        .find(|f| &f.key == key)
                })
            })
    }

    pub fn selected_commit_entry(&self) -> Option<&CommitEntry> {
        let sha = self.selected_commit_hash.as_deref()?;
        let key = self.selected_key.as_ref()?;
        self.active_batch().and_then(|b| {
            b.repos
                .iter()
                .find(|r| r.repo_name == key.repo_name)
                .and_then(|r| r.commits.iter().find(|c| c.hash == sha))
        })
    }

    pub fn selected_file_index(&self) -> Option<usize> {
        let key = self.selected_key.as_ref()?;
        self.visible_files
            .iter()
            .position(|f| &f.key == key && f.commit_hash == self.selected_commit_hash)
            .or_else(|| self.visible_files.iter().position(|f| &f.key == key))
    }

    pub fn set_toast(&mut self, msg: impl Into<String>, cx: &mut Context<Self>) {
        self.toast_message = Some((msg.into(), Instant::now()));
        cx.notify();
    }

    pub fn active_toast(&self) -> Option<&str> {
        self.toast_message.as_ref().and_then(|(msg, ts)| {
            if ts.elapsed() < Duration::from_secs(3) {
                Some(msg.as_str())
            } else {
                None
            }
        })
    }

    /// Background full discovery of `~/.t3/worktrees` + saved custom groups + CLI custom paths.
    pub fn start_initial_scan(&mut self, cx: &mut Context<Self>) {
        self.is_scanning = true;
        let cli_paths = self.cli_paths.clone();
        let cli_hint = self.cli_batch_hint.clone();
        let saved_groups = self.store.custom_groups.clone();
        let saved_rules = self.store.auto_match_rules.clone();

        let task = cx.spawn(async move |this, cx| {
            let discovered = cx
                .background_executor()
                .spawn(async move {
                    let mut batches = Vec::new();
                    if !cli_paths.is_empty()
                        && let Some(custom) = build_custom_batch(&cli_paths)
                    {
                        batches.push(custom);
                    }
                    batches.extend(discover_batches_from_rules(&saved_rules));
                    for group in &saved_groups {
                        batches.push(build_group_batch(group));
                    }
                    batches
                })
                .await;

            let _ = this.update(cx, |this, cx| {
                this.is_scanning = false;
                this.batches = discovered;

                // Keep only persisted tabs that still resolve to a valid batch
                let batches_ref = &this.batches;
                this.open_tabs
                    .retain(|spec| Self::find_batch_idx(batches_ref, spec).is_some());

                // Handle CLI overrides
                if !this.cli_paths.is_empty()
                    && this.resolve_tab_batch_idx(&TabSpec::CliCustom).is_some()
                {
                    this.open_or_focus_tab(TabSpec::CliCustom, cx);
                    return;
                }
                if let Some(hint) = cli_hint.as_deref() {
                    let h = hint.to_lowercase();
                    if let Some(b) = this.batches.iter().find(|b| {
                        matches!(b.origin, BatchOrigin::AutoIteration)
                            && (b.id == h || b.display_name.to_lowercase().contains(&h))
                    }) {
                        let spec = TabSpec::AutoBatch {
                            batch_id: b.id.clone(),
                        };
                        this.open_or_focus_tab(spec, cx);
                        return;
                    }
                }

                // If no saved tabs exist yet, open the top active batch automatically
                if this.open_tabs.is_empty()
                    && let Some(first) = this.batches.first()
                {
                    let spec = match &first.origin {
                        BatchOrigin::AutoIteration => TabSpec::AutoBatch {
                            batch_id: first.id.clone(),
                        },
                        BatchOrigin::CustomGroup { group_id } => TabSpec::CustomGroup {
                            group_id: group_id.clone(),
                        },
                        BatchOrigin::CliPaths => TabSpec::CliCustom,
                    };
                    this.open_tabs.push(spec);
                    this.active_tab_idx = 0;
                }

                if this.open_tabs.is_empty() {
                    this.select_batch(None, cx);
                } else {
                    let idx = this.active_tab_idx.min(this.open_tabs.len() - 1);
                    this.activate_tab(idx, cx);
                }
            });
        });

        self._scan_task = Some(task);
    }

    pub fn find_batch_idx(batches: &[WorktreeBatch], spec: &TabSpec) -> Option<usize> {
        match spec {
            TabSpec::AutoBatch { batch_id } => batches.iter().position(|b| {
                matches!(b.origin, BatchOrigin::AutoIteration) && &b.id == batch_id
            }),
            TabSpec::CustomGroup { group_id } => batches.iter().position(|b| {
                matches!(&b.origin, BatchOrigin::CustomGroup { group_id: gid } if gid == group_id)
            }),
            TabSpec::CliCustom => batches
                .iter()
                .position(|b| matches!(b.origin, BatchOrigin::CliPaths)),
        }
    }

    pub fn resolve_tab_batch_idx(&self, spec: &TabSpec) -> Option<usize> {
        Self::find_batch_idx(&self.batches, spec)
    }

    pub fn persist_tabs(&mut self) {
        self.store.open_tabs = self.open_tabs.clone();
        self.store.active_tab_idx = self.active_tab_idx;
        self.store.save();
    }

    pub fn open_or_focus_tab(&mut self, spec: TabSpec, cx: &mut Context<Self>) {
        if let Some(pos) = self.open_tabs.iter().position(|t| t == &spec) {
            self.activate_tab(pos, cx);
        } else {
            self.open_tabs.push(spec);
            let idx = self.open_tabs.len() - 1;
            self.activate_tab(idx, cx);
        }
    }

    pub fn activate_tab(&mut self, tab_idx: usize, cx: &mut Context<Self>) {
        if tab_idx >= self.open_tabs.len() {
            return;
        }
        self.active_tab_idx = tab_idx;
        let batch_idx = self.resolve_tab_batch_idx(&self.open_tabs[tab_idx]);
        self.persist_tabs();
        self.select_batch(batch_idx, cx);
    }

    pub fn close_tab(&mut self, tab_idx: usize, cx: &mut Context<Self>) {
        if tab_idx >= self.open_tabs.len() {
            return;
        }
        self.open_tabs.remove(tab_idx);
        if self.open_tabs.is_empty() {
            self.active_tab_idx = 0;
            self.persist_tabs();
            self.select_batch(None, cx);
            return;
        }
        let next_idx = if self.active_tab_idx >= self.open_tabs.len() {
            self.open_tabs.len() - 1
        } else if tab_idx < self.active_tab_idx {
            self.active_tab_idx.saturating_sub(1)
        } else {
            self.active_tab_idx
        };
        self.activate_tab(next_idx, cx);
    }

    pub fn load_and_open_custom_group(&mut self, group: CustomGroup, cx: &mut Context<Self>) {
        let group_id = group.id.clone();
        let group_name = group.name.clone();
        self.is_scanning = true;
        cx.notify();

        let task = cx.spawn(async move |this, cx| {
            let batch = cx
                .background_executor()
                .spawn(async move { build_group_batch(&group) })
                .await;

            let _ = this.update(cx, |this, cx| {
                this.is_scanning = false;
                if let Some(pos) = this.batches.iter().position(|b| {
                    matches!(&b.origin, BatchOrigin::CustomGroup { group_id: gid } if gid == &group_id)
                }) {
                    this.batches[pos] = batch;
                } else {
                    this.batches.push(batch);
                }
                this.open_or_focus_tab(TabSpec::CustomGroup { group_id }, cx);
                this.set_toast(
                    if is_zh() {
                        format!("已打开分组「{group_name}」")
                    } else {
                        format!("Opened group \"{group_name}\"")
                    },
                    cx,
                );
            });
        });

        self._scan_task = Some(task);
    }

    pub fn delete_custom_group(&mut self, group_id: &str, cx: &mut Context<Self>) {
        self.store.delete_custom_group(group_id);
        self.batches.retain(|b| {
            !matches!(&b.origin, BatchOrigin::CustomGroup { group_id: gid } if gid == group_id)
        });
        let was_open = self.open_tabs.iter().position(
            |t| matches!(t, TabSpec::CustomGroup { group_id: gid } if gid == group_id),
        );
        if let Some(pos) = was_open {
            self.close_tab(pos, cx);
        }
        if self.editing_group_id.as_deref() == Some(group_id) {
            self.editing_group_id = None;
            self.draft_selected_paths.clear();
        }
        self.set_toast(t("Deleted custom group"), cx);
    }

    pub fn select_batch(&mut self, idx: Option<usize>, cx: &mut Context<Self>) {
        self.active_batch_idx = idx;
        self.diff_cache.clear();
        self.current_diff = None;
        self.selected_key = None;
        self.selected_commit_hash = None;
        self.context_lines = 3;
        self.selected_line_no = None;
        self.closed_dirs.clear();
        self.closed_commits.clear();

        if let Some((batch_id, paths)) = self.active_batch().map(|b| {
            (
                b.id.clone(),
                b.repos.iter().map(|r| r.path.clone()).collect::<Vec<_>>(),
            )
        }) {
            self.store.last_batch_id = Some(batch_id);
            self.store.save();
            self.watcher = BatchWatcher::watch_paths(&paths).ok();
        } else {
            self.watcher = None;
        }

        self.rebuild_sidebar_rows(cx);
        if let Some(first) = self.visible_files.first().cloned() {
            self.select_file_with_commit(first.key, first.commit_hash, false, cx);
        }
        cx.notify();
    }

    /// Re-inspect all repos in the currently active batch without losing selection.
    pub fn trigger_refresh_active_batch(&mut self, silent: bool, cx: &mut Context<Self>) {
        let Some(idx) = self.active_batch_idx else {
            self.start_initial_scan(cx);
            return;
        };
        let Some(batch_snapshot) = self.batches.get(idx).cloned() else {
            return;
        };
        if !silent {
            self.is_scanning = true;
            cx.notify();
        }

        let task = cx.spawn(async move |this, cx| {
            let refreshed = cx
                .background_executor()
                .spawn(async move { refresh_batch(&batch_snapshot) })
                .await;

            let _ = this.update(cx, |this, cx| {
                this.is_scanning = false;
                if let Some(slot) = this.batches.get_mut(idx) {
                    *slot = refreshed;
                }
                this.diff_cache.clear();
                let prev_key = this.selected_key.clone();
                this.rebuild_sidebar_rows(cx);

                if let Some(key) = prev_key
                    && this.visible_files.iter().any(|f| f.key == key)
                {
                    this.load_selected_diff(cx);
                } else if let Some(first) = this.visible_files.first().cloned() {
                    this.select_file(first.key, false, cx);
                } else {
                    this.selected_key = None;
                    this.current_diff = None;
                }

                if !silent {
                    this.set_toast(t("Refreshed batch worktrees"), cx);
                } else {
                    cx.notify();
                }
            });
        });

        self._scan_task = Some(task);
    }

    pub fn set_external_editor(
        &mut self,
        editor: ExternalEditor,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.store.external_editor = editor;
        self.store.save();
        if editor == ExternalEditor::Custom {
            self.custom_editor_input
                .read(cx)
                .focus_handle(cx)
                .focus(window);
        }
        cx.notify();
    }

    pub fn open_external_editor_preferences(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.repo_context_menu = None;
        self.tab_context_menu = None;
        self.show_launcher = false;
        self.show_preferences = true;
        self.preferences_tab = PreferencesTab::ExternalEditor;
        let saved = self.store.custom_editor_command.clone();
        self.custom_editor_input.update(cx, |input, cx| {
            if input.value().as_str() != saved {
                input.set_value(saved, window, cx);
            }
        });
        cx.notify();
    }

    /// Run read-only `git fetch --no-tags --quiet` for a single repository and refresh its status.
    pub fn trigger_fetch_repo(
        &mut self,
        repo_name: String,
        repo_path: PathBuf,
        cx: &mut Context<Self>,
    ) {
        if self.fetching_repos.contains(&repo_path) {
            return;
        }
        let worktree_name = self
            .active_batch()
            .and_then(|b| {
                b.repos
                    .iter()
                    .find(|r| r.path == repo_path)
                    .map(|r| r.worktree_name.clone())
            })
            .unwrap_or_else(|| repo_name.clone());

        self.fetching_repos.insert(repo_path.clone());
        cx.notify();

        let path_key = repo_path.clone();
        let name_for_bg = repo_name.clone();
        let path_for_bg = repo_path.clone();

        let task = cx.spawn(async move |this, cx| {
            let outcome = cx
                .background_executor()
                .spawn(async move {
                    let fetch_res = fetch_repo(&path_for_bg);
                    let updated_repo = inspect_repo(name_for_bg, worktree_name, path_for_bg);
                    (fetch_res, updated_repo)
                })
                .await;

            let _ = this.update(cx, |this, cx| {
                this.fetching_repos.remove(&path_key);
                this._fetch_tasks.remove(&path_key);
                let (fetch_res, updated_repo) = outcome;

                for batch in &mut this.batches {
                    if let Some(slot) = batch.repos.iter_mut().find(|r| r.path == path_key) {
                        *slot = updated_repo.clone();
                    }
                }
                this.diff_cache
                    .retain(|(k, ..), _| k.repo_name != repo_name);
                let prev_key = this.selected_key.clone();
                this.rebuild_sidebar_rows(cx);

                if let Some(key) = prev_key
                    && this.visible_files.iter().any(|f| f.key == key)
                {
                    if key.repo_name == repo_name {
                        this.load_selected_diff(cx);
                    }
                } else if let Some(first) = this.visible_files.first().cloned() {
                    this.select_file(first.key, false, cx);
                }

                match fetch_res {
                    Ok(()) => {
                        let msg = if is_zh() {
                            format!("已拉取 {repo_name} 远端状态")
                        } else {
                            format!("Fetched remote status for {repo_name}")
                        };
                        this.set_toast(msg, cx);
                    }
                    Err(err) => {
                        let msg = if is_zh() {
                            format!("{repo_name} 拉取失败：{err}")
                        } else {
                            format!("Fetch failed for {repo_name}: {err}")
                        };
                        this.set_toast(msg, cx);
                    }
                }
            });
        });

        self._fetch_tasks.insert(repo_path, task);
    }

    fn start_watcher_poll_loop(&mut self, cx: &mut Context<Self>) {
        let task = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(450))
                    .await;

                let should_refresh = this
                    .update(cx, |this, cx| {
                        // Also expire old toast smoothly
                        if let Some((_, ts)) = &this.toast_message
                            && ts.elapsed() >= Duration::from_secs(3)
                        {
                            this.toast_message = None;
                            cx.notify();
                        }
                        if this.is_scanning {
                            return false;
                        }
                        this.watcher
                            .as_ref()
                            .map(|w| w.poll_changed())
                            .unwrap_or(false)
                    })
                    .unwrap_or(false);

                if should_refresh {
                    let _ = this.update(cx, |this, cx| {
                        this.trigger_refresh_active_batch(true, cx);
                    });
                }
            }
        });
        self._watch_task = Some(task);
    }

    pub fn rebuild_sidebar_rows(&mut self, _cx: &mut Context<Self>) {
        self.visible_files.clear();
        self.sidebar_rows.clear();
        self.total_matching_files = 0;

        let Some(batch_idx) = self.active_batch_idx else {
            return;
        };
        let Some(batch) = self.batches.get(batch_idx) else {
            return;
        };
        let batch_id = batch.id.clone();
        let query = self.filter_query.trim().to_lowercase();

        let show_commits_tree = self.diff_scope == DiffScope::Committed
            && self.committed_view_mode == CommittedViewMode::Commits;

        for repo in &batch.repos {
            if show_commits_tree {
                let mut filtered_commits: Vec<(&CommitEntry, Vec<ChangedFile>)> = Vec::new();
                for commit in &repo.commits {
                    let commit_meta_matches = !query.is_empty()
                        && (commit.short_hash.to_lowercase().contains(&query)
                            || commit.subject.to_lowercase().contains(&query)
                            || repo.repo_name.to_lowercase().contains(&query));
                    let c_files: Vec<ChangedFile> = commit
                        .files
                        .iter()
                        .filter(|f| {
                            if self.unreviewed_only && self.store.is_reviewed(&batch_id, &f.key) {
                                return false;
                            }
                            if !query.is_empty() && !commit_meta_matches {
                                let hay =
                                    format!("{}/{}", repo.repo_name, f.key.rel_path).to_lowercase();
                                return hay.contains(&query);
                            }
                            true
                        })
                        .cloned()
                        .collect();
                    if !c_files.is_empty() {
                        filtered_commits.push((commit, c_files));
                    }
                }

                let repo_file_count = repo.files_in_scope(DiffScope::Committed);
                let is_clean = filtered_commits.is_empty();
                if is_clean && (!query.is_empty() || self.unreviewed_only || self.dirty_only) {
                    continue;
                }

                self.total_matching_files += repo_file_count;
                let collapsed = self.closed_repos.contains(&repo.repo_name);

                self.sidebar_rows.push(SidebarRow::RepoHeader {
                    repo_name: repo.repo_name.clone(),
                    repo_path: repo.path.clone(),
                    branch: repo.branch.clone(),
                    remote: repo.remote.clone(),
                    file_count: repo_file_count,
                    collapsed,
                    is_clean,
                    has_error: repo.error.is_some(),
                });

                if collapsed {
                    continue;
                }

                for (commit, c_files) in filtered_commits {
                    let commit_collapsed = self
                        .closed_commits
                        .contains(&(repo.repo_name.clone(), commit.hash.clone()));
                    self.sidebar_rows.push(SidebarRow::CommitHeader {
                        repo_name: repo.repo_name.clone(),
                        hash: commit.hash.clone(),
                        short_hash: commit.short_hash.clone(),
                        subject: commit.subject.clone(),
                        file_count: c_files.len(),
                        collapsed: commit_collapsed,
                    });
                    if commit_collapsed {
                        continue;
                    }
                    for file in c_files {
                        self.visible_files.push(file.clone());
                        self.sidebar_rows.push(SidebarRow::FileItem { file, depth: 1 });
                    }
                }
                continue;
            }

            let matching_files: Vec<ChangedFile> = repo
                .files
                .iter()
                .filter(|f| f.matches_scope(self.diff_scope))
                .filter(|f| {
                    if self.unreviewed_only && self.store.is_reviewed(&batch_id, &f.key) {
                        return false;
                    }
                    if !query.is_empty() {
                        let hay = format!("{}/{}", repo.repo_name, f.key.rel_path).to_lowercase();
                        return hay.contains(&query);
                    }
                    true
                })
                .cloned()
                .collect();

            let is_clean = matching_files.is_empty();
            let has_remote_diff = repo.remote.has_diff();
            if is_clean
                && (!query.is_empty()
                    || self.unreviewed_only
                    || (self.dirty_only && !has_remote_diff))
            {
                continue;
            }

            self.total_matching_files += matching_files.len();
            let collapsed = self.closed_repos.contains(&repo.repo_name);

            self.sidebar_rows.push(SidebarRow::RepoHeader {
                repo_name: repo.repo_name.clone(),
                repo_path: repo.path.clone(),
                branch: repo.branch.clone(),
                remote: repo.remote.clone(),
                file_count: matching_files.len(),
                collapsed,
                is_clean,
                has_error: repo.error.is_some(),
            });

            if collapsed {
                continue;
            }

            crate::ui::tree::emit_repo_tree_rows(
                &repo.repo_name,
                &matching_files,
                self.diff_scope,
                &self.closed_dirs,
                &mut self.sidebar_rows,
                &mut self.visible_files,
            );
        }
    }

    pub fn select_file(&mut self, key: FileKey, scroll_sidebar: bool, cx: &mut Context<Self>) {
        self.select_file_with_commit(key, None, scroll_sidebar, cx);
    }

    pub fn select_file_with_commit(
        &mut self,
        key: FileKey,
        commit_hash: Option<String>,
        scroll_sidebar: bool,
        cx: &mut Context<Self>,
    ) {
        if self.selected_key.as_ref() == Some(&key)
            && self.selected_commit_hash == commit_hash
            && self.current_diff.is_some()
        {
            return;
        }
        self.selected_key = Some(key.clone());
        self.selected_commit_hash = commit_hash.clone();
        self.context_lines = 3;
        self.active_hunk_cursor = 0;
        self.hunk_focus_active = false;
        self.selected_line_no = None;
        self.selected_diff_lines.clear();
        self.diff_selection_anchor = None;
        self.diff_context_menu = None;
        self.horiz_offset = 0.0;

        if scroll_sidebar
            && let Some(row_idx) = self.sidebar_rows.iter().position(|r| match r {
                SidebarRow::FileItem { file, .. } => {
                    file.key == key && file.commit_hash == commit_hash
                }
                _ => false,
            })
        {
            self.sidebar_scroll
                .scroll_to_item(row_idx, ScrollStrategy::Center);
        }

        self.load_selected_diff(cx);
        cx.notify();
    }

    pub fn load_selected_diff(&mut self, cx: &mut Context<Self>) {
        let Some(file) = self.selected_file().cloned() else {
            self.current_diff = None;
            self.diff_loading = false;
            return;
        };

        let scope = self.diff_scope;
        let ctx_lines = self.context_lines;
        let show_ws = self.show_whitespace;
        let ignore_ws = self.ignore_whitespace;
        let commit_hash = file.commit_hash.clone();
        let cache_key = (
            file.key.clone(),
            scope,
            commit_hash.clone(),
            ctx_lines,
            show_ws,
            ignore_ws,
        );

        if let Some(cached) = self.diff_cache.get(&cache_key).cloned() {
            self.current_diff = Some(cached);
            self.wrapped_cache = None;
            self.diff_loading = false;
            self.diff_scroll.scroll_to_item(0, ScrollStrategy::Top);
            cx.notify();
            return;
        }

        self.diff_loading = true;
        let is_dark = self.last_rendered_dark;
        cx.notify();

        let task = cx.spawn(async move |this, cx| {
            let rendered = cx
                .background_executor()
                .spawn(async move {
                    let raw = load_file_diff(&file, scope, ctx_lines, ignore_ws);
                    Arc::new(build_rendered_diff(
                        file.key, scope, ctx_lines, raw, is_dark, show_ws,
                    ))
                })
                .await;

            let _ = this.update(cx, |this, cx| {
                let key = (
                    rendered.key.clone(),
                    rendered.scope,
                    commit_hash.clone(),
                    rendered.context_lines,
                    show_ws,
                    ignore_ws,
                );
                this.diff_cache.insert(key, rendered.clone());

                if this.selected_key.as_ref() == Some(&rendered.key)
                    && this.selected_commit_hash == commit_hash
                    && this.diff_scope == rendered.scope
                    && this.context_lines == rendered.context_lines
                    && this.show_whitespace == show_ws
                    && this.ignore_whitespace == ignore_ws
                {
                    this.current_diff = Some(rendered);
                    this.wrapped_cache = None;
                    this.diff_loading = false;
                    this.diff_scroll.scroll_to_item(0, ScrollStrategy::Top);
                }
                cx.notify();
            });
        });

        self._diff_task = Some(task);
    }

    pub fn step_file(&mut self, delta: isize, cx: &mut Context<Self>) {
        if self.visible_files.is_empty() {
            return;
        }
        let len = self.visible_files.len() as isize;
        let next_idx = match self.selected_file_index() {
            Some(cur) => ((cur as isize + delta).rem_euclid(len)) as usize,
            None => 0,
        };
        let target = self.visible_files[next_idx].clone();
        self.select_file_with_commit(target.key, target.commit_hash, true, cx);
    }

    pub fn active_diff_row_count(&self) -> usize {
        if self.soft_wrap
            && let Some(diff) = self.current_diff.as_ref()
            && let Some(((ptr, mode, _), wrapped)) = self.wrapped_cache.as_ref()
            && *ptr == Arc::as_ptr(diff) as usize
            && *mode == self.diff_mode
        {
            return match self.diff_mode {
                DiffMode::Split => wrapped.split_rows.len(),
                DiffMode::Unified => wrapped.unified_rows.len(),
            };
        }
        self.current_diff
            .as_ref()
            .map(|d| match self.diff_mode {
                DiffMode::Split => d.split_rows.len(),
                DiffMode::Unified => d.unified_rows.len(),
            })
            .unwrap_or(0)
    }

    fn active_hunk_indices(&self) -> Option<&[usize]> {
        let diff = self.current_diff.as_ref()?;
        if self.soft_wrap
            && let Some(((ptr, mode, _), wrapped)) = self.wrapped_cache.as_ref()
            && *ptr == Arc::as_ptr(diff) as usize
            && *mode == self.diff_mode
        {
            return Some(wrapped.hunk_indices.as_slice());
        }
        Some(match self.diff_mode {
            DiffMode::Split => diff.split_hunk_indices.as_slice(),
            DiffMode::Unified => diff.unified_hunk_indices.as_slice(),
        })
    }

    pub fn step_hunk(&mut self, delta: isize, cx: &mut Context<Self>) {
        let Some(indices) = self.active_hunk_indices() else {
            return;
        };
        if indices.is_empty() {
            return;
        }
        let len = indices.len() as isize;
        let next = ((self.active_hunk_cursor as isize + delta).rem_euclid(len)) as usize;
        let row_idx = indices[next];
        self.active_hunk_cursor = next;
        self.hunk_focus_active = true;
        self.diff_scroll
            .scroll_to_item(row_idx, ScrollStrategy::Top);
        cx.notify();
    }

    pub fn focus_hunk(&mut self, hunk_idx: usize, cx: &mut Context<Self>) {
        let Some(indices) = self.active_hunk_indices() else {
            return;
        };
        if hunk_idx >= indices.len() {
            return;
        }
        self.active_hunk_cursor = hunk_idx;
        self.hunk_focus_active = true;
        cx.notify();
    }

    pub fn toggle_reviewed_for(&mut self, key: FileKey, cx: &mut Context<Self>) {
        let Some(batch_id) = self.active_batch().map(|b| b.id.clone()) else {
            return;
        };
        self.store.toggle_reviewed(&batch_id, &key);
        if self.unreviewed_only {
            self.rebuild_sidebar_rows(cx);
        }
        cx.notify();
    }

    fn run_stage_op(
        &mut self,
        success_toast: String,
        op: impl FnOnce() -> Result<(), String> + Send + 'static,
        cx: &mut Context<Self>,
    ) {
        let Some(idx) = self.active_batch_idx else {
            return;
        };
        let Some(batch_snapshot) = self.batches.get(idx).cloned() else {
            return;
        };
        let prev_key = self.selected_key.clone();
        let prev_idx = prev_key
            .as_ref()
            .and_then(|k| self.visible_files.iter().position(|f| &f.key == k));

        let task = cx.spawn(async move |this, cx| {
            let outcome = cx
                .background_executor()
                .spawn(async move {
                    let result = op();
                    let refreshed = refresh_batch(&batch_snapshot);
                    (result, refreshed)
                })
                .await;

            let _ = this.update(cx, |this, cx| {
                let (result, refreshed) = outcome;
                if let Some(slot) = this.batches.get_mut(idx) {
                    *slot = refreshed;
                }
                this.diff_cache.clear();
                this.wrapped_cache = None;
                this.selected_diff_lines.clear();
                this.diff_selection_anchor = None;
                this.diff_context_menu = None;
                this.rebuild_sidebar_rows(cx);

                if let Some(ref key) = prev_key
                    && this.visible_files.iter().any(|f| &f.key == key)
                {
                    this.load_selected_diff(cx);
                } else if !this.visible_files.is_empty() {
                    let next_idx = prev_idx
                        .unwrap_or(0)
                        .min(this.visible_files.len().saturating_sub(1));
                    let next_key = this.visible_files[next_idx].key.clone();
                    this.select_file(next_key, false, cx);
                } else {
                    this.selected_key = None;
                    this.current_diff = None;
                }

                match result {
                    Ok(()) => this.set_toast(success_toast, cx),
                    Err(err) => this.set_toast(err, cx),
                }
            });
        });

        self._scan_task = Some(task);
    }

    pub fn dismiss_context_menus(&mut self) {
        self.tab_context_menu = None;
        self.repo_context_menu = None;
        self.dir_context_menu = None;
        self.file_context_menu = None;
        self.diff_context_menu = None;
        self.show_shortcuts_popover = false;
        self.show_view_options_popover = false;
    }

    pub fn can_partial_patch_active_diff(&self) -> Option<DiffScope> {
        let file = self.selected_file()?;
        if file.is_untracked || file.commit_hash.is_some() {
            return None;
        }
        let diff = self.current_diff.as_ref()?;
        if diff.raw_hunks.is_empty() {
            return None;
        }
        match self.diff_scope {
            DiffScope::Unstaged if file.is_unstaged => Some(DiffScope::Unstaged),
            DiffScope::Staged if file.is_staged => Some(DiffScope::Staged),
            DiffScope::All if file.is_unstaged && !file.is_staged => Some(DiffScope::Unstaged),
            DiffScope::All if file.is_staged && !file.is_unstaged => Some(DiffScope::Staged),
            _ => None,
        }
    }

    pub fn handle_diff_line_click(
        &mut self,
        hunk_idx: usize,
        raw_line_idx: usize,
        kind: LineKind,
        line_no: Option<usize>,
        modifiers: gpui::Modifiers,
        cx: &mut Context<Self>,
    ) {
        self.selected_line_no = line_no;
        self.dismiss_context_menus();
        if kind == LineKind::Context || self.can_partial_patch_active_diff().is_none() {
            self.selected_diff_lines.clear();
            self.diff_selection_anchor = None;
            cx.notify();
            return;
        }

        if modifiers.shift
            && let Some((ah, al)) = self.diff_selection_anchor
            && ah == hunk_idx
            && let Some(hunk) = self
                .current_diff
                .as_ref()
                .and_then(|d| d.raw_hunks.get(hunk_idx))
        {
            let lo = al.min(raw_line_idx);
            let hi = al.max(raw_line_idx);
            self.selected_diff_lines.retain(|&(h, _)| h == hunk_idx);
            for idx in lo..=hi {
                if hunk
                    .lines
                    .get(idx)
                    .is_some_and(|l| l.kind != LineKind::Context)
                {
                    self.selected_diff_lines.insert((hunk_idx, idx));
                }
            }
        } else if modifiers.platform {
            if self.selected_diff_lines.iter().any(|&(h, _)| h != hunk_idx) {
                self.selected_diff_lines.clear();
            }
            if !self.selected_diff_lines.remove(&(hunk_idx, raw_line_idx)) {
                self.selected_diff_lines.insert((hunk_idx, raw_line_idx));
            }
            self.diff_selection_anchor = Some((hunk_idx, raw_line_idx));
        } else if self.selected_diff_lines.len() == 1
            && self.selected_diff_lines.contains(&(hunk_idx, raw_line_idx))
        {
            self.selected_diff_lines.clear();
            self.diff_selection_anchor = None;
        } else {
            self.selected_diff_lines.clear();
            self.selected_diff_lines.insert((hunk_idx, raw_line_idx));
            self.diff_selection_anchor = Some((hunk_idx, raw_line_idx));
        }
        cx.notify();
    }

    pub fn open_diff_context_menu(
        &mut self,
        hunk_idx: usize,
        clicked_line: Option<usize>,
        pos: Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        self.dismiss_context_menus();
        if self.can_partial_patch_active_diff().is_none() {
            cx.notify();
            return;
        }
        let target_lines: Vec<usize> = if let Some(rl) = clicked_line {
            if self.selected_diff_lines.contains(&(hunk_idx, rl)) {
                let mut v: Vec<usize> = self
                    .selected_diff_lines
                    .iter()
                    .filter(|&&(h, _)| h == hunk_idx)
                    .map(|&(_, l)| l)
                    .collect();
                v.sort_unstable();
                v
            } else {
                self.selected_diff_lines.clear();
                self.selected_diff_lines.insert((hunk_idx, rl));
                self.diff_selection_anchor = Some((hunk_idx, rl));
                vec![rl]
            }
        } else {
            Vec::new()
        };
        self.diff_context_menu = Some(DiffContextMenuState {
            hunk_idx,
            target_lines,
            pos,
        });
        cx.notify();
    }

    fn folder_matching_files(&self, repo_name: &str, dir_path: &str) -> (Option<PathBuf>, Vec<ChangedFile>) {
        let Some(repo) = self
            .active_batch()
            .and_then(|b| b.repos.iter().find(|r| r.repo_name == repo_name))
        else {
            return (None, Vec::new());
        };
        let prefix = if dir_path.ends_with('/') {
            dir_path.to_string()
        } else {
            format!("{dir_path}/")
        };
        let files: Vec<ChangedFile> = repo
            .files
            .iter()
            .filter(|f| f.matches_scope(self.diff_scope) && f.key.rel_path.starts_with(&prefix))
            .cloned()
            .collect();
        (Some(repo.path.clone()), files)
    }

    pub fn stage_folder_files(&mut self, repo_name: &str, dir_path: &str, cx: &mut Context<Self>) {
        let (Some(repo_path), files) = self.folder_matching_files(repo_name, dir_path) else {
            return;
        };
        let mut paths = Vec::new();
        let mut count = 0usize;
        for f in &files {
            if f.can_stage() {
                if let Some(old) = &f.old_path {
                    paths.push(old.clone());
                }
                paths.push(f.key.rel_path.clone());
                count += 1;
            }
        }
        if count == 0 {
            return;
        }
        let toast = if is_zh() {
            format!("已暂存目录中 {count} 个文件")
        } else {
            format!("Staged {count} file(s) in folder")
        };
        self.run_stage_op(toast, move || stage_paths(&repo_path, &paths), cx);
    }

    pub fn unstage_folder_files(&mut self, repo_name: &str, dir_path: &str, cx: &mut Context<Self>) {
        let (Some(repo_path), files) = self.folder_matching_files(repo_name, dir_path) else {
            return;
        };
        let mut paths = Vec::new();
        let mut count = 0usize;
        for f in &files {
            if f.can_unstage() {
                if let Some(old) = &f.old_path {
                    paths.push(old.clone());
                }
                paths.push(f.key.rel_path.clone());
                count += 1;
            }
        }
        if count == 0 {
            return;
        }
        let toast = if is_zh() {
            format!("已取消暂存目录中 {count} 个文件")
        } else {
            format!("Unstaged {count} file(s) in folder")
        };
        self.run_stage_op(toast, move || unstage_paths(&repo_path, &paths), cx);
    }

    pub fn mark_folder_reviewed(&mut self, repo_name: &str, dir_path: &str, cx: &mut Context<Self>) {
        let Some(batch_id) = self.active_batch().map(|b| b.id.clone()) else {
            return;
        };
        let (_, files) = self.folder_matching_files(repo_name, dir_path);
        let mut marked = 0usize;
        for f in &files {
            if !self.store.is_reviewed(&batch_id, &f.key) {
                self.store.toggle_reviewed(&batch_id, &f.key);
                marked += 1;
            }
        }
        if self.unreviewed_only {
            self.rebuild_sidebar_rows(cx);
        }
        let toast = if is_zh() {
            format!("已标记目录中 {marked} 个文件为已审阅")
        } else {
            format!("Marked {marked} file(s) as reviewed")
        };
        self.set_toast(toast, cx);
    }

    pub fn stage_or_unstage_diff_partial(
        &mut self,
        hunk_idx: usize,
        selected_lines: Option<HashSet<usize>>,
        is_stage: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(file) = self.selected_file().cloned() else {
            return;
        };
        let Some(hunk) = self
            .current_diff
            .as_ref()
            .and_then(|d| d.raw_hunks.get(hunk_idx))
            .cloned()
        else {
            return;
        };
        let count_desc = selected_lines.as_ref().map(|s| s.len());
        let toast = match (is_stage, count_desc, is_zh()) {
            (true, Some(n), true) => format!("已暂存选中的 {n} 行"),
            (true, Some(n), false) => format!("Staged {n} selected line(s)"),
            (true, None, true) => "已暂存变更块".to_string(),
            (true, None, false) => "Staged hunk".to_string(),
            (false, Some(n), true) => format!("已取消暂存选中的 {n} 行"),
            (false, Some(n), false) => format!("Unstaged {n} selected line(s)"),
            (false, None, true) => "已取消暂存变更块".to_string(),
            (false, None, false) => "Unstaged hunk".to_string(),
        };
        let repo_path = file.repo_path.clone();
        let rel_path = file.key.rel_path.clone();
        self.run_stage_op(
            toast,
            move || {
                if is_stage {
                    stage_hunk_or_lines(&repo_path, &rel_path, &hunk, selected_lines.as_ref())
                } else {
                    unstage_hunk_or_lines(&repo_path, &rel_path, &hunk, selected_lines.as_ref())
                }
            },
            cx,
        );
    }

    pub fn prompt_discard_diff_partial(
        &mut self,
        hunk_idx: usize,
        selected_lines: Option<HashSet<usize>>,
        cx: &mut Context<Self>,
    ) {
        let Some(file) = self.selected_file().cloned() else {
            return;
        };
        let Some(hunk) = self
            .current_diff
            .as_ref()
            .and_then(|d| d.raw_hunks.get(hunk_idx))
            .cloned()
        else {
            return;
        };
        let (title, subtitle) = if let Some(ref set) = selected_lines {
            let n = set.len();
            if is_zh() {
                (
                    if n == 1 {
                        "丢弃此行变更？".to_string()
                    } else {
                        format!("丢弃选中的 {n} 行变更？")
                    },
                    format!("将还原 {} 中选中的 {} 行未暂存修改，此操作不可撤销。", file.file_name, n),
                )
            } else {
                (
                    format!("Discard {n} selected line(s)?"),
                    format!(
                        "This will revert {} selected unstaged line(s) in {}. This cannot be undone.",
                        n, file.file_name
                    ),
                )
            }
        } else if is_zh() {
            (
                "丢弃此变更块？".to_string(),
                format!("将还原 {} 中当前变更块的未暂存修改，此操作不可撤销。", file.file_name),
            )
        } else {
            (
                "Discard this hunk?".to_string(),
                format!(
                    "This will revert the unstaged hunk in {}. This cannot be undone.",
                    file.file_name
                ),
            )
        };
        self.discard_confirm = Some(DiscardConfirmDialog {
            title,
            subtitle: Some(subtitle),
            preview_files: Vec::new(),
            untracked_count: 0,
            include_untracked: false,
            action: DiscardConfirmAction::DiffHunk {
                repo_path: file.repo_path,
                rel_path: file.key.rel_path,
                hunk,
                selected_lines,
            },
        });
        cx.notify();
    }

    pub fn prompt_discard_file(&mut self, file: ChangedFile, cx: &mut Context<Self>) {
        let reset_staged = matches!(self.diff_scope, DiffScope::Staged | DiffScope::All);
        let (title, subtitle) = if file.is_untracked {
            if is_zh() {
                (
                    format!("移除未跟踪文件 {}？", file.file_name),
                    "此文件将安全移至 macOS 废纸篓，随时可从废纸篓恢复。".to_string(),
                )
            } else {
                (
                    format!("Move untracked {} to Trash?", file.file_name),
                    "This file will be moved to macOS Trash and can be restored from there."
                        .to_string(),
                )
            }
        } else if reset_staged && file.is_staged {
            if is_zh() {
                (
                    format!("丢弃 {} 的全部变更？", file.file_name),
                    "将重置此文件的暂存与工作区修改并还原到 HEAD，此操作不可撤销。".to_string(),
                )
            } else {
                (
                    format!("Discard all changes in {}?", file.file_name),
                    "This resets staged and unstaged changes back to HEAD. This cannot be undone."
                        .to_string(),
                )
            }
        } else if is_zh() {
            (
                format!("丢弃 {} 的未暂存变更？", file.file_name),
                "将把工作区中的未暂存修改还原，此操作不可撤销。".to_string(),
            )
        } else {
            (
                format!("Discard unstaged changes in {}?", file.file_name),
                "This reverts unstaged working-tree edits. This cannot be undone.".to_string(),
            )
        };
        let target = DiscardTargetFile {
            rel_path: file.key.rel_path,
            old_path: file.old_path,
            is_untracked: file.is_untracked,
            is_staged: file.is_staged,
        };
        self.discard_confirm = Some(DiscardConfirmDialog {
            title,
            subtitle: Some(subtitle),
            preview_files: Vec::new(),
            untracked_count: 0,
            include_untracked: file.is_untracked,
            action: DiscardConfirmAction::Files {
                repo_path: file.repo_path,
                files: vec![target],
                reset_staged,
                single_untracked: file.is_untracked,
            },
        });
        cx.notify();
    }

    pub fn prompt_discard_folder(&mut self, repo_name: &str, dir_path: &str, cx: &mut Context<Self>) {
        let (Some(repo_path), files) = self.folder_matching_files(repo_name, dir_path) else {
            return;
        };
        let mutable: Vec<ChangedFile> = files
            .into_iter()
            .filter(|f| f.commit_hash.is_none() && (f.is_unstaged || f.is_staged || f.is_untracked))
            .collect();
        if mutable.is_empty() {
            return;
        }
        let reset_staged = matches!(self.diff_scope, DiffScope::Staged | DiffScope::All);
        let untracked_count = mutable.iter().filter(|f| f.is_untracked).count();
        let preview_files: Vec<(String, String, usize, usize, bool)> = mutable
            .iter()
            .map(|f| {
                let (a, d) = f.stats_for_scope(self.diff_scope);
                (
                    f.status_for_scope(self.diff_scope).short_tag().to_string(),
                    f.key.rel_path.clone(),
                    a,
                    d,
                    f.is_untracked,
                )
            })
            .collect();
        let targets: Vec<DiscardTargetFile> = mutable
            .into_iter()
            .map(|f| DiscardTargetFile {
                rel_path: f.key.rel_path,
                old_path: f.old_path,
                is_untracked: f.is_untracked,
                is_staged: f.is_staged,
            })
            .collect();
        let title = if is_zh() {
            format!("丢弃目录 {dir_path} 中的变更？")
        } else {
            format!("Discard changes in {dir_path}?")
        };
        self.discard_confirm = Some(DiscardConfirmDialog {
            title,
            subtitle: None,
            preview_files,
            untracked_count,
            include_untracked: false,
            action: DiscardConfirmAction::Files {
                repo_path,
                files: targets,
                reset_staged,
                single_untracked: false,
            },
        });
        cx.notify();
    }

    pub fn prompt_discard_repo(&mut self, repo_name: &str, repo_path: PathBuf, cx: &mut Context<Self>) {
        let Some(repo) = self
            .active_batch()
            .and_then(|b| b.repos.iter().find(|r| r.repo_name == repo_name))
        else {
            return;
        };
        let reset_staged = matches!(self.diff_scope, DiffScope::Staged | DiffScope::All);
        let mutable: Vec<ChangedFile> = repo
            .files
            .iter()
            .filter(|f| {
                f.matches_scope(self.diff_scope)
                    && f.commit_hash.is_none()
                    && (f.is_unstaged || f.is_staged || f.is_untracked)
            })
            .cloned()
            .collect();
        if mutable.is_empty() {
            return;
        }
        let untracked_count = mutable.iter().filter(|f| f.is_untracked).count();
        let preview_files: Vec<(String, String, usize, usize, bool)> = mutable
            .iter()
            .map(|f| {
                let (a, d) = f.stats_for_scope(self.diff_scope);
                (
                    f.status_for_scope(self.diff_scope).short_tag().to_string(),
                    f.key.rel_path.clone(),
                    a,
                    d,
                    f.is_untracked,
                )
            })
            .collect();
        let targets: Vec<DiscardTargetFile> = mutable
            .into_iter()
            .map(|f| DiscardTargetFile {
                rel_path: f.key.rel_path,
                old_path: f.old_path,
                is_untracked: f.is_untracked,
                is_staged: f.is_staged,
            })
            .collect();
        let title = if is_zh() {
            format!("丢弃仓库 {repo_name} 的变更？")
        } else {
            format!("Discard changes in {repo_name}?")
        };
        self.discard_confirm = Some(DiscardConfirmDialog {
            title,
            subtitle: None,
            preview_files,
            untracked_count,
            include_untracked: false,
            action: DiscardConfirmAction::Files {
                repo_path,
                files: targets,
                reset_staged,
                single_untracked: false,
            },
        });
        cx.notify();
    }

    pub fn execute_discard_dialog(&mut self, cx: &mut Context<Self>) {
        let Some(dlg) = self.discard_confirm.take() else {
            return;
        };
        match dlg.action {
            DiscardConfirmAction::DiffHunk {
                repo_path,
                rel_path,
                hunk,
                selected_lines,
            } => {
                let toast = match (selected_lines.as_ref().map(|s| s.len()), is_zh()) {
                    (Some(n), true) => format!("已丢弃选中的 {n} 行变更"),
                    (Some(n), false) => format!("Discarded {n} selected line(s)"),
                    (None, true) => "已丢弃变更块".to_string(),
                    (None, false) => "Discarded hunk".to_string(),
                };
                self.run_stage_op(
                    toast,
                    move || {
                        discard_hunk_or_lines(
                            &repo_path,
                            &rel_path,
                            &hunk,
                            selected_lines.as_ref(),
                        )
                    },
                    cx,
                );
            }
            DiscardConfirmAction::Files {
                repo_path,
                files,
                reset_staged,
                single_untracked,
            } => {
                let inc = single_untracked || dlg.include_untracked;
                let affected = files
                    .iter()
                    .filter(|f| !f.is_untracked || inc)
                    .count();
                if affected == 0 {
                    cx.notify();
                    return;
                }
                let toast = if single_untracked {
                    if is_zh() {
                        "已将未跟踪文件移至废纸篓".to_string()
                    } else {
                        "Moved untracked file to Trash".to_string()
                    }
                } else if is_zh() {
                    format!("已丢弃 {affected} 个文件的变更")
                } else {
                    format!("Discarded changes in {affected} file(s)")
                };
                self.run_stage_op(
                    toast,
                    move || discard_files(&repo_path, &files, reset_staged, inc),
                    cx,
                );
            }
        }
    }

    pub fn stage_file_item(&mut self, file: ChangedFile, cx: &mut Context<Self>) {
        let name = file.file_name.clone();
        let toast = if is_zh() {
            format!("已暂存 {name}")
        } else {
            format!("Staged {name}")
        };
        self.run_stage_op(
            toast,
            move || stage_file(&file.repo_path, &file.key.rel_path, file.old_path.as_deref()),
            cx,
        );
    }

    pub fn unstage_file_item(&mut self, file: ChangedFile, cx: &mut Context<Self>) {
        let name = file.file_name.clone();
        let toast = if is_zh() {
            format!("已取消暂存 {name}")
        } else {
            format!("Unstaged {name}")
        };
        self.run_stage_op(
            toast,
            move || unstage_file(&file.repo_path, &file.key.rel_path, file.old_path.as_deref()),
            cx,
        );
    }

    pub fn stage_repo_all(&mut self, repo_name: String, repo_path: PathBuf, cx: &mut Context<Self>) {
        let toast = if is_zh() {
            format!("已暂存 {repo_name} 全部变更")
        } else {
            format!("Staged all changes in {repo_name}")
        };
        self.run_stage_op(toast, move || stage_repo(&repo_path), cx);
    }

    pub fn unstage_repo_all(
        &mut self,
        repo_name: String,
        repo_path: PathBuf,
        cx: &mut Context<Self>,
    ) {
        let toast = if is_zh() {
            format!("已取消暂存 {repo_name} 全部变更")
        } else {
            format!("Unstaged all changes in {repo_name}")
        };
        self.run_stage_op(toast, move || unstage_repo(&repo_path), cx);
    }

    pub fn stage_all_in_batch(&mut self, cx: &mut Context<Self>) {
        let Some(batch) = self.active_batch() else {
            return;
        };
        let repo_paths: Vec<PathBuf> = batch
            .repos
            .iter()
            .filter(|r| r.files.iter().any(|f| f.can_stage()))
            .map(|r| r.path.clone())
            .collect();
        if repo_paths.is_empty() {
            return;
        }
        self.run_stage_op(
            t("Staged all changes in batch").to_string(),
            move || {
                for p in &repo_paths {
                    stage_repo(p)?;
                }
                Ok(())
            },
            cx,
        );
    }

    pub fn unstage_all_in_batch(&mut self, cx: &mut Context<Self>) {
        let Some(batch) = self.active_batch() else {
            return;
        };
        let repo_paths: Vec<PathBuf> = batch
            .repos
            .iter()
            .filter(|r| r.files.iter().any(|f| f.can_unstage()))
            .map(|r| r.path.clone())
            .collect();
        if repo_paths.is_empty() {
            return;
        }
        self.run_stage_op(
            t("Unstaged all changes in batch").to_string(),
            move || {
                for p in &repo_paths {
                    unstage_repo(p)?;
                }
                Ok(())
            },
            cx,
        );
    }

    pub fn set_scope(&mut self, scope: DiffScope, cx: &mut Context<Self>) {
        if self.diff_scope == scope {
            return;
        }
        self.diff_scope = scope;
        self.store.diff_scope = scope;
        self.store.save();

        let prev = self.selected_key.clone();
        self.selected_commit_hash = None;
        self.rebuild_sidebar_rows(cx);
        if let Some(k) = prev
            && let Some(matched) = self.visible_files.iter().find(|f| f.key == k).cloned()
        {
            self.select_file_with_commit(matched.key, matched.commit_hash, false, cx);
        } else if let Some(first) = self.visible_files.first().cloned() {
            self.select_file_with_commit(first.key, first.commit_hash, false, cx);
        } else {
            self.selected_key = None;
            self.selected_commit_hash = None;
            self.current_diff = None;
        }
        cx.notify();
    }

    pub fn set_committed_view_mode(&mut self, mode: CommittedViewMode, cx: &mut Context<Self>) {
        if self.committed_view_mode == mode {
            return;
        }
        self.committed_view_mode = mode;
        self.store.committed_view_mode = mode;
        self.store.save();

        let prev = self.selected_key.clone();
        self.selected_commit_hash = None;
        self.rebuild_sidebar_rows(cx);
        if let Some(k) = prev
            && let Some(matched) = self.visible_files.iter().find(|f| f.key == k).cloned()
        {
            self.select_file_with_commit(matched.key, matched.commit_hash, false, cx);
        } else if let Some(first) = self.visible_files.first().cloned() {
            self.select_file_with_commit(first.key, first.commit_hash, false, cx);
        } else {
            self.selected_key = None;
            self.current_diff = None;
        }
        cx.notify();
    }

    pub fn toggle_commit_collapse(
        &mut self,
        repo_name: &str,
        hash: &str,
        cx: &mut Context<Self>,
    ) {
        let key = (repo_name.to_string(), hash.to_string());
        if self.closed_commits.contains(&key) {
            self.closed_commits.remove(&key);
        } else {
            self.closed_commits.insert(key);
        }
        self.rebuild_sidebar_rows(cx);
        cx.notify();
    }

    pub fn jump_to_repo_committed(&mut self, repo_name: &str, cx: &mut Context<Self>) {
        self.closed_repos.remove(repo_name);
        self.closed_commits.retain(|(rn, _)| rn != repo_name);
        self.diff_scope = DiffScope::Committed;
        self.store.diff_scope = DiffScope::Committed;
        self.store.save();
        self.selected_commit_hash = None;
        self.rebuild_sidebar_rows(cx);

        if let Some(target) = self
            .visible_files
            .iter()
            .find(|f| f.key.repo_name == repo_name)
            .cloned()
        {
            self.select_file_with_commit(target.key, target.commit_hash, true, cx);
        } else if let Some(first) = self.visible_files.first().cloned() {
            self.select_file_with_commit(first.key, first.commit_hash, true, cx);
        } else {
            self.selected_key = None;
            self.current_diff = None;
        }
        cx.notify();
    }

    pub fn set_mode(&mut self, mode: DiffMode, cx: &mut Context<Self>) {
        if self.diff_mode == mode {
            return;
        }
        self.diff_mode = mode;
        self.store.diff_mode = mode;
        self.store.save();
        self.wrapped_cache = None;
        self.active_hunk_cursor = 0;
        self.hunk_focus_active = false;
        self.horiz_offset = self.horiz_offset.min(self.max_horiz_offset());
        self.diff_scroll.scroll_to_item(0, ScrollStrategy::Top);
        cx.notify();
    }

    pub fn toggle_soft_wrap(&mut self, cx: &mut Context<Self>) {
        self.soft_wrap = !self.soft_wrap;
        self.store.soft_wrap = self.soft_wrap;
        self.store.save();
        self.wrapped_cache = None;
        if self.soft_wrap {
            self.horiz_offset = 0.0;
        }
        cx.notify();
    }

    pub fn toggle_show_whitespace(&mut self, cx: &mut Context<Self>) {
        self.show_whitespace = !self.show_whitespace;
        self.store.show_whitespace = self.show_whitespace;
        self.store.save();
        self.wrapped_cache = None;
        self.load_selected_diff(cx);
    }

    pub fn toggle_ignore_whitespace(&mut self, cx: &mut Context<Self>) {
        self.ignore_whitespace = !self.ignore_whitespace;
        self.store.ignore_whitespace = self.ignore_whitespace;
        self.store.save();
        self.wrapped_cache = None;
        self.active_hunk_cursor = 0;
        self.hunk_focus_active = false;
        self.load_selected_diff(cx);
    }

    pub fn toggle_repo_collapse(&mut self, repo_name: &str, cx: &mut Context<Self>) {
        if self.closed_repos.contains(repo_name) {
            self.closed_repos.remove(repo_name);
        } else {
            self.closed_repos.insert(repo_name.to_string());
        }
        self.rebuild_sidebar_rows(cx);
        cx.notify();
    }

    pub fn toggle_dir_collapse(
        &mut self,
        repo_name: &str,
        full_path: &str,
        cx: &mut Context<Self>,
    ) {
        let key = (repo_name.to_string(), full_path.to_string());
        if self.closed_dirs.contains(&key) {
            self.closed_dirs.remove(&key);
        } else {
            self.closed_dirs.insert(key);
        }
        self.rebuild_sidebar_rows(cx);
        cx.notify();
    }

    pub fn expand_context(&mut self, cx: &mut Context<Self>) {
        self.context_lines = match self.context_lines {
            3 => 15,
            15 => 60,
            60 => 5000,
            _ => 3,
        };
        self.load_selected_diff(cx);
        let label = if self.context_lines >= 5000 {
            t("Showing full file context")
        } else if self.context_lines == 3 {
            t("Reset context to 3 lines")
        } else {
            t("Expanded context lines")
        };
        self.set_toast(label, cx);
    }

    fn launch_in_configured_editor(
        &mut self,
        target: PathBuf,
        display_label: String,
        cx: &mut Context<Self>,
    ) {
        let editor = self.store.external_editor;
        let custom_cmd = self.store.custom_editor_command.clone();
        let editor_label = editor.display_name(&custom_cmd, is_zh());

        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { editor.open_path(&custom_cmd, &target) })
                .await;

            let _ = this.update(cx, |this, cx| match result {
                Ok(()) => {
                    let msg = if is_zh() {
                        format!("已在 {editor_label} 中打开 {display_label}")
                    } else {
                        format!("Opened {display_label} in {editor_label}")
                    };
                    this.set_toast(msg, cx);
                }
                Err(err) => {
                    let msg = if is_zh() {
                        format!("无法在 {editor_label} 中打开：{err}")
                    } else {
                        format!("Failed to open in {editor_label}: {err}")
                    };
                    this.set_toast(msg, cx);
                }
            });
        })
        .detach();
    }

    pub fn open_repo_in_editor(
        &mut self,
        repo_name: String,
        repo_path: PathBuf,
        cx: &mut Context<Self>,
    ) {
        self.launch_in_configured_editor(repo_path, repo_name, cx);
    }

    pub fn remove_repo_from_active_group(
        &mut self,
        repo_name: String,
        repo_path: PathBuf,
        cx: &mut Context<Self>,
    ) {
        let Some(active_idx) = self.active_batch_idx else {
            return;
        };
        let Some(origin) = self.batches.get(active_idx).map(|b| b.origin.clone()) else {
            return;
        };
        let canon = |p: &PathBuf| std::fs::canonicalize(p).unwrap_or_else(|_| p.clone());
        let target_canon = canon(&repo_path);

        let group_display = match origin {
            BatchOrigin::CustomGroup { group_id } => {
                let Some(mut group) = self
                    .store
                    .custom_groups
                    .iter()
                    .find(|g| g.id == group_id)
                    .cloned()
                else {
                    return;
                };
                let name = group.name.clone();
                group
                    .repo_paths
                    .retain(|p| p != &repo_path && canon(p) != target_canon);
                self.store.upsert_custom_group(group);
                name
            }
            BatchOrigin::CliPaths => {
                self.cli_paths
                    .retain(|p| p != &repo_path && canon(p) != target_canon);
                if is_zh() {
                    "当前列表".to_string()
                } else {
                    "current list".to_string()
                }
            }
            BatchOrigin::AutoIteration => return,
        };

        if let Some(batch) = self.batches.get_mut(active_idx) {
            batch
                .repos
                .retain(|r| r.path != repo_path && canon(&r.path) != target_canon);
            let remaining_paths: Vec<PathBuf> =
                batch.repos.iter().map(|r| r.path.clone()).collect();
            self.watcher = BatchWatcher::watch_paths(&remaining_paths).ok();
        }

        self.closed_repos.remove(&repo_name);
        self.diff_cache
            .retain(|(k, ..), _| k.repo_name != repo_name);

        let prev_key = self.selected_key.clone();
        self.rebuild_sidebar_rows(cx);

        if let Some(key) = prev_key
            && self.visible_files.iter().any(|f| f.key == key)
        {
            // Keep existing selection intact
        } else if let Some(first) = self.visible_files.first().cloned() {
            self.select_file(first.key, false, cx);
        } else {
            self.selected_key = None;
            self.current_diff = None;
            self.selected_line_no = None;
        }

        self.set_toast(
            if is_zh() {
                format!("已从「{group_display}」移除 {repo_name}")
            } else {
                format!("Removed {repo_name} from \"{group_display}\"")
            },
            cx,
        );
    }

    pub fn reveal_repo_in_finder(&mut self, repo_path: PathBuf, cx: &mut Context<Self>) {
        let _ = Command::new("open").arg(&repo_path).spawn();
        let label = repo_path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("folder")
            .to_string();
        self.set_toast(
            if is_zh() {
                format!("已在 Finder 中打开 {label}")
            } else {
                format!("Revealed {label} in Finder")
            },
            cx,
        );
    }

    pub fn open_selected_in_editor(&mut self, cx: &mut Context<Self>) {
        let Some(file) = self.selected_file() else {
            return;
        };
        let full = file.repo_path.join(&file.key.rel_path);
        let name = file.file_name.clone();
        self.launch_in_configured_editor(full, name, cx);
    }

    pub fn reveal_file_in_finder(&mut self, full_path: PathBuf, cx: &mut Context<Self>) {
        let _ = Command::new("open").arg("-R").arg(&full_path).spawn();
        let label = full_path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("file")
            .to_string();
        self.set_toast(
            if is_zh() {
                format!("已在 Finder 中定位 {label}")
            } else {
                format!("Revealed {label} in Finder")
            },
            cx,
        );
    }

    pub fn copy_file_absolute_path(&mut self, file: &ChangedFile, cx: &mut Context<Self>) {
        let text = file.repo_path.join(&file.key.rel_path).display().to_string();
        cx.write_to_clipboard(ClipboardItem::new_string(text.clone()));
        self.set_toast(
            if is_zh() {
                format!("已复制 {text}")
            } else {
                format!("Copied {text}")
            },
            cx,
        );
    }

    pub fn copy_selected_path(&mut self, cx: &mut Context<Self>) {
        let Some(file) = self.selected_file().cloned() else {
            return;
        };
        self.copy_file_absolute_path(&file, cx);
    }

    pub fn submit_review_note(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let body = self.note_input.read(cx).value().trim().to_string();
        if body.is_empty() {
            return;
        }
        let Some(batch_id) = self.active_batch().map(|b| b.id.clone()) else {
            return;
        };
        let Some(file) = self.selected_file() else {
            return;
        };

        let comment = ReviewComment {
            id: format!(
                "{}-{}",
                chrono::Utc::now().timestamp_millis(),
                self.store.comments.len()
            ),
            batch_id,
            repo_name: file.key.repo_name.clone(),
            rel_path: file.key.rel_path.clone(),
            line_no: self.selected_line_no,
            body,
        };
        self.store.comments.push(comment);
        self.store.save();
        self.note_input
            .update(cx, |state, cx| state.set_value("", window, cx));
        self.set_toast(t("Saved review note for AI"), cx);
    }

    pub fn delete_review_note(&mut self, id: &str, cx: &mut Context<Self>) {
        self.store.comments.retain(|c| c.id != id);
        self.store.save();
        cx.notify();
    }

    pub fn copy_ai_review_markdown(&mut self, cx: &mut Context<Self>) {
        let Some(batch) = self.active_batch() else {
            return;
        };
        let md = self
            .store
            .export_comments_markdown(&batch.display_name, &batch.id);
        let count = self.store.comments_for_batch(&batch.id).len();
        cx.write_to_clipboard(ClipboardItem::new_string(md));
        if count == 0 {
            self.set_toast(t("Copied batch approval summary for AI"), cx);
        } else {
            self.set_toast(
                if is_zh() {
                    format!("已复制 {count} 条 AI 审阅备注 (Markdown)")
                } else {
                    format!("Copied {count} review notes as Markdown for AI")
                },
                cx,
            );
        }
    }

    pub fn review_progress(&self) -> (usize, usize) {
        let Some(batch) = self.active_batch() else {
            return (0, 0);
        };
        let mut total = 0usize;
        let mut done = 0usize;
        for repo in &batch.repos {
            for f in &repo.files {
                if f.matches_scope(self.diff_scope) {
                    total += 1;
                    if self.store.is_reviewed(&batch.id, &f.key) {
                        done += 1;
                    }
                }
            }
        }
        (done, total)
    }

    // Action handlers
    fn on_toggle_sidebar(&mut self, _: &ToggleSidebar, window: &mut Window, cx: &mut Context<Self>) {
        self.sidebar_collapsed = !self.sidebar_collapsed;
        if self.sidebar_collapsed {
            self.focus.focus(window);
        }
        cx.notify();
    }

    fn on_focus_filter(&mut self, _: &FocusFilter, window: &mut Window, cx: &mut Context<Self>) {
        if self.sidebar_collapsed {
            self.sidebar_collapsed = false;
        }
        self.filter_input.read(cx).focus_handle(cx).focus(window);
        cx.notify();
    }

    fn on_refresh(&mut self, _: &RefreshBatch, _: &mut Window, cx: &mut Context<Self>) {
        self.trigger_refresh_active_batch(false, cx);
    }

    fn on_next_file(&mut self, _: &NextFile, _: &mut Window, cx: &mut Context<Self>) {
        if self.show_launcher || self.show_preferences || self.discard_confirm.is_some() {
            return;
        }
        self.step_file(1, cx);
    }

    fn on_prev_file(&mut self, _: &PrevFile, _: &mut Window, cx: &mut Context<Self>) {
        if self.show_launcher || self.show_preferences || self.discard_confirm.is_some() {
            return;
        }
        self.step_file(-1, cx);
    }

    fn on_next_hunk(&mut self, _: &NextHunk, _: &mut Window, cx: &mut Context<Self>) {
        if self.show_launcher || self.show_preferences || self.discard_confirm.is_some() {
            return;
        }
        self.step_hunk(1, cx);
    }

    fn on_prev_hunk(&mut self, _: &PrevHunk, _: &mut Window, cx: &mut Context<Self>) {
        if self.show_launcher || self.show_preferences || self.discard_confirm.is_some() {
            return;
        }
        self.step_hunk(-1, cx);
    }

    fn cycle_scope(&mut self, delta: isize, cx: &mut Context<Self>) {
        if self.show_launcher || self.show_preferences || self.discard_confirm.is_some() {
            return;
        }
        const ORDER: [DiffScope; 4] = [
            DiffScope::Unstaged,
            DiffScope::Staged,
            DiffScope::Committed,
            DiffScope::All,
        ];
        let cur = ORDER
            .iter()
            .position(|&s| s == self.diff_scope)
            .unwrap_or(0) as isize;
        let next = (cur + delta).rem_euclid(ORDER.len() as isize) as usize;
        self.set_scope(ORDER[next], cx);
    }

    fn on_next_scope(&mut self, _: &NextScope, _: &mut Window, cx: &mut Context<Self>) {
        self.cycle_scope(1, cx);
    }

    fn on_prev_scope(&mut self, _: &PrevScope, _: &mut Window, cx: &mut Context<Self>) {
        self.cycle_scope(-1, cx);
    }

    fn on_toggle_reviewed(&mut self, _: &ToggleReviewed, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(key) = self.selected_key.clone() {
            self.toggle_reviewed_for(key, cx);
        }
    }

    fn on_stage_selected_file(
        &mut self,
        _: &StageSelectedFile,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(file) = self.selected_file().cloned() {
            if !matches!(self.diff_scope, DiffScope::Staged | DiffScope::Committed)
                && file.can_stage()
            {
                self.stage_file_item(file, cx);
            }
        }
    }

    fn on_unstage_selected_file(
        &mut self,
        _: &UnstageSelectedFile,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(file) = self.selected_file().cloned() {
            if matches!(self.diff_scope, DiffScope::Staged | DiffScope::All) && file.can_unstage() {
                self.unstage_file_item(file, cx);
            }
        }
    }

    fn on_toggle_split(&mut self, _: &ToggleSplitMode, _: &mut Window, cx: &mut Context<Self>) {
        let next = match self.diff_mode {
            DiffMode::Split => DiffMode::Unified,
            DiffMode::Unified => DiffMode::Split,
        };
        self.set_mode(next, cx);
    }

    fn on_toggle_soft_wrap(&mut self, _: &ToggleSoftWrap, _: &mut Window, cx: &mut Context<Self>) {
        self.toggle_soft_wrap(cx);
    }

    fn on_toggle_show_whitespace(
        &mut self,
        _: &ToggleShowWhitespace,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.toggle_show_whitespace(cx);
    }

    fn on_toggle_ignore_whitespace(
        &mut self,
        _: &ToggleIgnoreWhitespace,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.toggle_ignore_whitespace(cx);
    }

    fn on_expand_context(&mut self, _: &ExpandContext, _: &mut Window, cx: &mut Context<Self>) {
        self.expand_context(cx);
    }

    fn on_toggle_notes(&mut self, _: &ToggleNotesPanel, window: &mut Window, cx: &mut Context<Self>) {
        self.show_notes_panel = !self.show_notes_panel;
        if self.show_notes_panel {
            self.note_input.read(cx).focus_handle(cx).focus(window);
        } else {
            self.focus.focus(window);
        }
        cx.notify();
    }

    fn on_toggle_shortcuts(&mut self, _: &ToggleShortcuts, _: &mut Window, cx: &mut Context<Self>) {
        self.tab_context_menu = None;
        self.repo_context_menu = None;
        self.file_context_menu = None;
        self.show_view_options_popover = false;
        self.show_shortcuts_popover = !self.show_shortcuts_popover;
        cx.notify();
    }

    fn on_copy_ai_review(&mut self, _: &CopyAiReview, _: &mut Window, cx: &mut Context<Self>) {
        self.copy_ai_review_markdown(cx);
    }

    fn on_open_editor(&mut self, _: &OpenInEditor, _: &mut Window, cx: &mut Context<Self>) {
        self.open_selected_in_editor(cx);
    }

    fn on_font_up(&mut self, _: &FontSizeUp, _: &mut Window, cx: &mut Context<Self>) {
        self.font_size = (self.font_size + 1.0).min(18.0);
        cx.notify();
    }

    fn on_font_down(&mut self, _: &FontSizeDown, _: &mut Window, cx: &mut Context<Self>) {
        self.font_size = (self.font_size - 1.0).max(10.0);
        cx.notify();
    }

    fn on_font_reset(&mut self, _: &FontSizeReset, _: &mut Window, cx: &mut Context<Self>) {
        self.font_size = 12.0;
        cx.notify();
    }

    fn on_scroll_left(&mut self, _: &ScrollLeft, _: &mut Window, cx: &mut Context<Self>) {
        self.horiz_offset = (self.horiz_offset - 80.0).max(0.0);
        cx.notify();
    }

    fn on_scroll_right(&mut self, _: &ScrollRight, _: &mut Window, cx: &mut Context<Self>) {
        let max_off = self.max_horiz_offset();
        self.horiz_offset = (self.horiz_offset + 80.0).min(max_off);
        cx.notify();
    }

    fn on_scroll_horiz_reset(
        &mut self,
        _: &ScrollHorizReset,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.horiz_offset = 0.0;
        cx.notify();
    }

    fn on_open_tab_launcher(
        &mut self,
        _: &OpenTabLauncher,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_launcher(LauncherTab::AutoMatch, window, cx);
    }

    fn on_close_active_tab(
        &mut self,
        _: &CloseActiveTab,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.open_tabs.len() > 1 {
            let idx = self.active_tab_idx;
            self.close_tab(idx, cx);
        } else {
            window.remove_window();
        }
    }

    fn on_next_tab(&mut self, _: &NextTab, _: &mut Window, cx: &mut Context<Self>) {
        if self.open_tabs.len() > 1 {
            let next = (self.active_tab_idx + 1) % self.open_tabs.len();
            self.activate_tab(next, cx);
        }
    }

    fn on_prev_tab(&mut self, _: &PrevTab, _: &mut Window, cx: &mut Context<Self>) {
        if self.open_tabs.len() > 1 {
            let prev = (self.active_tab_idx + self.open_tabs.len() - 1) % self.open_tabs.len();
            self.activate_tab(prev, cx);
        }
    }

    fn select_tab_by_number(&mut self, num: usize, cx: &mut Context<Self>) {
        if self.open_tabs.is_empty() {
            return;
        }
        let target_idx = if num >= 9 {
            Some(self.open_tabs.len() - 1)
        } else {
            let idx = num.saturating_sub(1);
            (idx < self.open_tabs.len()).then_some(idx)
        };
        if let Some(idx) = target_idx {
            self.tab_context_menu = None;
            self.repo_context_menu = None;
            self.file_context_menu = None;
            self.activate_tab(idx, cx);
        }
    }

    fn on_select_tab_1(&mut self, _: &SelectTab1, _: &mut Window, cx: &mut Context<Self>) {
        self.select_tab_by_number(1, cx);
    }
    fn on_select_tab_2(&mut self, _: &SelectTab2, _: &mut Window, cx: &mut Context<Self>) {
        self.select_tab_by_number(2, cx);
    }
    fn on_select_tab_3(&mut self, _: &SelectTab3, _: &mut Window, cx: &mut Context<Self>) {
        self.select_tab_by_number(3, cx);
    }
    fn on_select_tab_4(&mut self, _: &SelectTab4, _: &mut Window, cx: &mut Context<Self>) {
        self.select_tab_by_number(4, cx);
    }
    fn on_select_tab_5(&mut self, _: &SelectTab5, _: &mut Window, cx: &mut Context<Self>) {
        self.select_tab_by_number(5, cx);
    }
    fn on_select_tab_6(&mut self, _: &SelectTab6, _: &mut Window, cx: &mut Context<Self>) {
        self.select_tab_by_number(6, cx);
    }
    fn on_select_tab_7(&mut self, _: &SelectTab7, _: &mut Window, cx: &mut Context<Self>) {
        self.select_tab_by_number(7, cx);
    }
    fn on_select_tab_8(&mut self, _: &SelectTab8, _: &mut Window, cx: &mut Context<Self>) {
        self.select_tab_by_number(8, cx);
    }
    fn on_select_tab_9(&mut self, _: &SelectTab9, _: &mut Window, cx: &mut Context<Self>) {
        self.select_tab_by_number(9, cx);
    }

    pub fn open_preferences_tab(
        &mut self,
        tab: PreferencesTab,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.show_launcher = false;
        self.preferences_tab = tab;
        self.show_preferences = true;
        if tab == PreferencesTab::AutoMatch {
            self.prepare_auto_match_prefs(window, cx);
        }
        cx.notify();
    }

    pub fn prepare_auto_match_prefs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.recompute_rule_hit_counts();
        if self.editing_rule_id.is_none()
            && let Some(first) = self.store.auto_match_rules.first().cloned()
        {
            self.load_rule_into_editor(&first, window, cx);
        } else {
            self.refresh_rule_editor_preview(cx);
        }
    }

    pub fn recompute_rule_hit_counts(&mut self) {
        self.rule_hit_counts.clear();
        for rule in &self.store.auto_match_rules {
            let res = preview_rule_matches(rule);
            self.rule_hit_counts
                .insert(rule.id.clone(), (res.batch_count, res.repo_count));
        }
    }

    pub fn load_rule_into_editor(
        &mut self,
        rule: &crate::model::AutoMatchRule,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.editing_rule_id = Some(rule.id.clone());
        self.rule_name_input
            .update(cx, |s, cx| s.set_value(rule.name.clone(), window, cx));
        self.rule_template_input
            .update(cx, |s, cx| s.set_value(rule.template.clone(), window, cx));
        let excl = rule.exclude_patterns.join(", ");
        self.rule_exclude_input
            .update(cx, |s, cx| s.set_value(excl, window, cx));
        self.rule_prefix_input
            .update(cx, |s, cx| s.set_value(rule.display_prefix.clone(), window, cx));
        self.refresh_rule_editor_preview(cx);
        cx.notify();
    }

    pub fn start_new_rule_draft(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.editing_rule_id = None;
        self.rule_name_input
            .update(cx, |s, cx| s.set_value("", window, cx));
        self.rule_template_input.update(cx, |s, cx| {
            s.set_value("~/Workspace/{repo}/{iteration}", window, cx);
        });
        self.rule_exclude_input
            .update(cx, |s, cx| s.set_value("", window, cx));
        self.rule_prefix_input
            .update(cx, |s, cx| s.set_value("", window, cx));
        self.refresh_rule_editor_preview(cx);
        self.rule_template_input
            .read(cx)
            .focus_handle(cx)
            .focus(window);
        cx.notify();
    }

    pub fn insert_rule_variable(
        &mut self,
        token: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let cur = self.rule_template_input.read(cx).value().to_string();
        let trimmed = cur.trim_end();
        let next = if trimmed.is_empty() {
            format!("~/{token}")
        } else if trimmed.ends_with('/') {
            format!("{trimmed}{token}")
        } else {
            format!("{trimmed}/{token}")
        };
        self.rule_template_input
            .update(cx, |s, cx| s.set_value(next, window, cx));
        self.refresh_rule_editor_preview(cx);
        self.rule_template_input
            .read(cx)
            .focus_handle(cx)
            .focus(window);
        cx.notify();
    }

    pub fn apply_rule_preset(
        &mut self,
        template: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.rule_template_input
            .update(cx, |s, cx| s.set_value(template.to_string(), window, cx));
        self.refresh_rule_editor_preview(cx);
        cx.notify();
    }

    pub fn browse_folder_for_rule(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let current_tpl = self.rule_template_input.read(cx).value().to_string();
        let rx = cx.prompt_for_paths(gpui::PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(t("Select base directory for auto-match rule").into()),
        });
        let task = cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await
                && let Some(dir) = paths.into_iter().next()
            {
                let base = shorten_home(&dir);
                let suffix = if let Some(idx) = current_tpl.find("/{") {
                    current_tpl[idx..].to_string()
                } else if let Some(idx) = current_tpl.find("/*") {
                    current_tpl[idx..].to_string()
                } else {
                    "/{repo}/{iteration}".to_string()
                };
                let new_tpl = format!("{}{}", base.trim_end_matches('/'), suffix);
                let _ = this.update_in(cx, |this, window, cx| {
                    this.rule_template_input
                        .update(cx, |s, cx| s.set_value(new_tpl, window, cx));
                    this.refresh_rule_editor_preview(cx);
                    cx.notify();
                });
            }
        });
        self._dir_scan_task = Some(task);
    }

    pub fn build_draft_rule(&self, cx: &App) -> crate::model::AutoMatchRule {
        let template = self.rule_template_input.read(cx).value().trim().to_string();
        let raw_name = self.rule_name_input.read(cx).value().trim().to_string();
        let name = if raw_name.is_empty() {
            template
                .split('/')
                .find(|s| !s.is_empty() && *s != "~" && !s.starts_with('{') && *s != "*")
                .unwrap_or("Custom Rule")
                .to_string()
        } else {
            raw_name
        };
        let exclude_patterns = parse_exclude_list(&self.rule_exclude_input.read(cx).value());
        let display_prefix = self.rule_prefix_input.read(cx).value().trim().to_string();
        let id = self.editing_rule_id.clone().unwrap_or_else(|| {
            format!(
                "rule-{}",
                chrono::Utc::now().timestamp_millis()
            )
        });
        let enabled = self
            .editing_rule_id
            .as_ref()
            .and_then(|eid| self.store.auto_match_rules.iter().find(|r| &r.id == eid))
            .map(|r| r.enabled)
            .unwrap_or(true);
        crate::model::AutoMatchRule {
            id,
            name,
            template,
            enabled,
            exclude_patterns,
            display_prefix,
        }
    }

    pub fn refresh_rule_editor_preview(&mut self, cx: &mut Context<Self>) {
        let draft = self.build_draft_rule(cx);
        self.rule_preview = preview_rule_matches(&draft);
        cx.notify();
    }

    pub fn save_editing_rule(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let draft = self.build_draft_rule(cx);
        let preview = preview_rule_matches(&draft);
        if !preview.valid {
            self.rule_preview = preview;
            if let Some(err) = &self.rule_preview.error {
                self.set_toast(err.clone(), cx);
            }
            cx.notify();
            return;
        }
        let saved_id = draft.id.clone();
        self.store.upsert_auto_match_rule(draft.clone());
        self.editing_rule_id = Some(saved_id);
        self.recompute_rule_hit_counts();
        self.load_rule_into_editor(&draft, window, cx);
        self.start_initial_scan(cx);
        self.set_toast(t("Saved auto-match rule"), cx);
    }

    pub fn toggle_rule_enabled(&mut self, rule_id: &str, cx: &mut Context<Self>) {
        self.store.toggle_auto_match_rule(rule_id);
        self.recompute_rule_hit_counts();
        self.start_initial_scan(cx);
        cx.notify();
    }

    pub fn delete_rule_by_id(
        &mut self,
        rule_id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.store.delete_auto_match_rule(rule_id);
        if self.editing_rule_id.as_deref() == Some(rule_id) {
            self.editing_rule_id = None;
        }
        self.prepare_auto_match_prefs(window, cx);
        self.start_initial_scan(cx);
        self.set_toast(t("Deleted auto-match rule"), cx);
    }

    pub fn reset_rules_to_default(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.store.reset_auto_match_rules();
        self.editing_rule_id = None;
        self.prepare_auto_match_prefs(window, cx);
        self.start_initial_scan(cx);
        self.set_toast(t("Restored default auto-match rules"), cx);
    }

    pub fn active_rules_summary(&self) -> String {
        let enabled: Vec<&crate::model::AutoMatchRule> = self
            .store
            .auto_match_rules
            .iter()
            .filter(|r| r.enabled)
            .collect();
        match enabled.as_slice() {
            [] => t("Configure auto-match rules").to_string(),
            [only] => only.template.clone(),
            [first, rest @ ..] => format!("{} +{}", first.template, rest.len()),
        }
    }

    fn on_open_preferences(
        &mut self,
        _: &OpenPreferences,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.show_launcher = false;
        self.show_preferences = !self.show_preferences;
        if self.show_preferences && self.preferences_tab == PreferencesTab::AutoMatch {
            self.prepare_auto_match_prefs(window, cx);
        }
        cx.notify();
    }

    fn on_check_for_updates(
        &mut self,
        _: &CheckForUpdates,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.show_launcher = false;
        self.preferences_tab = PreferencesTab::Updates;
        self.show_preferences = true;
        if self.updater.read(cx).status.can_check {
            self.updater.update(cx, |u, cx| u.check(cx));
        }
        cx.notify();
    }

    fn on_close_overlay(&mut self, _: &CloseOverlay, window: &mut Window, cx: &mut Context<Self>) {
        if self.discard_confirm.is_some()
            || self.show_launcher
            || self.show_notes_panel
            || self.show_preferences
            || self.tab_context_menu.is_some()
            || self.repo_context_menu.is_some()
            || self.dir_context_menu.is_some()
            || self.file_context_menu.is_some()
            || self.diff_context_menu.is_some()
            || self.show_shortcuts_popover
            || self.show_view_options_popover
            || !self.selected_diff_lines.is_empty()
        {
            self.discard_confirm = None;
            self.show_launcher = false;
            self.show_notes_panel = false;
            self.show_preferences = false;
            self.dismiss_context_menus();
            self.selected_diff_lines.clear();
            self.diff_selection_anchor = None;
        }
        self.focus.focus(window);
        cx.notify();
    }

    pub fn render_sidebar_toggle_btn(&self, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("btn-toggle-sidebar")
            .h(px(24.0))
            .w(px(26.0))
            .flex_shrink_0()
            .rounded(px(6.0))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .bg(gpui::transparent_black())
            .border_1()
            .border_color(gpui::transparent_black())
            .hover(|s| {
                s.bg(Palette::control_hover())
                    .border_color(Palette::border_strong())
            })
            .on_click(cx.listener(|this, _, _, cx| {
                this.sidebar_collapsed = !this.sidebar_collapsed;
                cx.notify();
            }))
            .child(
                svg()
                    .path("icons/sidebar.svg")
                    .size(px(14.0))
                    .text_color(if !self.sidebar_collapsed {
                        Palette::text_muted()
                    } else {
                        Palette::text_primary()
                    }),
            )
    }

    fn render_pane_tabbar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let batch = self.active_batch();
        let scope = self.diff_scope;

        let (rev_done, rev_total) = self.review_progress();
        let rev_pct = if rev_total == 0 {
            0.0
        } else {
            (rev_done as f32 / rev_total as f32).clamp(0.0, 1.0)
        };
        let notes_count = batch
            .map(|b| self.store.comments_for_batch(&b.id).len())
            .unwrap_or(0);

        let tabs_and_plus = div()
            .flex_1()
            .min_w_0()
            .flex()
            .items_center()
            .gap(px(5.0))
            .overflow_hidden()
            .when(self.sidebar_collapsed, |el| {
                el.child(self.render_sidebar_toggle_btn(cx)).child(
                    div()
                        .w(px(1.0))
                        .h(px(16.0))
                        .bg(Palette::border_strong())
                        .flex_shrink_0()
                        .mx(px(2.0)),
                )
            })
            // Open Batch / Group Tabs
            .child(
                div()
                    .id("titlebar-tabs")
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .min_w_0()
                    .overflow_hidden()
                    .children(self.open_tabs.iter().enumerate().map(|(tab_ix, spec)| {
                        let is_active = tab_ix == self.active_tab_idx;
                        let resolved = self
                            .resolve_tab_batch_idx(spec)
                            .and_then(|bi| self.batches.get(bi));

                        let (label, meta, is_group, has_dirty) = match (spec, resolved) {
                            (TabSpec::CustomGroup { .. }, Some(b)) => (
                                b.display_name.clone(),
                                format!(
                                    "{}/{}",
                                    b.dirty_repo_count(scope),
                                    b.total_repo_count()
                                ),
                                true,
                                b.dirty_repo_count(scope) > 0,
                            ),
                            (TabSpec::AutoBatch { .. }, Some(b)) => (
                                b.display_name.to_uppercase(),
                                format!(
                                    "{}/{}",
                                    b.dirty_repo_count(scope),
                                    b.total_repo_count()
                                ),
                                false,
                                b.dirty_repo_count(scope) > 0,
                            ),
                            (_, Some(b)) => (
                                b.display_name.clone(),
                                format!(
                                    "{}/{}",
                                    b.dirty_repo_count(scope),
                                    b.total_repo_count()
                                ),
                                false,
                                b.dirty_repo_count(scope) > 0,
                            ),
                            (TabSpec::AutoBatch { batch_id }, None) => {
                                (batch_id.to_uppercase(), String::new(), false, false)
                            }
                            (TabSpec::CustomGroup { group_id }, None) => {
                                (group_id.clone(), String::new(), true, false)
                            }
                            (TabSpec::CliCustom, None) => {
                                (t("Custom").to_string(), String::new(), true, false)
                            }
                        };

                        div()
                            .id(SharedString::from(format!("tab-pill-{tab_ix}")))
                            .h(px(26.0))
                            .max_w(px(200.0))
                            .px(px(10.0))
                            .rounded(px(6.5))
                            .cursor_pointer()
                            .bg(if is_active {
                                Palette::chip_active_bg()
                            } else {
                                gpui::transparent_black()
                            })
                            .border_1()
                            .border_color(if is_active {
                                Palette::chip_active_border()
                            } else {
                                gpui::transparent_black()
                            })
                            .hover(|s| {
                                s.bg(if is_active {
                                    Palette::chip_active_bg()
                                } else {
                                    Palette::row_hover()
                                })
                            })
                            .flex()
                            .items_center()
                            .gap(px(5.0))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.tab_context_menu = None;
                                this.activate_tab(tab_ix, cx);
                            }))
                            .on_mouse_down(
                                MouseButton::Right,
                                cx.listener(move |this, ev: &MouseDownEvent, _, cx| {
                                    cx.stop_propagation();
                                    this.repo_context_menu = None;
                                    this.file_context_menu = None;
                                    this.show_shortcuts_popover = false;
                                    this.tab_context_menu = Some((tab_ix, ev.position));
                                    cx.notify();
                                }),
                            )
                            .on_mouse_down(
                                MouseButton::Middle,
                                cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.tab_context_menu = None;
                                    this.close_tab(tab_ix, cx);
                                }),
                            )
                            .child(if is_group {
                                div()
                                    .text_size(px(10.0))
                                    .flex_shrink_0()
                                    .text_color(if has_dirty {
                                        Palette::accent_text()
                                    } else {
                                        Palette::text_dim()
                                    })
                                    .child("◈")
                                    .into_any_element()
                            } else {
                                div()
                                    .w(px(6.0))
                                    .h(px(6.0))
                                    .rounded_full()
                                    .flex_shrink_0()
                                    .bg(if has_dirty {
                                        Palette::add_text()
                                    } else {
                                        Palette::text_dim()
                                    })
                                    .into_any_element()
                            })
                            .child(
                                div()
                                    .text_size(px(11.5))
                                    .font_weight(if is_active {
                                        gpui::FontWeight::SEMIBOLD
                                    } else {
                                        gpui::FontWeight::MEDIUM
                                    })
                                    .text_color(if is_active {
                                        Palette::chip_active_text()
                                    } else {
                                        Palette::text_muted()
                                    })
                                    .truncate()
                                    .child(label),
                            )
                            .when(!meta.is_empty(), |el| {
                                el.child(
                                    div()
                                        .font_family("Menlo")
                                        .text_size(px(9.5))
                                        .text_color(Palette::text_dim())
                                        .flex_shrink_0()
                                        .child(meta),
                                )
                            })
                    })),
            )
            // [+] New Tab / Group button
            .child(
                div()
                    .id("btn-new-tab")
                    .h(px(24.0))
                    .w(px(24.0))
                    .flex_shrink_0()
                    .rounded(px(6.0))
                    .bg(if self.show_launcher {
                        Palette::chip_active_bg()
                    } else {
                        gpui::transparent_black()
                    })
                    .border_1()
                    .border_color(if self.show_launcher {
                        Palette::chip_active_border()
                    } else {
                        Palette::border()
                    })
                    .hover(|s| s.bg(Palette::control_hover()))
                    .cursor_pointer()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(14.0))
                    .text_color(if self.show_launcher {
                        Palette::chip_active_text()
                    } else {
                        Palette::text_muted()
                    })
                    .on_click(cx.listener(|this, _, window, cx| {
                        if this.show_launcher {
                            this.show_launcher = false;
                            this.focus.focus(window);
                            cx.notify();
                        } else {
                            this.open_launcher(LauncherTab::AutoMatch, window, cx);
                        }
                    }))
                    .child("+"),
            );

        let right_controls = div()
            .flex()
            .items_center()
            .gap(px(7.0))
            .flex_shrink_0()
            // Progress bar
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(5.0))
                    .child(
                        div()
                            .w(px(38.0))
                            .h(px(5.0))
                            .rounded_full()
                            .bg(Palette::control_bg())
                            .overflow_hidden()
                            .child(
                                div()
                                    .h_full()
                                    .w(px(38.0 * rev_pct))
                                    .rounded_full()
                                    .bg(if rev_total > 0 && rev_done == rev_total {
                                        Palette::add_text()
                                    } else {
                                        Palette::accent()
                                    }),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(10.5))
                            .text_color(Palette::text_muted())
                            .child(format!("{rev_done}/{rev_total}")),
                    ),
            )
            // Diff View Options icon button (Sliders — opens Split/Unified, Soft Wrap, Whitespace popover)
            .child({
                let tip_label = t("Diff View Options");
                div()
                    .id("btn-view-options")
                    .h(px(24.0))
                    .w(px(24.0))
                    .rounded(px(6.0))
                    .bg(if self.show_view_options_popover {
                        Palette::seg_active_bg()
                    } else {
                        gpui::transparent_black()
                    })
                    .border_1()
                    .border_color(if self.show_view_options_popover {
                        Palette::seg_active_border()
                    } else {
                        gpui::transparent_black()
                    })
                    .hover(|s| {
                        if self.show_view_options_popover {
                            s
                        } else {
                            s.bg(Palette::control_hover())
                        }
                    })
                    .cursor_pointer()
                    .flex()
                    .items_center()
                    .justify_center()
                    .tooltip(move |window, cx| Tooltip::new(tip_label).build(window, cx))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.tab_context_menu = None;
                        this.repo_context_menu = None;
                        this.file_context_menu = None;
                        this.show_shortcuts_popover = false;
                        this.show_view_options_popover = !this.show_view_options_popover;
                        cx.notify();
                    }))
                    .child(
                        svg()
                            .path("icons/sliders.svg")
                            .size(px(13.5))
                            .text_color(if self.show_view_options_popover {
                                Palette::seg_active_text()
                            } else {
                                Palette::text_muted()
                            }),
                    )
            })
            // AI Review Notes icon button (matching clean icon style, with accent dot when notes exist)
            .child(
                div()
                    .id("btn-ai-notes")
                    .relative()
                    .h(px(24.0))
                    .w(px(24.0))
                    .rounded(px(6.0))
                    .bg(if self.show_notes_panel {
                        Palette::seg_active_bg()
                    } else {
                        gpui::transparent_black()
                    })
                    .border_1()
                    .border_color(if self.show_notes_panel {
                        Palette::seg_active_border()
                    } else {
                        gpui::transparent_black()
                    })
                    .hover(|s| {
                        if self.show_notes_panel {
                            s
                        } else {
                            s.bg(Palette::control_hover())
                        }
                    })
                    .cursor_pointer()
                    .flex()
                    .items_center()
                    .justify_center()
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.show_notes_panel = !this.show_notes_panel;
                        if this.show_notes_panel {
                            this.note_input.read(cx).focus_handle(cx).focus(window);
                        }
                        cx.notify();
                    }))
                    .child(
                        svg()
                            .path("icons/notes.svg")
                            .size(px(13.5))
                            .text_color(if self.show_notes_panel || notes_count > 0 {
                                Palette::seg_active_text()
                            } else {
                                Palette::text_muted()
                            }),
                    )
                    .when(notes_count > 0, |el| {
                        el.child(
                            div()
                                .absolute()
                                .top(px(3.0))
                                .right(px(3.0))
                                .w(px(5.0))
                                .h(px(5.0))
                                .rounded_full()
                                .bg(Palette::accent()),
                        )
                    }),
            );

        div()
            .h(px(38.0))
            .w_full()
            .flex_shrink_0()
            .bg(Palette::titlebar_bg())
            .border_b_1()
            .border_color(Palette::border())
            .pl(px(if self.sidebar_collapsed { 78.0 } else { 10.0 }))
            .pr(px(10.0))
            .flex()
            .items_center()
            .justify_between()
            .gap(px(8.0))
            .child(tabs_and_plus)
            .child(right_controls)
    }

    fn render_view_options_popover(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let render_switch = |on: bool| {
            div()
                .w(px(28.0))
                .h(px(16.0))
                .px(px(2.0))
                .rounded_full()
                .flex_shrink_0()
                .flex()
                .items_center()
                .bg(if on {
                    Palette::accent()
                } else {
                    Palette::control_bg()
                })
                .border_1()
                .border_color(if on {
                    Palette::accent_soft_border()
                } else {
                    Palette::border_strong()
                })
                .when(on, |el| el.justify_end())
                .when(!on, |el| el.justify_start())
                .child(
                    div()
                        .w(px(11.0))
                        .h(px(11.0))
                        .rounded_full()
                        .bg(if on {
                            gpui::white()
                        } else {
                            Palette::text_muted()
                        }),
                )
        };

        let render_mode_seg = |mode: DiffMode, icon_path: &'static str, label: &'static str| {
            let active = self.diff_mode == mode;
            let id = match mode {
                DiffMode::Unified => "view-opt-unified",
                DiffMode::Split => "view-opt-split",
            };
            div()
                .id(id)
                .flex_1()
                .h(px(26.0))
                .rounded(px(5.0))
                .cursor_pointer()
                .flex()
                .items_center()
                .justify_center()
                .gap(px(5.0))
                .text_size(px(11.5))
                .when(active, |el| el.font_weight(gpui::FontWeight::MEDIUM))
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
                .text_color(if active {
                    Palette::seg_active_text()
                } else {
                    Palette::text_secondary()
                })
                .hover(|s| {
                    if active {
                        s
                    } else {
                        s.bg(Palette::row_hover()).text_color(Palette::text_primary())
                    }
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.set_mode(mode, cx);
                }))
                .child(
                    svg()
                        .path(icon_path)
                        .size(px(12.5))
                        .flex_shrink_0()
                        .text_color(if active {
                            Palette::seg_active_text()
                        } else {
                            Palette::text_muted()
                        }),
                )
                .child(label)
        };

        div()
            .id("view-options-popover-backdrop")
            .occlude()
            .absolute()
            .top_0()
            .left_0()
            .right_0()
            .bottom_0()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.show_view_options_popover = false;
                    cx.notify();
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, _, _, cx| {
                    this.show_view_options_popover = false;
                    cx.notify();
                }),
            )
            .child(
                div()
                    .id("view-options-popover")
                    .absolute()
                    .top(px(40.0))
                    .right(px(36.0))
                    .w(px(252.0))
                    .p(px(8.0))
                    .rounded(px(9.0))
                    .bg(Palette::popover_bg())
                    .border_1()
                    .border_color(Palette::border_strong())
                    .shadow_lg()
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| {
                        cx.stop_propagation();
                    })
                    .on_mouse_down(MouseButton::Right, |_, _, cx| {
                        cx.stop_propagation();
                    })
                    // Layout header + S shortcut
                    .child(
                        div()
                            .px(px(6.0))
                            .pt(px(2.0))
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_size(px(10.5))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(Palette::text_dim())
                                    .child(t("Diff Layout")),
                            )
                            .child(
                                div()
                                    .font_family("Menlo")
                                    .text_size(px(10.0))
                                    .text_color(Palette::text_dim())
                                    .child("S"),
                            ),
                    )
                    // Unified / Split segmented control
                    .child(
                        div()
                            .p(px(2.0))
                            .rounded(px(7.0))
                            .bg(Palette::pill_track_bg())
                            .border_1()
                            .border_color(Palette::border())
                            .flex()
                            .items_center()
                            .gap(px(3.0))
                            .child(render_mode_seg(
                                DiffMode::Unified,
                                "icons/diff-unified.svg",
                                t("Unified"),
                            ))
                            .child(render_mode_seg(
                                DiffMode::Split,
                                "icons/diff-split.svg",
                                t("Split"),
                            )),
                    )
                    // Divider
                    .child(
                        div()
                            .h(px(1.0))
                            .mx(px(4.0))
                            .my(px(2.0))
                            .bg(Palette::border_subtle()),
                    )
                    // Soft Wrap toggle
                    .child(
                        div()
                            .id("view-opt-soft-wrap")
                            .px(px(7.0))
                            .py(px(6.0))
                            .rounded(px(6.0))
                            .cursor_pointer()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(8.0))
                            .hover(|s| s.bg(Palette::row_hover()))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.toggle_soft_wrap(cx);
                            }))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.0))
                                    .child(
                                        svg()
                                            .path("icons/wrap-text.svg")
                                            .size(px(13.0))
                                            .flex_shrink_0()
                                            .text_color(if self.soft_wrap {
                                                Palette::accent_text()
                                            } else {
                                                Palette::text_muted()
                                            }),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .flex_col()
                                            .min_w_0()
                                            .child(
                                                div()
                                                    .text_size(px(12.0))
                                                    .text_color(Palette::text_primary())
                                                    .child(t("Soft Wrap")),
                                            )
                                            .child(
                                                div()
                                                    .text_size(px(10.0))
                                                    .text_color(Palette::text_dim())
                                                    .truncate()
                                                    .child(t("Wrap long lines without horizontal scroll")),
                                            ),
                                    ),
                            )
                            .child(render_switch(self.soft_wrap)),
                    )
                    // Show Whitespace toggle
                    .child(
                        div()
                            .id("view-opt-show-ws")
                            .px(px(7.0))
                            .py(px(6.0))
                            .rounded(px(6.0))
                            .cursor_pointer()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(8.0))
                            .hover(|s| s.bg(Palette::row_hover()))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.toggle_show_whitespace(cx);
                            }))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.0))
                                    .child(
                                        svg()
                                            .path("icons/whitespace.svg")
                                            .size(px(13.0))
                                            .flex_shrink_0()
                                            .text_color(if self.show_whitespace {
                                                Palette::accent_text()
                                            } else {
                                                Palette::text_muted()
                                            }),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .flex_col()
                                            .min_w_0()
                                            .child(
                                                div()
                                                    .text_size(px(12.0))
                                                    .text_color(Palette::text_primary())
                                                    .child(t("Show Whitespace")),
                                            )
                                            .child(
                                                div()
                                                    .text_size(px(10.0))
                                                    .text_color(Palette::text_dim())
                                                    .truncate()
                                                    .child(t("Render spaces ·, tabs → & trailing spaces")),
                                            ),
                                    ),
                            )
                            .child(render_switch(self.show_whitespace)),
                    )
                    // Ignore Whitespace Changes toggle
                    .child(
                        div()
                            .id("view-opt-ignore-ws")
                            .px(px(7.0))
                            .py(px(6.0))
                            .rounded(px(6.0))
                            .cursor_pointer()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(8.0))
                            .hover(|s| s.bg(Palette::row_hover()))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.toggle_ignore_whitespace(cx);
                            }))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.0))
                                    .child(
                                        svg()
                                            .path("icons/ignore-whitespace.svg")
                                            .size(px(13.0))
                                            .flex_shrink_0()
                                            .text_color(if self.ignore_whitespace {
                                                Palette::accent_text()
                                            } else {
                                                Palette::text_muted()
                                            }),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .flex_col()
                                            .min_w_0()
                                            .child(
                                                div()
                                                    .text_size(px(12.0))
                                                    .text_color(Palette::text_primary())
                                                    .child(t("Ignore Whitespace")),
                                            )
                                            .child(
                                                div()
                                                    .text_size(px(10.0))
                                                    .text_color(Palette::text_dim())
                                                    .truncate()
                                                    .child(t("Hide indentation-only diffs (git diff -w)")),
                                            ),
                                    ),
                            )
                            .child(render_switch(self.ignore_whitespace)),
                    ),
            )
    }

    fn render_notes_drawer(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let batch_id = self
            .active_batch()
            .map(|b| b.id.clone())
            .unwrap_or_default();
        let comments: Vec<ReviewComment> = self
            .store
            .comments_for_batch(&batch_id)
            .into_iter()
            .cloned()
            .collect();

        let target_label = match (self.selected_file(), self.selected_line_no) {
            (Some(f), Some(ln)) => format!("{}/{}:{}", f.key.repo_name, f.key.rel_path, ln),
            (Some(f), None) => format!("{}/{}", f.key.repo_name, f.key.rel_path),
            (None, _) => t("Select a file to attach a note").to_string(),
        };

        div()
            .w(px(320.0))
            .h_full()
            .bg(Palette::sidebar_bg())
            .border_l_1()
            .border_color(Palette::border())
            .flex()
            .flex_col()
            .child(
                div()
                    .h(px(36.0))
                    .px(px(12.0))
                    .border_b_1()
                    .border_color(Palette::border())
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(12.0))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(Palette::text_primary())
                            .child(if is_zh() {
                                format!("AI 审阅备注 ({})", comments.len())
                            } else {
                                format!("AI Review Notes ({})", comments.len())
                            }),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .id("btn-copy-ai-md")
                                    .h(px(22.0))
                                    .px(px(8.0))
                                    .rounded(px(5.0))
                                    .bg(Palette::chip_active_bg())
                                    .border_1()
                                    .border_color(Palette::chip_active_border())
                                    .cursor_pointer()
                                    .flex()
                                    .items_center()
                                    .gap(px(4.0))
                                    .text_size(px(10.5))
                                    .text_color(Palette::chip_active_text())
                                    .hover(|s| s.bg(Palette::row_selected()))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.copy_ai_review_markdown(cx);
                                    }))
                                    .child(
                                        svg()
                                            .path("icons/copy.svg")
                                            .size(px(11.0))
                                            .text_color(Palette::chip_active_text()),
                                    )
                                    .child(t("Copy MD")),
                            )
                            .child(
                                div()
                                    .id("btn-close-notes")
                                    .px(px(5.0))
                                    .text_size(px(12.0))
                                    .text_color(Palette::text_muted())
                                    .cursor_pointer()
                                    .hover(|s| s.text_color(Palette::text_primary()))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.show_notes_panel = false;
                                        this.focus.focus(window);
                                        cx.notify();
                                    }))
                                    .child("×"),
                            ),
                    ),
            )
            // Add note composer
            .child(
                div()
                    .p(px(10.0))
                    .border_b_1()
                    .border_color(Palette::border_subtle())
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(
                        div()
                            .text_size(px(10.0))
                            .text_color(Palette::accent_text())
                            .truncate()
                            .child(if is_zh() {
                                format!("目标：{target_label}")
                            } else {
                                format!("Target: {target_label}")
                            }),
                    )
                    .child(
                        div()
                            .bg(Palette::input_bg())
                            .border_1()
                            .border_color(Palette::border_strong())
                            .rounded(px(6.0))
                            .px(px(6.0))
                            .py(px(3.0))
                            .child(
                                Input::new(&self.note_input)
                                    .appearance(false)
                                    .px_0()
                                    .text_size(px(12.0)),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .justify_end()
                            .child(
                                div()
                                    .id("btn-add-note")
                                    .h(px(22.0))
                                    .px(px(10.0))
                                    .rounded(px(5.0))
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
                                        this.submit_review_note(window, cx);
                                    }))
                                    .child(t("Add Note (↵)")),
                            ),
                    ),
            )
            // Existing comments list
            .child(
                div()
                    .id("notes-list-scroll")
                    .flex_1()
                    .overflow_y_scroll()
                    .p(px(8.0))
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .when(comments.is_empty(), |el| {
                        el.child(
                            div()
                                .p(px(12.0))
                                .text_size(px(11.0))
                                .text_color(Palette::text_dim())
                                .child(t("Click any diff line, jot down feedback, then click Copy MD to hand it back to AI.")),
                        )
                    })
                    .children(comments.into_iter().map(|c| {
                        let cid = c.id.clone();
                        let loc = match c.line_no {
                            Some(ln) => format!("{}/{}:{}", c.repo_name, c.rel_path, ln),
                            None => format!("{}/{}", c.repo_name, c.rel_path),
                        };
                        let jump_key = FileKey::new(c.repo_name.clone(), c.rel_path.clone());
                        div()
                            .p(px(8.0))
                            .rounded(px(6.0))
                            .bg(Palette::pill_track_bg())
                            .border_1()
                            .border_color(Palette::border())
                            .flex()
                            .flex_col()
                            .gap(px(4.0))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap(px(4.0))
                                    .child(
                                        div()
                                            .id(SharedString::from(format!("note-jump-{cid}")))
                                            .text_size(px(10.0))
                                            .text_color(Palette::accent_text())
                                            .truncate()
                                            .cursor_pointer()
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.select_file(jump_key.clone(), true, cx);
                                            }))
                                            .child(loc),
                                    )
                                    .child(
                                        div()
                                            .id(SharedString::from(format!("note-del-{cid}")))
                                            .text_size(px(11.0))
                                            .text_color(Palette::text_dim())
                                            .cursor_pointer()
                                            .hover(|s| s.text_color(Palette::del_text()))
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.delete_review_note(&cid, cx);
                                            }))
                                            .child("×"),
                                    ),
                            )
                            .child(
                                div()
                                    .text_size(px(11.5))
                                    .text_color(Palette::text_body())
                                    .child(c.body),
                            )
                    })),
            )
    }

    fn render_tab_context_menu(
        &self,
        tab_ix: usize,
        pos: Point<Pixels>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let spec = self.open_tabs.get(tab_ix).cloned();
        let custom_group = match &spec {
            Some(TabSpec::CustomGroup { group_id }) => self
                .store
                .custom_groups
                .iter()
                .find(|g| &g.id == group_id)
                .cloned(),
            _ => None,
        };
        let resolved_batch_idx = spec.as_ref().and_then(|s| self.resolve_tab_batch_idx(s));
        let is_custom_group = custom_group.is_some();

        let menu_width = px(188.0);
        let win_w = window.bounds().size.width;
        let left = pos
            .x
            .min((win_w - menu_width - px(8.0)).max(px(8.0)))
            .max(px(8.0));
        let top = pos.y.max(px(32.0));

        let group_for_edit = custom_group.clone();
        let group_id_for_del = custom_group.map(|g| g.id);

        div()
            .id("tab-context-menu-backdrop")
            .occlude()
            .absolute()
            .top_0()
            .left_0()
            .right_0()
            .bottom_0()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.tab_context_menu = None;
                    cx.notify();
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, _, _, cx| {
                    this.tab_context_menu = None;
                    cx.notify();
                }),
            )
            .child(
                div()
                    .id("tab-context-menu")
                    .absolute()
                    .left(left)
                    .top(top)
                    .w(menu_width)
                    .p(px(4.0))
                    .rounded(px(8.0))
                    .bg(Palette::popover_bg())
                    .border_1()
                    .border_color(Palette::border_strong())
                    .shadow_lg()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| {
                        cx.stop_propagation();
                    })
                    .on_mouse_down(MouseButton::Right, |_, _, cx| {
                        cx.stop_propagation();
                    })
                    // Edit action
                    .child(
                        div()
                            .id("ctx-tab-edit")
                            .h(px(28.0))
                            .px(px(10.0))
                            .rounded(px(5.0))
                            .cursor_pointer()
                            .flex()
                            .items_center()
                            .text_size(px(12.0))
                            .text_color(Palette::text_primary())
                            .hover(|s| s.bg(Palette::row_hover()))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.tab_context_menu = None;
                                if let Some(group) = group_for_edit.clone() {
                                    this.show_launcher = true;
                                    this.show_preferences = false;
                                    this.launcher_tab = LauncherTab::CustomGroup;
                                    this.load_group_into_draft(group, window, cx);
                                } else {
                                    this.edit_batch_as_custom_group(
                                        resolved_batch_idx,
                                        window,
                                        cx,
                                    );
                                }
                            }))
                            .child(if is_custom_group {
                                t("Edit Group")
                            } else {
                                t("Edit as Custom Group…")
                            }),
                    )
                    // Close tab (for custom groups, keeps the saved group intact)
                    .when(is_custom_group, |el| {
                        el.child(
                            div()
                                .id("ctx-tab-close-only")
                                .h(px(28.0))
                                .px(px(10.0))
                                .rounded(px(5.0))
                                .cursor_pointer()
                                .flex()
                                .items_center()
                                .justify_between()
                                .text_size(px(12.0))
                                .text_color(Palette::text_secondary())
                                .hover(|s| {
                                    s.bg(Palette::row_hover())
                                        .text_color(Palette::text_primary())
                                })
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.tab_context_menu = None;
                                    this.close_tab(tab_ix, cx);
                                }))
                                .child(t("Close Tab"))
                                .child(
                                    div()
                                        .font_family("Menlo")
                                        .text_size(px(10.0))
                                        .text_color(Palette::text_dim())
                                        .child("⌘W"),
                                ),
                        )
                    })
                    // Subtle separator
                    .child(
                        div()
                            .h(px(1.0))
                            .my(px(2.0))
                            .mx(px(6.0))
                            .bg(Palette::border_subtle()),
                    )
                    // Delete group (or close/remove tab for non-custom tabs)
                    .child(
                        div()
                            .id("ctx-tab-delete")
                            .h(px(28.0))
                            .px(px(10.0))
                            .rounded(px(5.0))
                            .cursor_pointer()
                            .flex()
                            .items_center()
                            .justify_between()
                            .text_size(px(12.0))
                            .text_color(Palette::del_text())
                            .hover(|s| s.bg(Palette::del_row_bg()))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.tab_context_menu = None;
                                if let Some(gid) = group_id_for_del.clone() {
                                    this.delete_custom_group(&gid, cx);
                                } else {
                                    this.close_tab(tab_ix, cx);
                                }
                            }))
                            .child(if is_custom_group {
                                t("Delete Group")
                            } else {
                                t("Close Tab")
                            })
                            .when(!is_custom_group, |el| {
                                el.child(
                                    div()
                                        .font_family("Menlo")
                                        .text_size(px(10.0))
                                        .text_color(Palette::text_dim())
                                        .child("⌘W"),
                                )
                            }),
                    ),
            )
    }

    fn render_repo_context_menu(
        &self,
        repo_name: String,
        repo_path: PathBuf,
        pos: Point<Pixels>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let is_fetching = self.fetching_repos.contains(&repo_path);
        let editor_label = self
            .store
            .external_editor
            .display_name(&self.store.custom_editor_command, is_zh());
        let open_editor_label = if is_zh() {
            if self.store.external_editor == ExternalEditor::System {
                "在外部编辑器中打开".to_string()
            } else {
                format!("在 {editor_label} 中打开")
            }
        } else if self.store.external_editor == ExternalEditor::System {
            "Open in External Editor".to_string()
        } else {
            format!("Open in {editor_label}")
        };

        let (repo_branch, has_unstaged, has_staged, can_discard_repo) = self
            .active_batch()
            .and_then(|b| b.repos.iter().find(|r| r.repo_name == repo_name))
            .map(|r| {
                let discardable = r.files.iter().any(|f| {
                    f.matches_scope(self.diff_scope)
                        && f.commit_hash.is_none()
                        && (f.is_unstaged || f.is_staged || f.is_untracked)
                });
                (
                    r.branch.clone(),
                    r.files.iter().any(|f| f.can_stage()),
                    r.files.iter().any(|f| f.can_unstage()),
                    discardable,
                )
            })
            .unwrap_or_else(|| (String::new(), false, false, false));
        let repo_stage_action: Option<bool> = match self.diff_scope {
            DiffScope::Unstaged if has_unstaged => Some(true),
            DiffScope::Staged if has_staged => Some(false),
            DiffScope::All if has_unstaged => Some(true),
            DiffScope::All if has_staged => Some(false),
            _ => None,
        };

        let can_remove_from_group = self.active_batch().is_some_and(|b| {
            matches!(
                b.origin,
                BatchOrigin::CustomGroup { .. } | BatchOrigin::CliPaths
            )
        });

        let menu_width = px(236.0);
        let mut est_h = 162.0;
        if repo_stage_action.is_some() {
            est_h += 30.0;
        }
        if can_discard_repo {
            est_h += 30.0;
        }
        if can_remove_from_group {
            est_h += 36.0;
        }
        let est_height = px(est_h);
        let win_w = window.bounds().size.width;
        let win_h = window.bounds().size.height;
        let left = pos
            .x
            .min((win_w - menu_width - px(8.0)).max(px(8.0)))
            .max(px(8.0));
        let top = pos
            .y
            .min((win_h - est_height - px(8.0)).max(px(32.0)))
            .max(px(32.0));

        let rn_fetch = repo_name.clone();
        let rp_fetch = repo_path.clone();
        let rn_stage = repo_name.clone();
        let rp_stage = repo_path.clone();
        let rn_discard = repo_name.clone();
        let rp_discard = repo_path.clone();
        let rn_open = repo_name.clone();
        let rp_open = repo_path.clone();
        let rp_finder = repo_path.clone();
        let rn_remove = repo_name.clone();
        let rp_remove = repo_path.clone();

        div()
            .id("repo-context-menu-backdrop")
            .occlude()
            .absolute()
            .top_0()
            .left_0()
            .right_0()
            .bottom_0()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.repo_context_menu = None;
                    cx.notify();
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, _, _, cx| {
                    this.repo_context_menu = None;
                    cx.notify();
                }),
            )
            .child(
                div()
                    .id("repo-context-menu")
                    .absolute()
                    .left(left)
                    .top(top)
                    .w(menu_width)
                    .p(px(4.0))
                    .rounded(px(8.0))
                    .bg(Palette::popover_bg())
                    .border_1()
                    .border_color(Palette::border_strong())
                    .shadow_lg()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| {
                        cx.stop_propagation();
                    })
                    .on_mouse_down(MouseButton::Right, |_, _, cx| {
                        cx.stop_propagation();
                    })
                    // Repo name + branch caption
                    .child(
                        div()
                            .px(px(10.0))
                            .py(px(4.0))
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .text_size(px(10.5))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(Palette::text_dim())
                                    .child(repo_name),
                            )
                            .when(!repo_branch.is_empty(), |el| {
                                el.child(
                                    div()
                                        .px(px(5.0))
                                        .py(px(0.5))
                                        .rounded(px(3.5))
                                        .bg(Palette::control_bg())
                                        .flex_shrink_0()
                                        .font_family("Menlo")
                                        .text_size(px(9.5))
                                        .text_color(Palette::accent_text())
                                        .child(format!("⎇ {repo_branch}")),
                                )
                            }),
                    )
                    // 1. Fetch remote status (single repo)
                    .child(
                        div()
                            .id("ctx-repo-fetch")
                            .h(px(28.0))
                            .px(px(10.0))
                            .rounded(px(5.0))
                            .cursor_pointer()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .text_size(px(12.0))
                            .text_color(if is_fetching {
                                Palette::text_muted()
                            } else {
                                Palette::text_primary()
                            })
                            .hover(|s| {
                                if is_fetching {
                                    s
                                } else {
                                    s.bg(Palette::row_hover())
                                }
                            })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.repo_context_menu = None;
                                if !is_fetching {
                                    this.trigger_fetch_repo(
                                        rn_fetch.clone(),
                                        rp_fetch.clone(),
                                        cx,
                                    );
                                } else {
                                    cx.notify();
                                }
                            }))
                            .child(
                                svg()
                                    .path("icons/refresh.svg")
                                    .size(px(12.0))
                                    .flex_shrink_0()
                                    .text_color(if is_fetching {
                                        Palette::accent_text()
                                    } else {
                                        Palette::text_muted()
                                    }),
                            )
                            .child(if is_fetching {
                                t("Fetching remote…")
                            } else {
                                t("Fetch Remote (git fetch)")
                            }),
                    )
                    // 1b. Stage / Unstage all changes in repo (moved from inline hover icon)
                    .when_some(repo_stage_action, |el, is_stage| {
                        el.child(
                            div()
                                .id("ctx-repo-stage-all")
                                .h(px(28.0))
                                .px(px(10.0))
                                .rounded(px(5.0))
                                .cursor_pointer()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .text_size(px(12.0))
                                .text_color(Palette::text_primary())
                                .hover(|s| s.bg(Palette::row_hover()))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.repo_context_menu = None;
                                    if is_stage {
                                        this.stage_repo_all(
                                            rn_stage.clone(),
                                            rp_stage.clone(),
                                            cx,
                                        );
                                    } else {
                                        this.unstage_repo_all(
                                            rn_stage.clone(),
                                            rp_stage.clone(),
                                            cx,
                                        );
                                    }
                                }))
                                .child(
                                    div()
                                        .w(px(12.0))
                                        .flex_shrink_0()
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .font_family("Menlo")
                                        .text_size(px(12.5))
                                        .font_weight(gpui::FontWeight::BOLD)
                                        .text_color(if is_stage {
                                            Palette::add_text()
                                        } else {
                                            Palette::text_muted()
                                        })
                                        .child(if is_stage { "+" } else { "−" }),
                                )
                                .child(if is_stage {
                                    t("Stage all in repo")
                                } else {
                                    t("Unstage all in repo")
                                }),
                        )
                    })
                    // 1c. Discard changes in repo (still inside Git group!)
                    .when(can_discard_repo, |el| {
                        el.child(
                            div()
                                .id("ctx-repo-discard-all")
                                .h(px(28.0))
                                .px(px(10.0))
                                .rounded(px(5.0))
                                .cursor_pointer()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .text_size(px(12.0))
                                .text_color(Palette::del_text())
                                .hover(|s| s.bg(Palette::del_row_bg()))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.repo_context_menu = None;
                                    this.prompt_discard_repo(
                                        &rn_discard,
                                        rp_discard.clone(),
                                        cx,
                                    );
                                }))
                                .child(
                                    div()
                                        .w(px(12.0))
                                        .flex_shrink_0()
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .font_family("Menlo")
                                        .text_size(px(12.0))
                                        .text_color(Palette::del_text())
                                        .child("↩"),
                                )
                                .child(t("Discard repo changes…")),
                        )
                    })
                    // Separator between Git actions and external tools
                    .child(
                        div()
                            .h(px(1.0))
                            .my(px(2.0))
                            .mx(px(6.0))
                            .bg(Palette::border_subtle()),
                    )
                    // 2. Open repo folder in configured external editor
                    .child(
                        div()
                            .id("ctx-repo-open-editor")
                            .h(px(28.0))
                            .px(px(10.0))
                            .rounded(px(5.0))
                            .cursor_pointer()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .text_size(px(12.0))
                            .text_color(Palette::text_primary())
                            .hover(|s| s.bg(Palette::row_hover()))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.repo_context_menu = None;
                                this.open_repo_in_editor(rn_open.clone(), rp_open.clone(), cx);
                            }))
                            .child(
                                svg()
                                    .path("icons/external.svg")
                                    .size(px(12.0))
                                    .flex_shrink_0()
                                    .text_color(Palette::text_muted()),
                            )
                            .child(div().min_w_0().truncate().child(open_editor_label)),
                    )
                    // 3. Reveal repo folder in Finder
                    .child(
                        div()
                            .id("ctx-repo-reveal-finder")
                            .h(px(28.0))
                            .px(px(10.0))
                            .rounded(px(5.0))
                            .cursor_pointer()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .text_size(px(12.0))
                            .text_color(Palette::text_secondary())
                            .hover(|s| {
                                s.bg(Palette::row_hover())
                                    .text_color(Palette::text_primary())
                            })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.repo_context_menu = None;
                                this.reveal_repo_in_finder(rp_finder.clone(), cx);
                            }))
                            .child(
                                svg()
                                    .path("icons/folder.svg")
                                    .size(px(12.0))
                                    .flex_shrink_0()
                                    .text_color(Palette::text_muted()),
                            )
                            .child(t("Reveal in Finder")),
                    )
                    // 4. Configure external editor
                    .child(
                        div()
                            .id("ctx-repo-config-editor")
                            .h(px(26.0))
                            .px(px(10.0))
                            .rounded(px(5.0))
                            .cursor_pointer()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .text_size(px(11.5))
                            .text_color(Palette::text_muted())
                            .hover(|s| {
                                s.bg(Palette::row_hover())
                                    .text_color(Palette::text_primary())
                            })
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.open_external_editor_preferences(window, cx);
                            }))
                            .child(
                                svg()
                                    .path("icons/settings.svg")
                                    .size(px(11.5))
                                    .flex_shrink_0()
                                    .text_color(Palette::text_dim()),
                            )
                            .child(t("Configure External Editor…")),
                    )
                    // 5. Remove repo from custom group (when active batch is a custom group / CLI list)
                    .when(can_remove_from_group, |el| {
                        el.child(
                            div()
                                .h(px(1.0))
                                .my(px(2.0))
                                .mx(px(6.0))
                                .bg(Palette::border_subtle()),
                        )
                        .child(
                            div()
                                .id("ctx-repo-remove-from-group")
                                .h(px(28.0))
                                .px(px(10.0))
                                .rounded(px(5.0))
                                .cursor_pointer()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .text_size(px(12.0))
                                .text_color(Palette::del_text())
                                .hover(|s| s.bg(Palette::del_row_bg()))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.repo_context_menu = None;
                                    this.remove_repo_from_active_group(
                                        rn_remove.clone(),
                                        rp_remove.clone(),
                                        cx,
                                    );
                                }))
                                .child(
                                    div()
                                        .w(px(12.0))
                                        .flex_shrink_0()
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .text_size(px(13.0))
                                        .font_weight(gpui::FontWeight::MEDIUM)
                                        .text_color(Palette::del_text())
                                        .child("−"),
                                )
                                .child(t("Remove from Group")),
                        )
                    }),
            )
    }

    fn render_file_context_menu(
        &self,
        file: ChangedFile,
        pos: Point<Pixels>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let batch_id = self
            .active_batch()
            .map(|b| b.id.clone())
            .unwrap_or_default();
        let is_reviewed = self.store.is_reviewed(&batch_id, &file.key);
        let (add_cnt, del_cnt) = file.stats_for_scope(self.diff_scope);
        let show_stage =
            !matches!(self.diff_scope, DiffScope::Staged | DiffScope::Committed) && file.can_stage();
        let show_unstage =
            matches!(self.diff_scope, DiffScope::Staged | DiffScope::All) && file.can_unstage();
        let show_discard =
            file.commit_hash.is_none() && (file.is_unstaged || file.is_staged || file.is_untracked);
        let has_git_group = show_stage || show_unstage || show_discard;

        let editor_label = self
            .store
            .external_editor
            .display_name(&self.store.custom_editor_command, is_zh());
        let open_editor_label = if is_zh() {
            if self.store.external_editor == ExternalEditor::System {
                "在外部编辑器中打开".to_string()
            } else {
                format!("在 {editor_label} 中打开")
            }
        } else if self.store.external_editor == ExternalEditor::System {
            "Open in External Editor".to_string()
        } else {
            format!("Open in {editor_label}")
        };

        let menu_width = px(224.0);
        let mut est_h = 166.0;
        if show_stage {
            est_h += 28.0;
        }
        if show_unstage {
            est_h += 28.0;
        }
        if show_discard {
            est_h += 28.0;
        }
        let est_height = px(est_h);
        let win_w = window.bounds().size.width;
        let win_h = window.bounds().size.height;
        let left = pos
            .x
            .min((win_w - menu_width - px(8.0)).max(px(8.0)))
            .max(px(8.0));
        let top = pos
            .y
            .min((win_h - est_height - px(8.0)).max(px(32.0)))
            .max(px(32.0));

        let file_stage = file.clone();
        let file_unstage = file.clone();
        let file_discard = file.clone();
        let is_untracked = file.is_untracked;
        let key_rev = file.key.clone();
        let file_copy = file.clone();
        let full_path_open = file.repo_path.join(&file.key.rel_path);
        let full_path_finder = full_path_open.clone();
        let file_name_open = file.file_name.clone();

        div()
            .id("file-context-menu-backdrop")
            .occlude()
            .absolute()
            .top_0()
            .left_0()
            .right_0()
            .bottom_0()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.file_context_menu = None;
                    cx.notify();
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, _, _, cx| {
                    this.file_context_menu = None;
                    cx.notify();
                }),
            )
            .child(
                div()
                    .id("file-context-menu")
                    .absolute()
                    .left(left)
                    .top(top)
                    .w(menu_width)
                    .p(px(4.0))
                    .rounded(px(8.0))
                    .bg(Palette::popover_bg())
                    .border_1()
                    .border_color(Palette::border_strong())
                    .shadow_lg()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| {
                        cx.stop_propagation();
                    })
                    .on_mouse_down(MouseButton::Right, |_, _, cx| {
                        cx.stop_propagation();
                    })
                    // Filename + stats caption
                    .child(
                        div()
                            .px(px(10.0))
                            .py(px(4.0))
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .text_size(px(10.5))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(Palette::text_dim())
                                    .child(file.file_name),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(4.0))
                                    .flex_shrink_0()
                                    .font_family("Menlo")
                                    .text_size(px(9.5))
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
                    // Stage file
                    .when(show_stage, |el| {
                        el.child(
                            div()
                                .id("ctx-file-stage")
                                .h(px(28.0))
                                .px(px(10.0))
                                .rounded(px(5.0))
                                .cursor_pointer()
                                .flex()
                                .items_center()
                                .justify_between()
                                .text_size(px(12.0))
                                .text_color(Palette::text_primary())
                                .hover(|s| s.bg(Palette::row_hover()))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.file_context_menu = None;
                                    this.stage_file_item(file_stage.clone(), cx);
                                }))
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(8.0))
                                        .child(
                                            div()
                                                .w(px(12.0))
                                                .flex()
                                                .justify_center()
                                                .font_family("Menlo")
                                                .font_weight(gpui::FontWeight::BOLD)
                                                .text_color(Palette::add_text())
                                                .child("+"),
                                        )
                                        .child(t("Stage file")),
                                )
                                .child(
                                    div()
                                        .font_family("Menlo")
                                        .text_size(px(10.0))
                                        .text_color(Palette::text_dim())
                                        .child("A"),
                                ),
                        )
                    })
                    // Unstage file
                    .when(show_unstage, |el| {
                        el.child(
                            div()
                                .id("ctx-file-unstage")
                                .h(px(28.0))
                                .px(px(10.0))
                                .rounded(px(5.0))
                                .cursor_pointer()
                                .flex()
                                .items_center()
                                .justify_between()
                                .text_size(px(12.0))
                                .text_color(Palette::text_primary())
                                .hover(|s| s.bg(Palette::row_hover()))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.file_context_menu = None;
                                    this.unstage_file_item(file_unstage.clone(), cx);
                                }))
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(8.0))
                                        .child(
                                            div()
                                                .w(px(12.0))
                                                .flex()
                                                .justify_center()
                                                .font_family("Menlo")
                                                .font_weight(gpui::FontWeight::BOLD)
                                                .text_color(Palette::text_muted())
                                                .child("−"),
                                        )
                                        .child(t("Unstage file")),
                                )
                                .child(
                                    div()
                                        .font_family("Menlo")
                                        .text_size(px(10.0))
                                        .text_color(Palette::text_dim())
                                        .child("U"),
                                ),
                        )
                    })
                    // Discard / Trash file (still inside Git group!)
                    .when(show_discard, |el| {
                        el.child(
                            div()
                                .id("ctx-file-discard")
                                .h(px(28.0))
                                .px(px(10.0))
                                .rounded(px(5.0))
                                .cursor_pointer()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .text_size(px(12.0))
                                .text_color(Palette::del_text())
                                .hover(|s| s.bg(Palette::del_row_bg()))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.file_context_menu = None;
                                    this.prompt_discard_file(file_discard.clone(), cx);
                                }))
                                .child(
                                    div()
                                        .w(px(12.0))
                                        .flex()
                                        .justify_center()
                                        .font_family("Menlo")
                                        .text_size(px(12.0))
                                        .text_color(Palette::del_text())
                                        .child(if is_untracked { "⌫" } else { "↩" }),
                                )
                                .child(if is_untracked {
                                    t("Move untracked file to Trash…")
                                } else {
                                    t("Discard changes…")
                                }),
                        )
                    })
                    // Separator between Git group and Review group
                    .when(has_git_group, |el| {
                        el.child(
                            div()
                                .h(px(1.0))
                                .my(px(2.0))
                                .mx(px(6.0))
                                .bg(Palette::border_subtle()),
                        )
                    })
                    // Group 2: Review action (Mark / Unmark reviewed)
                    .child(
                        div()
                            .id("ctx-file-reviewed")
                            .h(px(28.0))
                            .px(px(10.0))
                            .rounded(px(5.0))
                            .cursor_pointer()
                            .flex()
                            .items_center()
                            .justify_between()
                            .text_size(px(12.0))
                            .text_color(Palette::text_primary())
                            .hover(|s| s.bg(Palette::row_hover()))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.file_context_menu = None;
                                this.toggle_reviewed_for(key_rev.clone(), cx);
                            }))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.0))
                                    .child(
                                        div()
                                            .w(px(12.0))
                                            .flex()
                                            .justify_center()
                                            .text_color(if is_reviewed {
                                                Palette::add_text()
                                            } else {
                                                Palette::text_muted()
                                            })
                                            .child(if is_reviewed { "✓" } else { "○" }),
                                    )
                                    .child(if is_reviewed {
                                        t("Unmark Reviewed")
                                    } else {
                                        t("Mark as Reviewed")
                                    }),
                            )
                            .child(
                                div()
                                    .font_family("Menlo")
                                    .text_size(px(10.0))
                                    .text_color(Palette::text_dim())
                                    .child("R"),
                            ),
                    )
                    // Separator
                    .child(
                        div()
                            .h(px(1.0))
                            .my(px(2.0))
                            .mx(px(6.0))
                            .bg(Palette::border_subtle()),
                    )
                    // Copy absolute path
                    .child(
                        div()
                            .id("ctx-file-copy-path")
                            .h(px(28.0))
                            .px(px(10.0))
                            .rounded(px(5.0))
                            .cursor_pointer()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .text_size(px(12.0))
                            .text_color(Palette::text_secondary())
                            .hover(|s| {
                                s.bg(Palette::row_hover())
                                    .text_color(Palette::text_primary())
                            })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.file_context_menu = None;
                                this.copy_file_absolute_path(&file_copy, cx);
                            }))
                            .child(
                                svg()
                                    .path("icons/copy.svg")
                                    .size(px(12.0))
                                    .flex_shrink_0()
                                    .text_color(Palette::text_muted()),
                            )
                            .child(t("Copy Absolute Path")),
                    )
                    // Open in external editor
                    .child(
                        div()
                            .id("ctx-file-open-editor")
                            .h(px(28.0))
                            .px(px(10.0))
                            .rounded(px(5.0))
                            .cursor_pointer()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(8.0))
                            .text_size(px(12.0))
                            .text_color(Palette::text_secondary())
                            .hover(|s| {
                                s.bg(Palette::row_hover())
                                    .text_color(Palette::text_primary())
                            })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.file_context_menu = None;
                                this.launch_in_configured_editor(
                                    full_path_open.clone(),
                                    file_name_open.clone(),
                                    cx,
                                );
                            }))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.0))
                                    .child(
                                        svg()
                                            .path("icons/external.svg")
                                            .size(px(12.0))
                                            .flex_shrink_0()
                                            .text_color(Palette::text_muted()),
                                    )
                                    .child(div().min_w_0().truncate().child(open_editor_label)),
                            )
                            .child(
                                div()
                                    .font_family("Menlo")
                                    .text_size(px(10.0))
                                    .text_color(Palette::text_dim())
                                    .flex_shrink_0()
                                    .child("⌘O"),
                            ),
                    )
                    // Reveal in Finder
                    .child(
                        div()
                            .id("ctx-file-reveal-finder")
                            .h(px(28.0))
                            .px(px(10.0))
                            .rounded(px(5.0))
                            .cursor_pointer()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .text_size(px(12.0))
                            .text_color(Palette::text_secondary())
                            .hover(|s| {
                                s.bg(Palette::row_hover())
                                    .text_color(Palette::text_primary())
                            })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.file_context_menu = None;
                                this.reveal_file_in_finder(full_path_finder.clone(), cx);
                            }))
                            .child(
                                svg()
                                    .path("icons/folder.svg")
                                    .size(px(12.0))
                                    .flex_shrink_0()
                                    .text_color(Palette::text_muted()),
                            )
                            .child(t("Reveal in Finder")),
                    ),
            )
    }

    fn render_dir_context_menu(
        &self,
        repo_name: String,
        dir_path: String,
        pos: Point<Pixels>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let (repo_path_opt, files) = self.folder_matching_files(&repo_name, &dir_path);
        let file_count = files.len();
        let can_stage = !matches!(self.diff_scope, DiffScope::Staged | DiffScope::Committed)
            && files.iter().any(|f| f.can_stage());
        let can_unstage = matches!(self.diff_scope, DiffScope::Staged | DiffScope::All)
            && files.iter().any(|f| f.can_unstage());
        let discardable_count = files
            .iter()
            .filter(|f| f.commit_hash.is_none() && (f.is_unstaged || f.is_staged || f.is_untracked))
            .count();
        let can_discard = discardable_count > 0;
        let has_git_group = can_stage || can_unstage || can_discard;

        let menu_width = px(236.0);
        let mut est_h = 138.0;
        if can_stage {
            est_h += 28.0;
        }
        if can_unstage {
            est_h += 28.0;
        }
        if can_discard {
            est_h += 28.0;
        }
        let est_height = px(est_h);
        let win_w = window.bounds().size.width;
        let win_h = window.bounds().size.height;
        let left = pos
            .x
            .min((win_w - menu_width - px(8.0)).max(px(8.0)))
            .max(px(8.0));
        let top = pos
            .y
            .min((win_h - est_height - px(8.0)).max(px(32.0)))
            .max(px(32.0));

        let rn_stage = repo_name.clone();
        let dp_stage = dir_path.clone();
        let rn_unstage = repo_name.clone();
        let dp_unstage = dir_path.clone();
        let rn_discard = repo_name.clone();
        let dp_discard = dir_path.clone();
        let rn_rev = repo_name.clone();
        let dp_rev = dir_path.clone();
        let full_dir_path = repo_path_opt.map(|rp| rp.join(&dir_path));
        let full_dir_copy = full_dir_path.clone();
        let full_dir_finder = full_dir_path.clone();

        let discard_label = if is_zh() {
            format!("丢弃此目录变更 ({discardable_count})…")
        } else {
            format!("Discard folder changes ({discardable_count})…")
        };
        let count_pill = if is_zh() {
            format!("{file_count} 个文件")
        } else {
            format!("{file_count} files")
        };

        div()
            .id("dir-context-menu-backdrop")
            .occlude()
            .absolute()
            .top_0()
            .left_0()
            .right_0()
            .bottom_0()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.dir_context_menu = None;
                    cx.notify();
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, _, _, cx| {
                    this.dir_context_menu = None;
                    cx.notify();
                }),
            )
            .child(
                div()
                    .id("dir-context-menu")
                    .absolute()
                    .left(left)
                    .top(top)
                    .w(menu_width)
                    .p(px(4.0))
                    .rounded(px(8.0))
                    .bg(Palette::popover_bg())
                    .border_1()
                    .border_color(Palette::border_strong())
                    .shadow_lg()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| {
                        cx.stop_propagation();
                    })
                    .on_mouse_down(MouseButton::Right, |_, _, cx| {
                        cx.stop_propagation();
                    })
                    // Folder caption + file count pill
                    .child(
                        div()
                            .px(px(10.0))
                            .py(px(4.0))
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .text_size(px(10.5))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(Palette::text_dim())
                                    .child(dir_path),
                            )
                            .child(
                                div()
                                    .px(px(5.0))
                                    .py(px(0.5))
                                    .rounded(px(3.5))
                                    .bg(Palette::control_bg())
                                    .flex_shrink_0()
                                    .font_family("Menlo")
                                    .text_size(px(9.5))
                                    .text_color(Palette::accent_text())
                                    .child(count_pill),
                            ),
                    )
                    // Group 1: Git actions
                    .when(can_stage, |el| {
                        el.child(
                            div()
                                .id("ctx-dir-stage")
                                .h(px(28.0))
                                .px(px(10.0))
                                .rounded(px(5.0))
                                .cursor_pointer()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .text_size(px(12.0))
                                .text_color(Palette::text_primary())
                                .hover(|s| s.bg(Palette::row_hover()))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.dir_context_menu = None;
                                    this.stage_folder_files(&rn_stage, &dp_stage, cx);
                                }))
                                .child(
                                    div()
                                        .w(px(12.0))
                                        .flex()
                                        .justify_center()
                                        .font_family("Menlo")
                                        .font_weight(gpui::FontWeight::BOLD)
                                        .text_color(Palette::add_text())
                                        .child("+"),
                                )
                                .child(t("Stage all in folder")),
                        )
                    })
                    .when(can_unstage, |el| {
                        el.child(
                            div()
                                .id("ctx-dir-unstage")
                                .h(px(28.0))
                                .px(px(10.0))
                                .rounded(px(5.0))
                                .cursor_pointer()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .text_size(px(12.0))
                                .text_color(Palette::text_primary())
                                .hover(|s| s.bg(Palette::row_hover()))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.dir_context_menu = None;
                                    this.unstage_folder_files(&rn_unstage, &dp_unstage, cx);
                                }))
                                .child(
                                    div()
                                        .w(px(12.0))
                                        .flex()
                                        .justify_center()
                                        .font_family("Menlo")
                                        .font_weight(gpui::FontWeight::BOLD)
                                        .text_color(Palette::text_muted())
                                        .child("−"),
                                )
                                .child(t("Unstage all in folder")),
                        )
                    })
                    .when(can_discard, |el| {
                        el.child(
                            div()
                                .id("ctx-dir-discard")
                                .h(px(28.0))
                                .px(px(10.0))
                                .rounded(px(5.0))
                                .cursor_pointer()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .text_size(px(12.0))
                                .text_color(Palette::del_text())
                                .hover(|s| s.bg(Palette::del_row_bg()))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.dir_context_menu = None;
                                    this.prompt_discard_folder(&rn_discard, &dp_discard, cx);
                                }))
                                .child(
                                    div()
                                        .w(px(12.0))
                                        .flex()
                                        .justify_center()
                                        .font_family("Menlo")
                                        .text_size(px(12.0))
                                        .text_color(Palette::del_text())
                                        .child("↩"),
                                )
                                .child(discard_label),
                        )
                    })
                    // Separator between Git group and Review group
                    .when(has_git_group, |el| {
                        el.child(
                            div()
                                .h(px(1.0))
                                .my(px(2.0))
                                .mx(px(6.0))
                                .bg(Palette::border_subtle()),
                        )
                    })
                    // Group 2: Review action
                    .child(
                        div()
                            .id("ctx-dir-mark-reviewed")
                            .h(px(28.0))
                            .px(px(10.0))
                            .rounded(px(5.0))
                            .cursor_pointer()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .text_size(px(12.0))
                            .text_color(Palette::text_primary())
                            .hover(|s| s.bg(Palette::row_hover()))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.dir_context_menu = None;
                                this.mark_folder_reviewed(&rn_rev, &dp_rev, cx);
                            }))
                            .child(
                                div()
                                    .w(px(12.0))
                                    .flex()
                                    .justify_center()
                                    .text_color(Palette::accent_text())
                                    .child("✓"),
                            )
                            .child(t("Mark all as Reviewed")),
                    )
                    // Separator between Review group and External Tools
                    .child(
                        div()
                            .h(px(1.0))
                            .my(px(2.0))
                            .mx(px(6.0))
                            .bg(Palette::border_subtle()),
                    )
                    // Group 3: External tools
                    .child(
                        div()
                            .id("ctx-dir-copy-path")
                            .h(px(28.0))
                            .px(px(10.0))
                            .rounded(px(5.0))
                            .cursor_pointer()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .text_size(px(12.0))
                            .text_color(Palette::text_secondary())
                            .hover(|s| {
                                s.bg(Palette::row_hover())
                                    .text_color(Palette::text_primary())
                            })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.dir_context_menu = None;
                                if let Some(p) = full_dir_copy.as_ref() {
                                    let text = p.to_string_lossy().to_string();
                                    cx.write_to_clipboard(ClipboardItem::new_string(text.clone()));
                                    this.set_toast(
                                        if is_zh() {
                                            format!("已复制路径：{text}")
                                        } else {
                                            format!("Copied path: {text}")
                                        },
                                        cx,
                                    );
                                }
                            }))
                            .child(
                                svg()
                                    .path("icons/copy.svg")
                                    .size(px(12.0))
                                    .flex_shrink_0()
                                    .text_color(Palette::text_muted()),
                            )
                            .child(t("Copy Folder Path")),
                    )
                    .child(
                        div()
                            .id("ctx-dir-reveal-finder")
                            .h(px(28.0))
                            .px(px(10.0))
                            .rounded(px(5.0))
                            .cursor_pointer()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .text_size(px(12.0))
                            .text_color(Palette::text_secondary())
                            .hover(|s| {
                                s.bg(Palette::row_hover())
                                    .text_color(Palette::text_primary())
                            })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.dir_context_menu = None;
                                if let Some(p) = full_dir_finder.clone() {
                                    this.reveal_repo_in_finder(p, cx);
                                }
                            }))
                            .child(
                                svg()
                                    .path("icons/folder.svg")
                                    .size(px(12.0))
                                    .flex_shrink_0()
                                    .text_color(Palette::text_muted()),
                            )
                            .child(t("Reveal in Finder")),
                    ),
            )
    }

    fn render_diff_context_menu(
        &self,
        menu: DiffContextMenuState,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let Some(effective_scope) = self.can_partial_patch_active_diff() else {
            return div().into_any_element();
        };
        let is_staged_scope = effective_scope == DiffScope::Staged;
        let hunk_idx = menu.hunk_idx;
        let line_count = menu.target_lines.len();
        let has_lines = line_count > 0;
        let line_set: HashSet<usize> = menu.target_lines.iter().copied().collect();

        let caption = if line_count == 0 {
            if is_zh() {
                format!("变更块 #{}", hunk_idx + 1)
            } else {
                format!("Hunk #{}", hunk_idx + 1)
            }
        } else if line_count == 1 {
            let ln = self
                .current_diff
                .as_ref()
                .and_then(|d| d.raw_hunks.get(hunk_idx))
                .and_then(|h| h.lines.get(menu.target_lines[0]))
                .and_then(|l| l.new_line.or(l.old_line));
            if is_zh() {
                match ln {
                    Some(n) => format!("第 {n} 行 · 变更块 #{}", hunk_idx + 1),
                    None => format!("已选 1 行 · 变更块 #{}", hunk_idx + 1),
                }
            } else {
                match ln {
                    Some(n) => format!("Line {n} · Hunk #{}", hunk_idx + 1),
                    None => format!("1 line · Hunk #{}", hunk_idx + 1),
                }
            }
        } else if is_zh() {
            format!("已选 {line_count} 行 · 变更块 #{}", hunk_idx + 1)
        } else {
            format!("{line_count} lines · Hunk #{}", hunk_idx + 1)
        };

        let line_stage_label = match (is_staged_scope, line_count, is_zh()) {
            (false, 1, true) => "暂存此行".to_string(),
            (false, n, true) => format!("暂存选中的 {n} 行"),
            (false, 1, false) => "Stage this line".to_string(),
            (false, n, false) => format!("Stage {n} selected lines"),
            (true, 1, true) => "取消暂存此行".to_string(),
            (true, n, true) => format!("取消暂存选中的 {n} 行"),
            (true, 1, false) => "Unstage this line".to_string(),
            (true, n, false) => format!("Unstage {n} selected lines"),
        };
        let line_discard_label = match (line_count, is_zh()) {
            (1, true) => "丢弃此行变更…".to_string(),
            (n, true) => format!("丢弃选中的 {n} 行…"),
            (1, false) => "Discard this line…".to_string(),
            (n, false) => format!("Discard {n} selected lines…"),
        };

        let menu_width = px(216.0);
        let mut est_h = 34.0;
        if has_lines {
            est_h += if is_staged_scope { 30.0 } else { 60.0 };
            est_h += 8.0;
        }
        est_h += if is_staged_scope { 30.0 } else { 60.0 };
        let est_height = px(est_h);
        let win_w = window.bounds().size.width;
        let win_h = window.bounds().size.height;
        let left = menu
            .pos
            .x
            .min((win_w - menu_width - px(8.0)).max(px(8.0)))
            .max(px(8.0));
        let top = menu
            .pos
            .y
            .min((win_h - est_height - px(8.0)).max(px(32.0)))
            .max(px(32.0));

        let line_set_stage = line_set.clone();
        let line_set_discard = line_set;

        div()
            .id("diff-context-menu-backdrop")
            .occlude()
            .absolute()
            .top_0()
            .left_0()
            .right_0()
            .bottom_0()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.diff_context_menu = None;
                    cx.notify();
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, _, _, cx| {
                    this.diff_context_menu = None;
                    cx.notify();
                }),
            )
            .child(
                div()
                    .id("diff-context-menu")
                    .absolute()
                    .left(left)
                    .top(top)
                    .w(menu_width)
                    .p(px(4.0))
                    .rounded(px(8.0))
                    .bg(Palette::popover_bg())
                    .border_1()
                    .border_color(Palette::border_strong())
                    .shadow_lg()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| {
                        cx.stop_propagation();
                    })
                    .on_mouse_down(MouseButton::Right, |_, _, cx| {
                        cx.stop_propagation();
                    })
                    .child(
                        div()
                            .px(px(10.0))
                            .py(px(4.0))
                            .text_size(px(10.5))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(Palette::text_dim())
                            .truncate()
                            .child(caption),
                    )
                    .when(has_lines, |el| {
                        el.child(
                            div()
                                .id("ctx-diff-line-stage")
                                .h(px(28.0))
                                .px(px(10.0))
                                .rounded(px(5.0))
                                .cursor_pointer()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .text_size(px(12.0))
                                .text_color(Palette::text_primary())
                                .hover(|s| s.bg(Palette::row_hover()))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.diff_context_menu = None;
                                    this.stage_or_unstage_diff_partial(
                                        hunk_idx,
                                        Some(line_set_stage.clone()),
                                        !is_staged_scope,
                                        cx,
                                    );
                                }))
                                .child(
                                    div()
                                        .w(px(12.0))
                                        .flex()
                                        .justify_center()
                                        .font_family("Menlo")
                                        .font_weight(gpui::FontWeight::BOLD)
                                        .text_color(if is_staged_scope {
                                            Palette::text_muted()
                                        } else {
                                            Palette::add_text()
                                        })
                                        .child(if is_staged_scope { "−" } else { "+" }),
                                )
                                .child(line_stage_label),
                        )
                        .when(!is_staged_scope, |el2| {
                            el2.child(
                                div()
                                    .id("ctx-diff-line-discard")
                                    .h(px(28.0))
                                    .px(px(10.0))
                                    .rounded(px(5.0))
                                    .cursor_pointer()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.0))
                                    .text_size(px(12.0))
                                    .text_color(Palette::del_text())
                                    .hover(|s| s.bg(Palette::del_row_bg()))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.diff_context_menu = None;
                                        this.prompt_discard_diff_partial(
                                            hunk_idx,
                                            Some(line_set_discard.clone()),
                                            cx,
                                        );
                                    }))
                                    .child(
                                        div()
                                            .w(px(12.0))
                                            .flex()
                                            .justify_center()
                                            .font_family("Menlo")
                                            .text_size(px(12.0))
                                            .text_color(Palette::del_text())
                                            .child("↩"),
                                    )
                                    .child(line_discard_label),
                            )
                        })
                        .child(
                            div()
                                .h(px(1.0))
                                .my(px(2.0))
                                .mx(px(6.0))
                                .bg(Palette::border_subtle()),
                        )
                    })
                    .child(
                        div()
                            .id("ctx-diff-hunk-stage")
                            .h(px(28.0))
                            .px(px(10.0))
                            .rounded(px(5.0))
                            .cursor_pointer()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .text_size(px(12.0))
                            .text_color(Palette::text_primary())
                            .hover(|s| s.bg(Palette::row_hover()))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.diff_context_menu = None;
                                this.stage_or_unstage_diff_partial(
                                    hunk_idx,
                                    None,
                                    !is_staged_scope,
                                    cx,
                                );
                            }))
                            .child(
                                div()
                                    .w(px(12.0))
                                    .flex()
                                    .justify_center()
                                    .font_family("Menlo")
                                    .font_weight(gpui::FontWeight::BOLD)
                                    .text_color(if is_staged_scope {
                                        Palette::text_muted()
                                    } else {
                                        Palette::add_text()
                                    })
                                    .child(if is_staged_scope { "−" } else { "+" }),
                            )
                            .child(if is_staged_scope {
                                t("Unstage entire hunk")
                            } else {
                                t("Stage entire hunk")
                            }),
                    )
                    .when(!is_staged_scope, |el| {
                        el.child(
                            div()
                                .id("ctx-diff-hunk-discard")
                                .h(px(28.0))
                                .px(px(10.0))
                                .rounded(px(5.0))
                                .cursor_pointer()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .text_size(px(12.0))
                                .text_color(Palette::del_text())
                                .hover(|s| s.bg(Palette::del_row_bg()))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.diff_context_menu = None;
                                    this.prompt_discard_diff_partial(hunk_idx, None, cx);
                                }))
                                .child(
                                    div()
                                        .w(px(12.0))
                                        .flex()
                                        .justify_center()
                                        .font_family("Menlo")
                                        .text_size(px(12.0))
                                        .text_color(Palette::del_text())
                                        .child("↩"),
                                )
                                .child(t("Discard entire hunk…")),
                        )
                    }),
            )
            .into_any_element()
    }

    fn render_discard_confirm_modal(
        &self,
        dlg: &DiscardConfirmDialog,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let is_batch = !dlg.preview_files.is_empty();
        let tracked_count = dlg
            .preview_files
            .iter()
            .filter(|(_, _, _, _, u)| !*u)
            .count();
        let active_count = if dlg.include_untracked {
            dlg.preview_files.len()
        } else {
            tracked_count
        };
        let is_single_untracked = matches!(
            dlg.action,
            DiscardConfirmAction::Files {
                single_untracked: true,
                ..
            }
        );
        let confirm_disabled = is_batch && active_count == 0;
        let confirm_label = if is_single_untracked {
            t("Move to Trash").to_string()
        } else if is_batch {
            if is_zh() {
                format!("丢弃 {active_count} 个文件")
            } else {
                format!("Discard {active_count} file(s)")
            }
        } else {
            t("Confirm Discard").to_string()
        };

        let visible_preview: Vec<_> = dlg.preview_files.iter().take(6).cloned().collect();
        let hidden_more = dlg.preview_files.len().saturating_sub(visible_preview.len());
        let include_untracked = dlg.include_untracked;

        div()
            .id("discard-confirm-backdrop")
            .occlude()
            .absolute()
            .top_0()
            .left_0()
            .right_0()
            .bottom_0()
            .bg(gpui::rgba(0x00000078))
            .flex()
            .items_center()
            .justify_center()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.discard_confirm = None;
                    cx.notify();
                }),
            )
            .child(
                div()
                    .id("discard-confirm-dialog")
                    .w(px(if is_batch { 420.0 } else { 360.0 }))
                    .p(px(16.0))
                    .rounded(px(11.0))
                    .bg(Palette::popover_bg())
                    .border_1()
                    .border_color(Palette::border_strong())
                    .shadow_lg()
                    .flex()
                    .flex_col()
                    .gap(px(12.0))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| {
                        cx.stop_propagation();
                    })
                    .child(
                        div()
                            .text_size(px(13.5))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(Palette::text_primary())
                            .child(dlg.title.clone()),
                    )
                    .when_some(dlg.subtitle.clone(), |el, sub| {
                        el.child(
                            div()
                                .text_size(px(12.0))
                                .text_color(Palette::text_secondary())
                                .child(sub),
                        )
                    })
                    .when(is_batch, |el| {
                        el.child(
                            div()
                                .p(px(8.0))
                                .rounded(px(7.0))
                                .bg(Palette::editor_bg())
                                .border_1()
                                .border_color(Palette::border())
                                .flex()
                                .flex_col()
                                .gap(px(4.0))
                                .font_family("Menlo")
                                .text_size(px(10.5))
                                .children(visible_preview.into_iter().map(
                                    |(tag, path, add, del, is_u)| {
                                        let skipped = is_u && !include_untracked;
                                        div()
                                            .flex()
                                            .items_center()
                                            .justify_between()
                                            .gap(px(8.0))
                                            .when(skipped, |r| r.opacity(0.45))
                                            .child(
                                                div()
                                                    .flex_1()
                                                    .min_w_0()
                                                    .flex()
                                                    .items_center()
                                                    .gap(px(6.0))
                                                    .child(
                                                        div()
                                                            .w(px(12.0))
                                                            .flex_shrink_0()
                                                            .font_weight(gpui::FontWeight::BOLD)
                                                            .text_color(if is_u {
                                                                Palette::add_text()
                                                            } else {
                                                                Palette::accent_text()
                                                            })
                                                            .child(tag),
                                                    )
                                                    .child(
                                                        div()
                                                            .flex_1()
                                                            .min_w_0()
                                                            .truncate()
                                                            .text_color(Palette::text_body())
                                                            .child(path),
                                                    ),
                                            )
                                            .child(if is_u {
                                                div()
                                                    .flex_shrink_0()
                                                    .text_size(px(10.0))
                                                    .text_color(if include_untracked {
                                                        Palette::del_text()
                                                    } else {
                                                        Palette::text_dim()
                                                    })
                                                    .child(if include_untracked {
                                                        t("Trash")
                                                    } else {
                                                        t("Keep")
                                                    })
                                            } else {
                                                div()
                                                    .flex_shrink_0()
                                                    .flex()
                                                    .items_center()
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
                                                    )
                                            })
                                    },
                                ))
                                .when(hidden_more > 0, |list| {
                                    list.child(
                                        div()
                                            .pt(px(2.0))
                                            .text_size(px(10.0))
                                            .text_color(Palette::text_dim())
                                            .child(if is_zh() {
                                                format!("…及其他 {hidden_more} 个文件")
                                            } else {
                                                format!("…and {hidden_more} more file(s)")
                                            }),
                                    )
                                }),
                        )
                    })
                    .when(dlg.untracked_count > 0, |el| {
                        let u_cnt = dlg.untracked_count;
                        let chk_label = if is_zh() {
                            format!("同时移除 {u_cnt} 个未跟踪文件（移至 macOS 废纸篓）")
                        } else {
                            format!("Also move {u_cnt} untracked file(s) to macOS Trash")
                        };
                        el.child(
                            div()
                                .id("discard-chk-untracked")
                                .px(px(6.0))
                                .py(px(5.0))
                                .rounded(px(6.0))
                                .cursor_pointer()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .hover(|s| s.bg(Palette::row_hover()))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    if let Some(d) = this.discard_confirm.as_mut() {
                                        d.include_untracked = !d.include_untracked;
                                        cx.notify();
                                    }
                                }))
                                .child(
                                    div()
                                        .w(px(14.0))
                                        .h(px(14.0))
                                        .rounded(px(3.5))
                                        .flex_shrink_0()
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .bg(if include_untracked {
                                            Palette::accent()
                                        } else {
                                            Palette::control_bg()
                                        })
                                        .border_1()
                                        .border_color(if include_untracked {
                                            Palette::accent_soft_border()
                                        } else {
                                            Palette::border_strong()
                                        })
                                        .text_size(px(10.0))
                                        .text_color(gpui::white())
                                        .child(if include_untracked { "✓" } else { "" }),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.5))
                                        .text_color(Palette::text_secondary())
                                        .child(chk_label),
                                ),
                        )
                    })
                    .child(
                        div()
                            .pt(px(2.0))
                            .flex()
                            .items_center()
                            .justify_end()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .id("discard-btn-cancel")
                                    .h(px(28.0))
                                    .px(px(12.0))
                                    .rounded(px(6.0))
                                    .bg(Palette::control_bg())
                                    .border_1()
                                    .border_color(Palette::border_strong())
                                    .cursor_pointer()
                                    .flex()
                                    .items_center()
                                    .text_size(px(12.0))
                                    .text_color(Palette::text_secondary())
                                    .hover(|s| {
                                        s.bg(Palette::control_hover())
                                            .text_color(Palette::text_primary())
                                    })
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.discard_confirm = None;
                                        cx.notify();
                                    }))
                                    .child(t("Cancel")),
                            )
                            .child(
                                div()
                                    .id("discard-btn-confirm")
                                    .h(px(28.0))
                                    .px(px(12.0))
                                    .rounded(px(6.0))
                                    .bg(if confirm_disabled {
                                        Palette::control_bg()
                                    } else {
                                        gpui::rgba(0xdc2626ff).into()
                                    })
                                    .border_1()
                                    .border_color(if confirm_disabled {
                                        Palette::border()
                                    } else {
                                        gpui::rgba(0xef4444ff).into()
                                    })
                                    .when(!confirm_disabled, |b| {
                                        b.cursor_pointer()
                                            .hover(|s| s.bg(gpui::rgba(0xb91c1cff)))
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.execute_discard_dialog(cx);
                                            }))
                                    })
                                    .when(confirm_disabled, |b| b.opacity(0.45))
                                    .flex()
                                    .items_center()
                                    .text_size(px(12.0))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(if confirm_disabled {
                                        Palette::text_dim()
                                    } else {
                                        gpui::white()
                                    })
                                    .child(confirm_label),
                            ),
                    ),
            )
    }

    fn render_shortcuts_popover(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let items: &[(&'static str, &'static str)] = &[
            ("Switch files", "J/K · ↑↓"),
            ("Switch hunks", "[ / ]"),
            ("Stage / Unstage", "A / U"),
            ("Toggle reviewed", "R"),
            ("Split / Unified", "S"),
            ("Expand context", "E"),
            ("Filter files", "⌘K"),
            ("New tab / group", "⌘T"),
            ("Switch tabs", "⌘1–9"),
            ("Switch scope", "Tab"),
            ("Manual refresh", "⌘R"),
            ("Open in editor", "⌘O"),
            ("Reset font size", "⌘0"),
            ("Toggle shortcuts", "?"),
        ];

        div()
            .id("shortcuts-popover-backdrop")
            .occlude()
            .absolute()
            .top_0()
            .left_0()
            .right_0()
            .bottom_0()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.show_shortcuts_popover = false;
                    cx.notify();
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, _, _, cx| {
                    this.show_shortcuts_popover = false;
                    cx.notify();
                }),
            )
            .child(
                div()
                    .id("shortcuts-popover")
                    .absolute()
                    .right(px(12.0))
                    .bottom(px(30.0))
                    .w(px(340.0))
                    .p(px(12.0))
                    .rounded(px(9.0))
                    .bg(Palette::popover_bg())
                    .border_1()
                    .border_color(Palette::border_strong())
                    .shadow_lg()
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| {
                        cx.stop_propagation();
                    })
                    .child(
                        div()
                            .text_size(px(12.0))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(Palette::text_primary())
                            .child(t("Keyboard Shortcuts")),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(5.0))
                            .children(items.chunks(2).map(|pair| {
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(14.0))
                                    .children(pair.iter().map(|&(label, keys)| {
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .flex()
                                            .items_center()
                                            .justify_between()
                                            .gap(px(6.0))
                                            .child(
                                                div()
                                                    .truncate()
                                                    .text_size(px(11.0))
                                                    .text_color(Palette::text_secondary())
                                                    .child(t(label)),
                                            )
                                            .child(
                                                div()
                                                    .px(px(5.0))
                                                    .py(px(1.0))
                                                    .rounded(px(3.5))
                                                    .bg(Palette::control_bg())
                                                    .border_1()
                                                    .border_color(Palette::border())
                                                    .flex_shrink_0()
                                                    .font_family("Menlo")
                                                    .text_size(px(9.5))
                                                    .text_color(Palette::text_primary())
                                                    .child(keys),
                                            )
                                    }))
                            })),
                    ),
            )
    }

    fn render_statusbar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let source = self
            .active_batch()
            .map(|b| b.source_label.clone())
            .unwrap_or_else(|| "~/.t3/worktrees".to_string());
        let repo_count = self
            .active_batch()
            .map(|b| b.total_repo_count())
            .unwrap_or(0);
        let active_branch: Option<String> = self
            .selected_file()
            .and_then(|f| {
                self.active_batch().and_then(|b| {
                    b.repos
                        .iter()
                        .find(|r| r.repo_name == f.key.repo_name)
                        .map(|r| r.branch.clone())
                })
            })
            .filter(|b| !b.is_empty());

        let watching = self.watcher.is_some();
        let watch_tip = if watching {
            format!("{} · {source}", t("FSEvents live"))
        } else {
            format!("{} · {source}", t("Manual refresh"))
        };
        let toast = self.active_toast().map(|s| s.to_string());
        let ctx_label = if is_zh() {
            format!("上下文 {}行", self.context_lines)
        } else {
            format!("Context {}L", self.context_lines)
        };
        let font_label = format!("{}px", self.font_size.round() as i32);
        let repo_count_label = if is_zh() {
            format!("{repo_count} 仓库")
        } else {
            format!("{repo_count} repos")
        };

        div()
            .h(px(24.0))
            .w_full()
            .bg(Palette::statusbar_bg())
            .border_t_1()
            .border_color(Palette::border())
            .px(px(10.0))
            .flex()
            .items_center()
            .justify_between()
            .gap(px(12.0))
            .text_size(px(10.5))
            .text_color(Palette::text_muted())
            // Left: Live dot (tooltip only) · Active branch · Repo count or Toast
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .flex()
                    .items_center()
                    .gap(px(7.0))
                    .child(
                        div()
                            .id("sb-watch-dot")
                            .w(px(12.0))
                            .h(px(12.0))
                            .flex_shrink_0()
                            .flex()
                            .items_center()
                            .justify_center()
                            .tooltip(move |window, cx| {
                                Tooltip::new(watch_tip.clone()).build(window, cx)
                            })
                            .child(
                                div()
                                    .w(px(6.0))
                                    .h(px(6.0))
                                    .rounded_full()
                                    .bg(if watching {
                                        Palette::add_text()
                                    } else {
                                        Palette::text_dim()
                                    }),
                            ),
                    )
                    .when_some(active_branch, |el, branch| {
                        el.child(
                            div()
                                .flex_shrink_0()
                                .font_family("Menlo")
                                .text_size(px(10.0))
                                .text_color(Palette::text_secondary())
                                .child(format!("⎇ {branch}")),
                        )
                        .child(div().text_color(Palette::border_strong()).child("·"))
                    })
                    .child(match toast {
                        Some(msg) => div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_color(Palette::accent_text())
                            .child(msg),
                        None => div()
                            .flex_shrink_0()
                            .text_color(Palette::text_dim())
                            .child(repo_count_label),
                    }),
            )
            // Right: Context lines (click to expand) · Font size (click to reset) · ? Shortcuts
            .child(
                div()
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .gap(px(7.0))
                    .child(
                        div()
                            .id("sb-context-lines")
                            .px(px(4.0))
                            .rounded(px(3.5))
                            .cursor_pointer()
                            .text_color(Palette::text_dim())
                            .hover(|s| {
                                s.bg(Palette::row_hover())
                                    .text_color(Palette::text_primary())
                            })
                            .tooltip(|window, cx| {
                                Tooltip::new(t("Click to expand diff context (E)"))
                                    .build(window, cx)
                            })
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.expand_context(cx);
                            }))
                            .child(ctx_label),
                    )
                    .child(div().text_color(Palette::border_strong()).child("·"))
                    .child(
                        div()
                            .id("sb-font-size")
                            .px(px(4.0))
                            .rounded(px(3.5))
                            .cursor_pointer()
                            .font_family("Menlo")
                            .text_size(px(10.0))
                            .text_color(Palette::text_dim())
                            .hover(|s| {
                                s.bg(Palette::row_hover())
                                    .text_color(Palette::text_primary())
                            })
                            .tooltip(|window, cx| {
                                Tooltip::new(t("Adjust with ⌘+ / ⌘-, click to reset (⌘0)"))
                                    .build(window, cx)
                            })
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.font_size = 12.0;
                                cx.notify();
                            }))
                            .child(font_label),
                    )
                    .child(div().text_color(Palette::border_strong()).child("·"))
                    .child(
                        div()
                            .id("sb-shortcuts-btn")
                            .h(px(18.0))
                            .px(px(6.0))
                            .rounded(px(4.0))
                            .cursor_pointer()
                            .bg(if self.show_shortcuts_popover {
                                Palette::seg_active_bg()
                            } else {
                                Palette::control_bg()
                            })
                            .border_1()
                            .border_color(if self.show_shortcuts_popover {
                                Palette::seg_active_border()
                            } else {
                                Palette::border()
                            })
                            .flex()
                            .items_center()
                            .gap(px(4.0))
                            .text_size(px(10.0))
                            .text_color(if self.show_shortcuts_popover {
                                Palette::seg_active_text()
                            } else {
                                Palette::text_muted()
                            })
                            .hover(|s| {
                                s.bg(Palette::control_hover())
                                    .text_color(Palette::text_primary())
                            })
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.tab_context_menu = None;
                                this.repo_context_menu = None;
                                this.file_context_menu = None;
                                this.show_shortcuts_popover = !this.show_shortcuts_popover;
                                cx.notify();
                            }))
                            .child(
                                div()
                                    .font_family("Menlo")
                                    .text_size(px(9.5))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .child("?"),
                            )
                            .child(t("Shortcuts")),
                    ),
            )
    }
}

impl Render for BatchDiffWorkspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Sync dynamic MonoTerm palette & handle live macOS System Light/Dark transitions
        let system_is_dark = !matches!(
            window.appearance(),
            WindowAppearance::Light | WindowAppearance::VibrantLight
        );
        let palette = ThemePalette::from_appearance(
            self.theme_mode,
            self.workspace_theme,
            system_is_dark,
            self.glass,
        );
        Palette::set_current(palette);
        if palette.glass != self.last_applied_glass {
            self.last_applied_glass = palette.glass;
            crate::window_style::apply_material(window, palette.glass);
        }
        if palette.dark != self.last_rendered_dark {
            self.last_rendered_dark = palette.dark;
            crate::window_style::apply_app_icon(palette.dark);
            Self::sync_component_theme(palette, window, cx);
            self.diff_cache.clear();
            self.load_selected_diff(cx);
        }

        div()
            .id("batchdiff-root")
            .key_context("Workspace")
            .track_focus(&self.focus)
            .on_action(cx.listener(Self::on_open_preferences))
            .on_action(cx.listener(Self::on_check_for_updates))
            .on_action(cx.listener(Self::on_open_tab_launcher))
            .on_action(cx.listener(Self::on_close_active_tab))
            .on_action(cx.listener(Self::on_next_tab))
            .on_action(cx.listener(Self::on_prev_tab))
            .on_action(cx.listener(Self::on_select_tab_1))
            .on_action(cx.listener(Self::on_select_tab_2))
            .on_action(cx.listener(Self::on_select_tab_3))
            .on_action(cx.listener(Self::on_select_tab_4))
            .on_action(cx.listener(Self::on_select_tab_5))
            .on_action(cx.listener(Self::on_select_tab_6))
            .on_action(cx.listener(Self::on_select_tab_7))
            .on_action(cx.listener(Self::on_select_tab_8))
            .on_action(cx.listener(Self::on_select_tab_9))
            .on_action(cx.listener(Self::on_toggle_sidebar))
            .on_action(cx.listener(Self::on_focus_filter))
            .on_action(cx.listener(Self::on_refresh))
            .on_action(cx.listener(Self::on_next_file))
            .on_action(cx.listener(Self::on_prev_file))
            .on_action(cx.listener(Self::on_next_hunk))
            .on_action(cx.listener(Self::on_prev_hunk))
            .on_action(cx.listener(Self::on_next_scope))
            .on_action(cx.listener(Self::on_prev_scope))
            .on_action(cx.listener(Self::on_toggle_reviewed))
            .on_action(cx.listener(Self::on_stage_selected_file))
            .on_action(cx.listener(Self::on_unstage_selected_file))
            .on_action(cx.listener(Self::on_toggle_split))
            .on_action(cx.listener(Self::on_toggle_soft_wrap))
            .on_action(cx.listener(Self::on_toggle_show_whitespace))
            .on_action(cx.listener(Self::on_toggle_ignore_whitespace))
            .on_action(cx.listener(Self::on_expand_context))
            .on_action(cx.listener(Self::on_toggle_notes))
            .on_action(cx.listener(Self::on_toggle_shortcuts))
            .on_action(cx.listener(Self::on_copy_ai_review))
            .on_action(cx.listener(Self::on_open_editor))
            .on_action(cx.listener(Self::on_font_up))
            .on_action(cx.listener(Self::on_font_down))
            .on_action(cx.listener(Self::on_font_reset))
            .on_action(cx.listener(Self::on_scroll_left))
            .on_action(cx.listener(Self::on_scroll_right))
            .on_action(cx.listener(Self::on_scroll_horiz_reset))
            .on_action(cx.listener(Self::on_close_overlay))
            .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, _, cx| {
                if this.dragging_sidebar {
                    let x: f32 = ev.position.x.into();
                    this.sidebar_width = x.clamp(190.0, 440.0);
                    cx.notify();
                } else if this.dragging_minimap {
                    this.scroll_diff_from_minimap_y(ev.position.y, cx);
                } else if this.dragging_hscroll {
                    this.scroll_diff_from_hscroll_x(ev.position.x, cx);
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _: &MouseUpEvent, _, cx| {
                    if this.dragging_sidebar {
                        this.dragging_sidebar = false;
                        this.store.sidebar_width = this.sidebar_width;
                        this.store.save();
                        cx.notify();
                    }
                    if this.dragging_minimap {
                        this.dragging_minimap = false;
                        cx.notify();
                    }
                    if this.dragging_hscroll {
                        this.dragging_hscroll = false;
                        cx.notify();
                    }
                }),
            )
            .size_full()
            .bg(Palette::window_bg())
            .text_color(Palette::text_body())
            .flex()
            .overflow_hidden()
            .relative()
            // Left Full-Height Sidebar
            .when(!self.sidebar_collapsed, |el| {
                el.child(self.render_sidebar(window, cx))
            })
            // Right Main Frame (houses Tab Bar at top + Diff Pane in middle + Status Bar at bottom)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .flex()
                    .flex_col()
                    .overflow_hidden()
                    .child(self.render_pane_tabbar(cx))
                    .child(
                        div()
                            .flex_1()
                            .min_h_0()
                            .w_full()
                            .flex()
                            .overflow_hidden()
                            .child(self.render_diff_pane(window, cx))
                            .when(self.show_notes_panel, |el| {
                                el.child(self.render_notes_drawer(cx))
                            }),
                    )
                    .child(self.render_statusbar(cx)),
            )
            // Zero-gap 5px resize sash straddling the exact 1px sidebar border
            .when(!self.sidebar_collapsed, |el| {
                el.child(
                    div()
                        .id("sidebar-sash")
                        .absolute()
                        .top_0()
                        .bottom_0()
                        .left(px(self.sidebar_width - 2.0))
                        .w(px(5.0))
                        .cursor_col_resize()
                        .bg(gpui::transparent_black())
                        .hover(|s| s.bg(Palette::accent_soft_border()))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _: &MouseDownEvent, _, cx| {
                                this.dragging_sidebar = true;
                                cx.notify();
                            }),
                        ),
                )
            })
            // Floating New Tab & Custom Group Modal
            .when(self.show_launcher, |el| {
                el.child(self.render_launcher_modal(cx))
            })
            // Floating Preferences Modal (Appearance + Updates)
            .when(self.show_preferences, |el| {
                el.child(self.render_preferences_modal(window, cx))
            })
            // Right-click Context Menu for Tabs
            .when_some(self.tab_context_menu, |el, (tab_ix, pos)| {
                el.child(self.render_tab_context_menu(tab_ix, pos, window, cx))
            })
            // Right-click Context Menu for Repositories
            .when_some(
                self.repo_context_menu.clone(),
                |el, (repo_name, repo_path, pos)| {
                    el.child(self.render_repo_context_menu(repo_name, repo_path, pos, window, cx))
                },
            )
            // Right-click Context Menu for Folders
            .when_some(
                self.dir_context_menu.clone(),
                |el, (repo_name, dir_path, pos)| {
                    el.child(self.render_dir_context_menu(repo_name, dir_path, pos, window, cx))
                },
            )
            // Right-click Context Menu for Files
            .when_some(self.file_context_menu.clone(), |el, (file, pos)| {
                el.child(self.render_file_context_menu(file, pos, window, cx))
            })
            // Right-click Context Menu for Diff Lines / Hunks
            .when_some(self.diff_context_menu.clone(), |el, menu| {
                el.child(self.render_diff_context_menu(menu, window, cx))
            })
            // Floating Diff View Options Popover
            .when(self.show_view_options_popover, |el| {
                el.child(self.render_view_options_popover(cx))
            })
            // Floating Keyboard Shortcuts Popover
            .when(self.show_shortcuts_popover, |el| {
                el.child(self.render_shortcuts_popover(cx))
            })
            // Minimal Confirmation Dialog for Discard / Reset
            .when_some(self.discard_confirm.as_ref(), |el, dlg| {
                el.child(self.render_discard_confirm_modal(dlg, cx))
            })
    }
}


