//! Author: aurelianus <aurelianus@126.com>

//! 应用命令：菜单项、命令面板、快捷键共用的统一动作定义。
//! 放在 `markd-core` 以便 UI 层与平台（macOS 原生菜单）层共享，避免循环依赖。

use std::path::PathBuf;

#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    New,
    /// 打开快速打开面板（Cmd/Ctrl+Shift+O，也可从「文件」菜单进入）。
    QuickOpen,
    /// 打开命令面板（Cmd/Ctrl+P）。
    CommandPalette,
    OpenWorkspace,
    Save,
    SaveAs,
    ExportHtml,
    /// 用外部 pandoc 异步导出完整 HTML；后台运行，不阻塞界面。
    ExportWithPandoc,
    /// 把文档经自包含 HTML 交给浏览器无头打印成 PDF；后台运行。
    ExportPdf,
    Undo,
    Redo,
    ToggleSource,
    ToggleFocus,
    ToggleTypewriter,
    ToggleLineNumbers,
    /// 显示/隐藏编辑区右侧的文档缩略图（点击/拖动可快速跳转）。
    ToggleMinimap,
    /// 显示/隐藏窗口底部的状态栏（光标行列、文件编码、写作统计等）。
    ToggleStatusbar,
    /// 分屏预览滚动同步：左右两侧保持同步。
    ScrollSyncOn,
    /// 分屏预览滚动同步：左右两侧保持不同步（各自独立滚动）。
    ScrollSyncOff,
    ToggleSidebar,
    ToggleOutline,
    ToggleAutoSave,
    ToggleSidebarHeader,
    ToggleWorkspaceBar,
    ToggleTerminal,
    /// 全屏显示：隐藏界面外壳只保留正文，再按一次或 Esc 退出。
    ToggleFullscreen,
    OpenFileDialog,
    ThemeNext,
    /// 把当前块还原成普通段落（去掉标题/引用/列表前缀）。
    Paragraph,
    H1,
    H2,
    H3,
    H4,
    H5,
    H6,
    Bold,
    Italic,
    Strike,
    Underline,
    /// 行内高亮（`==文字==`）。
    Highlight,
    /// 字体颜色：弹出调色板，给选中的文字（或整行）写 `<span style="color:#RRGGBB">`。
    FontColor,
    /// 批注：给选中文字写 `<span data-note="…" data-tag="…">`，渲染态虚线标记 +
    /// 鼠标悬停弹出气泡。文档里存的是原生 HTML，其它渲染器也能读到 data-*。
    Comment,
    Code,
    /// 硬换行：普通段落插入真实换行（编辑态即可见），标题 / 引用 / 列表 / 表格
    /// 因块级语法限制插入 `<br>` 标签。两种写法导出 HTML 都是 `<br/>`。
    LineBreak,
    CodeBlock,
    /// 代码组：同一个代码区用 Tab 切换多种语言。
    CodeGroup,
    Link,
    /// 插入锚点：跳到本文某个标题 / 其它文件的标题 / 自定义 `<a id>` 锚点。
    /// 生成的是各编辑器通用的 `[文字](#slug)`（跨文件带相对路径），不是私有语法。
    Anchor,
    /// 在光标所在行插入一个书签：写 `<a id="markd-bookmark-N"></a>`，
    /// 编辑器左侧留白显示丝带标记。
    Bookmark,
    /// 从磁盘选图并写本地路径：工具条「图片 → 本地图片」走它。
    Image,
    /// 从磁盘选图并上传到图床，文档里写公网 URL：工具条「图片 → 云端图片」走它。
    CloudImage,
    /// 插入哔哩哔哩视频（```video 围栏）。
    Video,
    /// 插入文件附件（PDF / Word / Excel 等，本地文件或远程链接）。
    Attachment,
    /// 把当前文档里的本地图片批量上传到图床，并把链接换成公网 URL。
    UploadImages,
    /// 一键图片瘦身：后台并行把文档里较大的本地图片转成 WebP 并更新链接。
    SlimImages,
    /// 图片 Base64 内联：整篇一键切换为 data URI 内嵌（或把内联图片还原为本地文件）。
    ToggleInlineImages,
    /// 后台检测当前文档里的外部图片链接，失效链接在预览里醒目标记。
    CheckImageLinks,
    /// 清除当前块的 Markdown 标记，变回普通段落（工具条橡皮擦同一动作）。
    ClearFormat,
    Quote,
    Bullet,
    Ordered,
    Task,
    Rule,
    /// 提醒内容：`> [!NOTE]` 引用块，蓝色信息圈 + 左色条。
    NoteBox,
    /// 建议内容：`> [!TIP]` 引用块，绿色灯泡 + 左色条。
    TipBox,
    /// 重要内容：`> [!IMPORTANT]` 引用块，紫色星标 + 左色条。
    ImportantBox,
    /// 注意内容：`> [!CAUTION]` 引用块，橙色三角 + 左色条。
    CautionBox,
    /// 警告内容：`> [!WARNING]` 引用块，红色警示牌 + 左色条。
    WarningBox,
    Table,
    Math,
    InlineMath,
    Mermaid,
    Flowchart,
    /// 打开架构图独立窗口：可视化编辑架构，确认后写回文档。
    ArchitectureDiagram,
    /// 打开思维导图插入弹窗：可视化编辑树，确认后写回 ```mermaid mindmap 围栏。
    MindMap,
    /// 打开 Git 图插入弹窗：编辑提交 / 分支事件，确认后写回 ```mermaid gitGraph 围栏。
    GitGraph,
    Toc,
    Footnote,
    FrontMatter,
    Snapshot,
    Search,
    /// 文档内查找/替换（Cmd/Ctrl+F，与工具条放大镜同一面板）。
    Find,
    Graph,
    Stats,
    Shortcuts,
    Settings,
    /// 打开首页「云文件 → Markd 云盘」。
    CloudOpenPage,
    /// 立即同步当前云盘（拉取 + 上传）。
    CloudSyncNow,
    /// 上传当前文档到云盘并保留版本。
    CloudSaveVersion,
    /// 查看当前云盘文档的版本历史。
    CloudShowVersions,
    About,
    Minimize,
    ToggleMaximize,
    Quit,
    OpenFile(PathBuf),
}

