pub mod app_view;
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
