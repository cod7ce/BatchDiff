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
        "Install batchdiff CLI…" => "安装 batchdiff 命令行工具…",
        "batchdiff CLI installed" => "已安装 batchdiff 命令行工具",
        "Could not install batchdiff CLI" => "无法安装 batchdiff 命令行工具",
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
        "Stage File" => "暂存当前文件",
        "Unstage File" => "取消暂存当前文件",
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
        "External Editor" => "外部编辑器",
        "System Default" => "系统默认",
        "Custom Editor" => "自定义编辑器",
        "Installed" => "已安装",
        "Not detected" => "未检测到",
        "Active editor" => "当前编辑器",
        "Used when right-clicking a repo folder or opening a diff file (⌘O)." => {
            "用于右键打开项目仓库目录，以及在 Diff 视图中打开文件 (⌘O)。"
        }
        "Custom Editor Command or App" => "自定义编辑器命令或应用名",
        "Accepts a macOS app name (e.g. Cursor), .app path, or CLI command (e.g. code, zed, goland)." => {
            "支持填写 macOS 应用名（如 Cursor）、.app 路径，或命令行工具（如 code、zed、goland）。"
        }
        "e.g. Cursor, code, /Applications/MyEditor.app" => {
            "例如 Cursor、code、/Applications/MyEditor.app"
        }
        "Fetch Remote (git fetch)" => "拉取远端状态 (Fetch)",
        "Fetching remote…" => "正在拉取远端…",
        "Reveal in Finder" => "在 Finder 中显示",
        "Configure External Editor…" => "配置外部编辑器…",
        "Remove from Group" => "从分组中移除",
        "Copy Absolute Path" => "复制绝对路径",
        "Mark as Reviewed" => "标记已审阅",
        "Unmark Reviewed" => "取消已审阅",
        "Shortcuts" => "快捷键",
        "Keyboard Shortcuts" => "快捷键速查",
        "Switch files" => "切换文件",
        "Switch hunks" => "切换变更块",
        "Stage / Unstage" => "暂存 / 取消",
        "Toggle reviewed" => "标记已审阅",
        "Split / Unified" => "分栏 / 单栏",
        "Expand context" => "展开上下文",
        "Filter files" => "筛选文件",
        "New tab / group" => "新建标签/分组",
        "Switch tabs" => "切换标签/分组",
        "Switch scope" => "切换变更范围",
        "Toggle shortcuts" => "快捷键速查",
        "Reset font size" => "重置字号",
        "Open in editor" => "外部编辑器打开",
        "Click to expand diff context (E)" => "点击展开更多上下文 (E)",
        "Adjust with ⌘+ / ⌘-, click to reset (⌘0)" => "⌘+ / ⌘- 调整字号，点击重置为 12px (⌘0)",
        "Auto-Match" => "自动匹配",
        "Auto-Match Rules" => "自动匹配规则",
        "Define worktree scan structure with path variables" => {
            "用路径变量定义多仓库 Worktree 扫描结构"
        }
        "Configured rules (scanned in order, merging same-named batches)" => {
            "已配置规则（按顺序扫描并合并同名批次）"
        }
        "+ New Rule" => "+ 新增规则",
        "New Auto-Match Rule" => "新建自动匹配规则",
        "Edit Rule" => "编辑规则",
        "Disabled" => "已停用",
        "T3 Default" => "T3 默认",
        "Iter First" => "迭代优先",
        "By Branch" => "按分支聚合",
        "Insert variable:" => "植入变量：",
        "Path Variable" => "路径变量",
        "Mapping & Example" => "语义映射与示例",
        "Repository name (verified via .git)" => "仓库名称（校验包含 .git）",
        "Batch grouping key (merged across repos)" => "批次分组键（同名跨仓聚合）",
        "No {iteration} — auto-grouped by Git branch" => "未指定 {iteration}，自动按当前 Git 分支聚合",
        "Matches any single directory level" => "通配任意单层目录（忽略名称）",
        "Rule Name" => "规则名称",
        "e.g. T3 Worktrees" => "例如：T3 Worktrees",
        "Display Prefix (optional)" => "显示前缀（可选）",
        "e.g. Work ·" => "例如：Work ·",
        "Exclude Patterns (optional, comma-separated)" => "忽略目录或分支（可选，逗号分隔）",
        "e.g. main, archive, temp*" => "例如：main, archive, temp*",
        "Reset Default" => "还原默认",
        "Save & Apply" => "保存并应用",
        "Delete" => "删除",
        "Saved auto-match rule" => "已保存并应用自动匹配规则",
        "Deleted auto-match rule" => "已删除自动匹配规则",
        "Restored default auto-match rules" => "已还原默认自动匹配规则",
        "No matching batches found for active auto-match rules." => {
            "当前启用的自动匹配规则未扫描到批次，可在偏好设置中调整规则。"
        }
        "Configure auto-match rules" => "配置自动匹配规则",
        "Updates" => "软件更新",
        "Language" => "语言",
        "Choose interface language." => "选择界面显示语言。",
        "Display mode" => "显示模式",
        "System" => "跟随系统",
        "Light" => "浅色",
        "Dark" => "深色",
        "Glass" => "玻璃效果",
        "Native frosted window blur for dark and light modes." => {
            "深色与浅色主题均启用工作区背景色与系统毛玻璃模糊。"
        }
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
        "Unpushed Changes" => "待推送变更",
        "Unstaged" => "未暂存",
        "Staged" => "已暂存",
        "Committed" => "待推送",
        "Untracked" => "未跟踪",
        "All" => "全部",
        "By Commits" => "按提交",
        "By Files" => "按文件汇总",
        "Stage" => "暂存",
        "Unstage" => "取消暂存",
        "Stage All" => "全部暂存",
        "Unstage All" => "全部取消",
        "Stage file" => "暂存此文件",
        "Unstage file" => "取消暂存此文件",
        "Stage all in repo" => "暂存此仓库全部变更",
        "Unstage all in repo" => "取消暂存此仓库全部变更",
        "Discard repo changes…" => "丢弃此仓库变更…",
        "Stage all in folder" => "暂存此目录全部变更",
        "Unstage all in folder" => "取消暂存此目录变更",
        "Mark all as Reviewed" => "全部标记为已审阅",
        "Copy Folder Path" => "复制目录路径",
        "Discard changes…" => "丢弃变更…",
        "Move untracked file to Trash…" => "删除未跟踪文件…",
        "Stage entire hunk" => "暂存整个变更块",
        "Unstage entire hunk" => "取消暂存整个变更块",
        "Discard entire hunk…" => "丢弃整个变更块…",
        "Confirm Discard" => "确认丢弃",
        "Move to Trash" => "移至废纸篓",
        "Cancel" => "取消",
        "Trash" => "进废纸篓",
        "Keep" => "保留",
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
        "No unpushed commits in this batch." => "当前批次没有待推送的本地提交。",
        "No changes in this batch." => "当前批次没有变更。",

        // Tab bar & Main chrome
        "Custom" => "自定义分组",
        "Split" => "分栏",
        "Unified" => "单栏",
        "Diff View Options" => "Diff 视图选项",
        "Diff Layout" => "视图布局",
        "Soft Wrap" => "自动换行",
        "Wrap long lines without horizontal scroll" => "长行折行显示，无需横向滚动",
        "Show Whitespace" => "显示空白字符",
        "Render spaces ·, tabs → & trailing spaces" => "空格 · / Tab → / 尾随空格高亮",
        "Ignore Whitespace" => "忽略空白差异",
        "Hide indentation-only diffs (git diff -w)" => "过滤纯缩进变更（git diff -w）",
        "Whitespace ignored" => "已忽略空白差异",
        "Only whitespace changes in this file (Ignore Whitespace is enabled)." => {
            "此文件仅包含空白字符变更（已开启忽略空白差异）。"
        }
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
        "A/U Stage/Unstage" => "A/U 暂存/取消",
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
