//! English and Simplified Chinese localization for BatchDiff · ONES.
//! Workspace theme names and appearance copy follow MonoTerm's terminology.

use std::cell::Cell;

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    #[default]
    #[serde(alias = "Chinese", alias = "zh")]
    Chinese,
    #[serde(alias = "English", alias = "en")]
    English,
}

impl Language {
    pub const ALL: [Self; 2] = [Self::Chinese, Self::English];

    /// Native language names remain recognizable regardless of active locale.
    pub fn label(self) -> &'static str {
        match self {
            Self::Chinese => "简体中文",
            Self::English => "English",
        }
    }

    pub fn text(self, english: &'static str) -> &'static str {
        match self {
            Self::English => english,
            Self::Chinese => chinese(english).unwrap_or(english),
        }
    }
}

thread_local! {
    static CURRENT_LANGUAGE: Cell<Language> = const { Cell::new(Language::Chinese) };
}

pub fn current_language() -> Language {
    CURRENT_LANGUAGE.with(Cell::get)
}

pub fn set_language(lang: Language) {
    CURRENT_LANGUAGE.with(|cell| cell.set(lang));
}

pub fn is_zh() -> bool {
    current_language() == Language::Chinese
}

pub fn t(english: &'static str) -> &'static str {
    current_language().text(english)
}

fn chinese(english: &str) -> Option<&'static str> {
    Some(match english {
        // Native menus
        "File" => "文件",
        "Edit" => "编辑",
        "View" => "视图",
        "Settings…" => "偏好设置…",
        "Check for Updates…" => "检查更新…",
        "Refresh Worktrees" => "刷新 Worktrees",
        "Quit BatchDiff · ONES" => "退出 BatchDiff · ONES",
        "New Tab / Custom Group…" => "新建标签页 / 自定义分组…",
        "Close Tab" => "关闭标签页",
        "Edit Group" => "编辑分组",
        "Edit as Custom Group…" => "转为自定义分组编辑…",
        "Delete Group" => "删除分组",
        "Open Current File in Editor" => "在外部编辑器打开当前文件",
        "Copy AI Review Notes (Markdown)" => "复制 AI 审阅备注 (Markdown)",
        "Close Window" => "关闭窗口",
        "Cut" => "剪切",
        "Copy" => "复制",
        "Paste" => "粘贴",
        "Select All" => "全选",
        "Toggle Sidebar" => "切换侧边栏",
        "Toggle Split / Unified" => "切换分栏 / 单栏视图",
        "Toggle AI Review Notes" => "切换 AI 审阅备注",
        "Next File" => "下一个文件",
        "Previous File" => "上一个文件",
        "Next Hunk" => "下一个变更块",
        "Previous Hunk" => "上一个变更块",
        "Toggle Reviewed" => "标记 / 取消已审阅",
        "Increase Font Size" => "增大字号",
        "Decrease Font Size" => "减小字号",
        "Reset Font Size" => "重置字号",

        // MonoTerm 11 workspace themes (exact MonoTerm translations)
        "Default" => "默认",
        "Harbor" => "港湾",
        "Moss" => "苔藓",
        "Ember" => "余烬",
        "Orchid" => "兰花",
        "Tidepool" => "潮池",
        "Dune" => "沙丘",
        "Rosewood" => "玫瑰木",
        "Glacier" => "冰川",
        "Arcade" => "街机",
        "Ink" => "墨色",

        // Appearance & Display Mode (MonoTerm terminology)
        "Preferences" => "偏好设置",
        "Appearance" => "外观",
        "Updates" => "软件更新",
        "Language" => "语言",
        "Choose interface language." => "选择界面显示语言。",
        "Display mode" => "显示模式",
        "System" => "跟随系统",
        "Light" => "浅色",
        "Dark" => "深色",
        "Glass" => "玻璃效果",
        "Native window blur in dark mode." => "使用工作区背景色与系统模糊效果。",
        "Dark mode only; preference kept." => "透明虚化仅在深色模式下生效，开关状态会保留。",
        "Workspace theme" => "工作区主题",
        "Light & dark palettes included." => "每套主题均内置浅色 / 深色双色板。",

        // Updates tab (MonoTerm terminology)
        "Ready to check for updates" => "随时检查新版本",
        "Checking for updates…" => "正在检查更新…",
        "An update is available" => "发现新版本",
        "You’re up to date" => "当前已是最新版本",
        "Preparing to restart…" => "正在准备重启…",
        "Updates are disabled in test windows" => "测试窗口中已停用更新",
        "In-app updates are unavailable here" => "当前运行方式不支持应用内更新",
        "The update could not complete" => "更新尚未完成",
        "Check for updates" => "检查更新",
        "Releases & downloads" => "发布记录与下载",
        "Native macOS multi-repo worktree diff reviewer · GPUI + Sparkle 2.10" => {
            "原生 macOS 多仓库 Worktree Diff 审阅工具 · GPUI + Sparkle 2.10"
        }
        "Updates use the same release flow as MonoTerm: scripts/package-release.sh builds a signed archive and appcast.xml for GitHub Releases." => {
            "发布流与 MonoTerm 一致：使用 scripts/package-release.sh 生成签名压缩包与 appcast.xml 上传至 GitHub Releases。"
        }
        "Opened GitHub Releases" => "已打开 GitHub Releases",

        // Sidebar
        "Changed Files" => "变更文件",
        "Unstaged" => "未暂存",
        "Staged" => "已暂存",
        "Untracked" => "未跟踪",
        "All" => "全部",
        "Stage" => "暂存",
        "Unstage" => "取消暂存",
        "Stage All" => "全部暂存",
        "Unstage All" => "全部取消",
        "Stage file" => "暂存此文件",
        "Unstage file" => "取消暂存此文件",
        "Stage all in repo" => "暂存此仓库全部变更",
        "Unstage all in repo" => "取消暂存此仓库全部变更",
        "Fetch" => "Fetch",
        "Fetching…" => "拉取中…",
        "Fetch remote branches (git fetch)" => "拉取远程分支最新引用 (git fetch)",
        "Local" => "未发布",
        "Filter repo or file…" => "筛选仓库或文件…",
        "Dirty only" => "仅变更",
        "Unreviewed" => "未审阅",
        "Expand" => "展开",
        "Fold" => "折叠",
        "Scanning ~/.t3/worktrees…" => "正在扫描 ~/.t3/worktrees…",
        "No matching files in current batch." => "当前批次下没有匹配的文件。",
        "All changed files in this batch are reviewed!" => "当前批次的变更文件已全部审阅！",
        "No unstaged changes in this batch." => "当前批次没有未暂存的变更。",
        "No staged changes in this batch." => "当前批次没有已暂存的变更。",
        "No changes in this batch." => "当前批次没有变更。",

        // Tab bar & Main chrome
        "Custom" => "自定义分组",
        "Split" => "分栏",
        "Unified" => "单栏",
        "AI Notes" => "AI 备注",
        "Add review note for AI (e.g. missing nil check)…" => "为 AI 添加审阅备注（如：缺少空值检查）…",
        "Select a file to attach a note" => "请先选择要添加备注的文件",
        "Copy MD" => "复制 MD",
        "Add Note (↵)" => "添加备注 (↵)",
        "Click any diff line, jot down feedback, then click Copy MD to hand it back to AI." => {
            "点击任意代码行，写下修改意见，再点「复制 MD」即可直接发给 AI。"
        }
        "FSEvents live" => "实时监听中",
        "Manual refresh" => "手动刷新",
        "Read-only review mode" => "只读审阅模式",
        "Safe review · Staging" => "安全审阅 · 支持暂存",
        "⌘T New Tab/Group" => "⌘T 新建标签/分组",
        "⌘R Refresh" => "⌘R 刷新",
        "J/K Files" => "J/K 切文件",
        "[/] Hunks" => "[/] 切变更块",
        "R Reviewed" => "R 标已审阅",
        "S Split/Unified" => "S 分栏/单栏",
        "⌘K Filter" => "⌘K 筛选",

        // Diff pane
        "Select a file from the left tree or press ⌘T to open a worktree batch." => {
            "从左侧文件树选择文件，或按 ⌘T 打开一个迭代批次。"
        }
        "Open" => "打开",
        "✓ Reviewed" => "✓ 已审阅",
        "○ Reviewed" => "○ 审阅",
        "Read-only" => "只读",
        "Working Tree" => "工作区",
        "Staged (Index)" => "暂存区 (Index)",
        "HEAD → Working Tree" => "HEAD → 工作区",
        "HEAD → Staged" => "HEAD → 暂存区",
        "Scanning worktrees across repositories…" => "正在跨仓库扫描 Worktrees…",
        "No file selected" => "未选择文件",
        "Pick a worktree batch from the top bar or press ⌘R to refresh." => {
            "在顶部切换一个迭代标签页，或按 ⌘R 刷新。"
        }
        "Loading syntax-highlighted diff…" => "正在加载语法高亮 Diff…",
        "↕ More context" => "↕ 展开更多上下文",

        // Launcher & Custom Groups modal
        "Auto-Match Iterations" => "自动匹配迭代",
        "Custom Groups" => "自定义分组",
        "Search iteration name or repo…" => "搜索迭代名称或仓库…",
        "Reset ✓" => "重置 ✓",
        "Rescan" => "重新扫描",
        "No matching worktree iterations found in ~/.t3/worktrees." => {
            "在 ~/.t3/worktrees 中未找到匹配的迭代 Worktree。"
        }
        "Tab Open" => "已打开",
        "+ New" => "+ 新建",
        "No custom groups yet. Pick a directory on the right and check repositories to create one." => {
            "还没有自定义分组。在右侧选择目录并勾选相关仓库即可创建。"
        }
        "Edit Group Name" => "编辑分组名称",
        "1. Group Name" => "1. 分组名称",
        "e.g. ONES Core Backend / P5056 Deliverables" => "例如：ONES 后端核心 / P5056 交付物",
        "2. Scan Directory for Git Repos" => "2. 扫描目录中的 Git 仓库",
        "~/Workspace or any folder path…" => "~/Workspace 或任意本地目录路径…",
        "Browse…" => "浏览…",
        "Scan" => "扫描",
        "Scanning…" => "扫描中…",
        "Clear" => "清空",
        "Click Browse… or enter a directory path and click Scan to discover Git repos/worktrees." => {
            "点击「浏览…」或输入目录路径并点击「扫描」，自动发现该目录下的全部 Git 仓库 / Worktree。"
        }
        "Update & Open Tab" => "更新并打开标签页",
        "Create & Open Tab" => "创建并打开标签页",

        // Toasts
        "Select at least one Git repo first" => "请先至少勾选一个 Git 仓库",
        "Deleted custom group" => "已删除自定义分组",
        "Refreshed batch worktrees" => "已刷新全部 Worktrees",
        "Showing full file context" => "已展开完整文件上下文",
        "Reset context to 3 lines" => "已恢复默认 3 行上下文",
        "Expanded context lines" => "已展开更多上下文行",
        "Saved review note for AI" => "已保存 AI 审阅备注",
        "Copied batch approval summary for AI" => "已复制审阅通过摘要",
        "Reset reviewed state for active batch" => "已重置当前批次的审阅状态",
        "Staged all changes in batch" => "已暂存当前批次全部变更",
        "Unstaged all changes in batch" => "已取消暂存当前批次全部变更",
        "Fetched remote status for all repos" => "已拉取全部仓库远程分支状态",

        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workspace_theme::WorkspaceTheme;
    use std::collections::HashSet;

    #[test]
    fn all_eleven_themes_have_distinct_monoterm_chinese_names() {
        let mut seen = HashSet::new();
        for theme in WorkspaceTheme::ALL {
            let zh = Language::Chinese.text(theme.label());
            assert_ne!(zh, theme.label(), "missing Chinese name for {}", theme.label());
            assert!(seen.insert(zh), "duplicate Chinese theme name: {zh}");
        }
    }

    #[test]
    fn language_round_trips_serde() {
        for lang in Language::ALL {
            let json = serde_json::to_string(&lang).unwrap();
            let decoded: Language = serde_json::from_str(&json).unwrap();
            assert_eq!(decoded, lang);
        }
    }
}
