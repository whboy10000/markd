//! 菜单结构、侧栏页签切换与插入模板。

use super::*;

/// 大纲里所有「含下级标题」的条目下标：折叠这些条目即可收起全部小节。
pub(super) fn foldable_outline_indices(outline: &[OutlineItem]) -> Vec<usize> {
    outline
        .iter()
        .enumerate()
        .filter_map(|(i, item)| {
            outline
                .get(i + 1)
                .is_some_and(|n| n.level > item.level)
                .then_some(i)
        })
        .collect()
}

/// 大纲里指定层级、且含下级标题的条目下标。
pub(super) fn outline_foldable_at_level(outline: &[OutlineItem], level: u8) -> Vec<usize> {
    outline
        .iter()
        .enumerate()
        .filter_map(|(i, item)| {
            (item.level == level && outline.get(i + 1).is_some_and(|n| n.level > item.level))
                .then_some(i)
        })
        .collect()
}

/// 「折叠 N 级标题」：收起所有 N 级标题的子标题，并先展开更浅的层级，
/// 让 N 级标题本身可见（例：从「只显示一级」点「折叠二级标题」→ 显示到二级）。
/// 更深层已有的折叠状态保留，之后展开上级时仍按原样恢复。
pub(super) fn outline_fold_level(
    outline: &[OutlineItem],
    folded: &mut std::collections::HashSet<usize>,
    level: u8,
) {
    folded.retain(|&i| outline.get(i).is_none_or(|it| it.level >= level));
    folded.extend(outline_foldable_at_level(outline, level));
}

/// 「打开 N 级标题」：展开所有 N 级及更浅层级的标题，使 N 级标题及其
/// 子标题可见；更深层级已有的折叠状态保留。
pub(super) fn outline_open_level(
    outline: &[OutlineItem],
    folded: &mut std::collections::HashSet<usize>,
    level: u8,
) {
    folded.retain(|&i| outline.get(i).is_none_or(|it| it.level > level));
}

/// 大纲显隐开关的状态转移：返回 (新的 show_outline, 新的侧栏页签)。
pub(super) fn outline_toggle(showing: bool) -> (bool, SideTab) {
    if showing {
        (false, SideTab::Files)
    } else {
        (true, SideTab::Outline)
    }
}

/// 「文件 / 大纲」入口被点击后的侧栏状态：(show_sidebar, side_tab, show_outline)。
/// 当前正显示该页签时再点一次 → 收起；否则展开并切到该页签。
pub(super) fn sidebar_click(visible: bool, tab: SideTab, target: SideTab) -> (bool, SideTab, bool) {
    if visible && tab == target {
        (false, tab, tab == SideTab::Outline)
    } else {
        (true, target, target == SideTab::Outline)
    }
}

/// 生成 `rows`（含表头）× `cols` 的 Markdown 表格：表头为「标题」、数据行为空。
pub(super) fn table_template(rows: usize, cols: usize) -> String {
    let cols = cols.clamp(1, 10);
    let rows = rows.clamp(2, 20);
    let mut s = String::new();
    s.push('|');
    for _ in 0..cols {
        s.push_str(" 标题 |");
    }
    s.push('\n');
    s.push('|');
    for _ in 0..cols {
        s.push_str(" --- |");
    }
    for _ in 1..rows {
        s.push('\n');
        s.push('|');
        for _ in 0..cols {
            s.push_str("  |");
        }
    }
    s
}

/// 菜单栏结构对齐 Typora：文件 / 编辑 / 段落 / 格式 / 视图 / 主题 / 窗口 / 帮助。
/// 段落 = 块级结构（标题、列表、表格、代码块、公式块…），格式 = 行内样式（加粗、斜体、链接…）。
pub(super) fn menu_commands(k: MenuKind) -> Vec<Command> {
    match k {
        MenuKind::File => vec![
            Command::New,
            Command::QuickOpen,
            Command::CommandPalette,
            Command::OpenFileDialog,
            Command::OpenWorkspace,
            Command::Save,
            Command::SaveAs,
            Command::ExportHtml,
            Command::ExportPdf,
            Command::ExportWithPandoc,
            Command::Snapshot,
            Command::CloudOpenPage,
            Command::CloudSyncNow,
            Command::CloudSaveVersion,
            Command::CloudShowVersions,
            Command::Quit,
        ],
        MenuKind::Edit => vec![
            Command::Undo,
            Command::Redo,
            Command::Find,
            Command::ToggleAutoSave,
        ],
        MenuKind::Paragraph => vec![
            Command::Paragraph,
            Command::H1,
            Command::H2,
            Command::H3,
            Command::H4,
            Command::H5,
            Command::H6,
            Command::Quote,
            Command::Bullet,
            Command::Ordered,
            Command::Task,
            Command::Table,
            Command::Rule,
            Command::NoteBox,
            Command::TipBox,
            Command::ImportantBox,
            Command::CautionBox,
            Command::WarningBox,
            Command::CodeBlock,
            Command::CodeGroup,
            Command::Math,
            Command::InlineMath,
            Command::Mermaid,
            Command::Flowchart,
            Command::Toc,
            Command::Footnote,
            Command::Video,
            Command::Attachment,
            Command::FrontMatter,
            Command::MindMap,
            Command::GitGraph,
            Command::Bookmark,
        ],
        MenuKind::Format => vec![
            Command::Bold,
            Command::Italic,
            Command::Underline,
            Command::Strike,
            Command::Highlight,
            Command::FontColor,
            Command::Code,
            Command::Link,
            Command::Anchor,
            Command::Image,
            Command::ClearFormat,
        ],
        MenuKind::View => vec![
            Command::ToggleSource,
            Command::ToggleFocus,
            Command::ToggleTypewriter,
            Command::ToggleLineNumbers,
            Command::ToggleMinimap,
            Command::ToggleStatusbar,
            Command::ScrollSyncOn,
            Command::ScrollSyncOff,
            Command::ToggleSidebar,
            Command::ToggleOutline,
            Command::ToggleSidebarHeader,
            Command::ToggleWorkspaceBar,
            Command::ToggleTerminal,
            Command::ToggleFullscreen,
            Command::Search,
            Command::Graph,
            Command::Stats,
        ],
        MenuKind::Theme => vec![Command::ThemeNext],
        MenuKind::Window => vec![Command::Minimize, Command::ToggleMaximize],
        MenuKind::Help => vec![Command::Shortcuts, Command::Settings, Command::About],
    }
}
