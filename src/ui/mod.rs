pub mod app_view;
pub mod control_handler;
pub mod diff_view;
pub mod file_icons;
pub mod launcher;
pub mod preferences;
pub mod sidebar;
pub mod tree;

use gpui::actions;

actions!(
    batchdiff,
    [
        Quit,
        CloseWindow,
        OpenPreferences,
        CheckForUpdates,
        InstallCli,
        OpenTabLauncher,
        CloseActiveTab,
        NextTab,
        PrevTab,
        SelectTab1,
        SelectTab2,
        SelectTab3,
        SelectTab4,
        SelectTab5,
        SelectTab6,
        SelectTab7,
        SelectTab8,
        SelectTab9,
        ToggleSidebar,
        FocusFilter,
        RefreshBatch,
        NextFile,
        PrevFile,
        NextHunk,
        PrevHunk,
        NextScope,
        PrevScope,
        ToggleReviewed,
        StageSelectedFile,
        UnstageSelectedFile,
        ToggleSplitMode,
        ToggleSoftWrap,
        ToggleShowWhitespace,
        ToggleIgnoreWhitespace,
        ExpandContext,
        ToggleNotesPanel,
        ToggleShortcuts,
        CopyAiReview,
        OpenInEditor,
        FontSizeUp,
        FontSizeDown,
        FontSizeReset,
        ScrollLeft,
        ScrollRight,
        ScrollHorizReset,
        CloseOverlay,
    ]
);