impl Command {
    pub fn label(&self) -> String {
        let s = match self {
            Command::New => "新建文档",
            Command::QuickOpen => "快速打开…",
            Command::CommandPalette => "命令面板…",
            Command::OpenWorkspace => "打开工作区…",
            Command::Save => "保存",
            Command::SaveAs => "另存为…",
            Command::ExportHtml => "导出 HTML",
            Command::ExportWithPandoc => "使用 Pandoc 导出…",
            Command::ExportPdf => "导出 PDF",
            Command::Undo => "撤销",
            Command::Redo => "重做",
            Command::ToggleSource => "切换源码模式",
            Command::ToggleFocus => "切换专注模式",
            Command::ToggleTypewriter => "切换打字机模式",
            Command::ToggleLineNumbers => "显示/隐藏行号",
            Command::ToggleMinimap => "显示/隐藏文档缩略图",
            Command::ToggleStatusbar => "显示/隐藏状态栏",
            Command::ScrollSyncOn => "滚动同步：保持同步",
            Command::ScrollSyncOff => "滚动同步：保持不同步",
            Command::ToggleSidebar => "显示/隐藏侧边栏",
            Command::ToggleOutline => "显示/隐藏大纲",
            Command::ToggleAutoSave => "切换自动保存",
            Command::ToggleSidebarHeader => "显示/隐藏侧栏标签栏",
            Command::ToggleWorkspaceBar => "显示/隐藏工作区栏",
            Command::ToggleTerminal => "切换终端面板",
            Command::ToggleFullscreen => "全屏显示",
            Command::OpenFileDialog => "浏览并打开 MD 文件…",
            Command::ThemeNext => "切换下一主题",
            Command::Paragraph => "段落",
            Command::H1 => "一级标题",
            Command::H2 => "二级标题",
            Command::H3 => "三级标题",
            Command::H4 => "四级标题",
            Command::H5 => "五级标题",
            Command::H6 => "六级标题",
            Command::Bold => "加粗",
            Command::Italic => "斜体",
            Command::Strike => "删除线",
            Command::Underline => "下划线",
            Command::Highlight => "高亮",
            Command::FontColor => "字体颜色…",
            Command::Comment => "插入批注…",
            Command::Code => "行内代码",
            Command::LineBreak => "换行",
            Command::CodeBlock => "代码块",
            Command::CodeGroup => "代码组（多语言 Tab）",
            Command::Link => "插入链接",
            Command::Anchor => "插入锚点",
            Command::Bookmark => "插入书签",
            Command::Image => "插入本地图片",
            Command::CloudImage => "插入云端图片",
            Command::Video => "插入视频（哔哩哔哩）",
            Command::Attachment => "插入文件（PDF/Word/Excel…）",
            Command::UploadImages => "一键上传文档图片到云端",
            Command::SlimImages => "一键图片瘦身（批量转 WebP）",
            Command::ToggleInlineImages => "图片 Base64 内联（整篇切换）",
            Command::CheckImageLinks => "检查图片链接是否失效",
            Command::ClearFormat => "清除格式",
            Command::Quote => "引用",
            Command::Bullet => "无序列表",
            Command::Ordered => "有序列表",
            Command::Task => "任务列表",
            Command::Rule => "分隔线",
            Command::NoteBox => "插入提醒内容",
            Command::TipBox => "插入建议内容",
            Command::ImportantBox => "插入重要内容",
            Command::CautionBox => "插入注意内容",
            Command::WarningBox => "插入警告内容",
            Command::Table => "插入表格",
            Command::Math => "插入LaTeX公式块",
            Command::InlineMath => "行内公式",
            Command::Mermaid => "插入 Mermaid 图",
            Command::Flowchart => "插入流程图",
            Command::ArchitectureDiagram => "架构图…",
            Command::MindMap => "插入思维导图…",
            Command::GitGraph => "插入 Git 图…",
            Command::Toc => "插入目录 [TOC]",
            Command::Footnote => "插入脚注",
            Command::FrontMatter => "插入 YAML Front Matter",
            Command::Snapshot => "备份恢复",
            Command::Search => "工作区全文搜索",
            Command::Find => "查找 / 替换…",
            Command::Graph => "双向链接关系图",
            Command::Stats => "写作统计",
            Command::Shortcuts => "快捷键一览",
            Command::Settings => "偏好设置…",
            Command::CloudOpenPage => "Markd 云盘",
    Command::CloudSyncNow => "立即同步云盘",
    Command::CloudSaveVersion => "上传当前文档到云盘（保留版本）",
    Command::CloudShowVersions => "云盘版本历史",
    Command::About => "关于",
            Command::Minimize => "最小化窗口",
            Command::ToggleMaximize => "最大化 / 还原窗口",
            Command::Quit => "退出",
            Command::OpenFile(p) => {
                return format!(
                    "打开 {}",
                    p.file_name().unwrap_or_default().to_string_lossy()
                );
            }
        };
        s.to_string()
    }

