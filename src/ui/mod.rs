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
        ToggleSidebar,
        FocusFilter,
        RefreshBatch,
        NextFile,
        PrevFile,
        NextHunk,
        PrevHunk,
        ToggleReviewed,
        StageSelectedFile,
        UnstageSelectedFile,
        ToggleSplitMode,
        ExpandContext,
        ToggleNotesPanel,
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