    pub fn all() -> Vec<Command> {
        vec![
            Command::New,
            Command::QuickOpen,
            Command::CommandPalette,
            Command::OpenWorkspace,
            Command::Save,
            Command::SaveAs,
            Command::ExportHtml,
            Command::ExportWithPandoc,
            Command::ExportPdf,
            Command::Undo,
            Command::Redo,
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
            Command::ToggleAutoSave,
            Command::ToggleSidebarHeader,
            Command::ToggleWorkspaceBar,
            Command::ToggleTerminal,
            Command::ToggleFullscreen,
            Command::OpenFileDialog,
            Command::ThemeNext,
            Command::Paragraph,
            Command::H1,
            Command::H2,
            Command::H3,
            Command::H4,
            Command::H5,
            Command::H6,
            Command::Bold,
            Command::Italic,
            Command::Strike,
            Command::Underline,
            Command::Highlight,
            Command::FontColor,
            Command::Comment,
            Command::ClearFormat,
            Command::Code,
            Command::LineBreak,
            Command::CodeBlock,
            Command::CodeGroup,
            Command::Link,
            Command::Anchor,
            Command::Bookmark,
            Command::Image,
            Command::CloudImage,
            Command::UploadImages,
            Command::SlimImages,
            Command::ToggleInlineImages,
            Command::CheckImageLinks,
            Command::Quote,
            Command::Bullet,
            Command::Ordered,
            Command::Task,
            Command::Rule,
            Command::NoteBox,
            Command::TipBox,
            Command::ImportantBox,
            Command::CautionBox,
            Command::WarningBox,
            Command::Table,
            Command::Math,
            Command::InlineMath,
            Command::Mermaid,
            Command::Flowchart,
            Command::ArchitectureDiagram,
            Command::MindMap,
            Command::GitGraph,
            Command::Toc,
            Command::Footnote,
            Command::FrontMatter,
            Command::Snapshot,
            Command::Search,
            Command::Find,
            Command::Graph,
            Command::Stats,
            Command::Shortcuts,
            Command::Settings,
            Command::About,
            Command::CloudOpenPage,
            Command::CloudSyncNow,
            Command::CloudSaveVersion,
            Command::CloudShowVersions,
            Command::Minimize,
            Command::ToggleMaximize,
            Command::Quit,
        ]
    }
}
