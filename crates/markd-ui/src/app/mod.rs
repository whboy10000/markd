//! Author: aurelianus <aurelianus@126.com>

//! 应用外壳：窗口布局、菜单、快捷键、状态栏、各功能面板的整合。
//!
//! `MarkdApp` 本身与共享状态结构定义在这里，具体行为按主题拆分到子模块：
//! `lifecycle` 生命周期、`tabs` 标签页、`files` 文件树、`actions` 命令与快捷键、
//! `ui` 顶层面板、`dialogs` 弹窗、`feedback` 剪贴板与轻提示。

use crate::document::{Document, OutlineItem};
use crate::editor::{self, EditorEvent, EditorState};
use crate::features::{Command, GraphPanel, Palette, PaletteMode, SearchPanel, WritingStats};
use crate::find::FindPanel;
use crate::render::{Action, ImageCache, MindStyle};
use crate::sidebar::{self, SideAction};
use crate::terminal::Terminal;
use crate::theme::{Theme, ThemeKind};
use crate::workspace::{self, Config, FileNode, OutlineMode};
use egui::{self, Color32, RichText};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

mod account;
mod acp;
mod actions;
mod block_plus;
mod bookmark;
mod cloud;
mod code_guess;
mod code_image;
mod completion;
mod context;
mod dialogs;
mod document_loading;
mod emoji_picker;
mod export_ai;
mod feedback;
mod files;
mod font_color_picker;
mod formula_studio;
mod graph;
mod highlight_picker;
mod home;
mod home_ftp;
mod home_guangyapan;
mod home_upload;
mod image_tools;
mod inline_code_popup;
mod jump_buttons;
mod license;
mod lifecycle;
mod list_picker;
mod margin_popup;
mod markd_ai;
mod membership;
pub(crate) mod menu;
mod mermaid_dialog;
mod mindmap_export;
mod paint;
mod pandoc_export;
mod pdf_engine_install;
mod pdf_export;
mod profile;
mod scroll_sync_popup;
mod selection_bar;
mod self_pdf;
mod status_notify;
mod status_stats;
mod status_terminal;
mod table_image;
mod tabs;
mod tag_pop;
#[cfg(test)]
mod tests;
mod toolbar_format;
mod toolbar_reference_icons;
mod toolbar_tip;
mod ui;
mod update;
mod util;
mod workspace_index_ui;

use self::{graph::*, menu::*, paint::*, util::*};
pub(super) use dialogs::pandoc_dialog::{PandocExportDialog, engine_kind_from_choice};
pub(super) use dialogs::pdf_export_dialog::PdfExportDialog;

/// 直接 Ctrl+V 粘贴剪贴板图片的后台保存任务：先写入文档占位链接，
/// 后台把 PNG 副本写进 `images/`；完成后（或回退路径时）回收结果。
pub(super) struct ClipboardImageSave {
    pub(super) tab_uid: u64,
    pub(super) old_url: String,
    pub(super) mode: crate::workspace::ImageInsertMode,
    pub(super) rx: std::sync::mpsc::Receiver<Result<crate::image_insert::InsertedImage, String>>,
}

/// 插入本地图片后，后台线程无损优化资源目录里副本的任务。
pub(super) struct LocalImageOptimizeJob {
    pub(super) tab_uid: u64,
    pub(super) path: PathBuf,
    pub(super) rx:
        std::sync::mpsc::Receiver<Result<Option<crate::optimize::OptimizeReport>, String>>,
}

/// 一键图片瘦身：后台用线程作用域并行把大图转 WebP，整批完成后回传。
pub(super) struct ImageSlimJob {
    pub(super) tab_uid: u64,
    pub(super) rx: std::sync::mpsc::Receiver<Vec<crate::optimize::SlimResult>>,
}

/// 上传图床前固定的压缩选项：发起上传时按设置快照，线程内不再读配置。
#[derive(Clone, Copy, Debug)]
pub(super) struct ImageUploadOptions {
    pub(super) optimize: bool,
    pub(super) convert_webp: bool,
    pub(super) quality: u8,
}

const WELCOME: &str = r#"---
title: 欢迎使用 Markd
---

[TOC]

# 欢迎使用 Markd

这是一个用 **纯 Rust + egui** 从零搭建的 Markdown 编辑器，采用所见即所得的 Hybrid View，并加入了若干特色功能。

> 点击任意段落即可进入编辑；**当前块显示源码**，其余块实时渲染 —— 这就是 Hybrid View。

## 行内样式

支持 **粗体**、*斜体*、~~删除线~~、`行内代码`、[链接](https://example.com)、$E=mc^2$ 以及 `#标签`（点击可设置背景色）。

## 列表

- 无序列表项
- 支持嵌套
  - 缩进用 Tab / Shift+Tab

1. 有序列表
2. 第二项

- [x] 已完成的任务
- [ ] 待办任务（点击复选框可切换）

## 表格

| 功能 | 状态 | 说明 |
| :--- | :---: | ---: |
| 实时预览 | 完成 | 块级 WYSIWYG |
| 代码高亮 | 完成 | 自研词法着色 |
| 导出 HTML | 完成 | 可打印为 PDF |

## 代码

```rust
fn main() {
    let msg = "Hello, Markdown!";
    println!("{}", msg);
}
```

## 数学与图表

$$
\int_0^\infty e^{-x^2} dx = \frac{\sqrt{\pi}}{2}
$$

```mermaid
graph LR
  A[写 Markdown] --> B[AST 解析]
  B --> C[块级渲染]
  C --> D[所见即所得]
```

---

脚注示例[^1]，以及 `Ctrl/Cmd + P` 打开命令面板。

[^1]: 脚注内容会显示在文末。
"#;

/// 自定义标题栏（macOS 上是菜单栏那一行，其它平台是窗口顶栏）的高度，
/// 单位 egui 逻辑点。1 cm ≈ 37.8 pt（96 pt/inch），取 38 让红绿灯与文档名周围留白更舒展。
const TITLEBAR_HEIGHT: f32 = 38.0;
/// 标题栏「首页」按钮宽度 3 cm ≈ 113 pt（同一换算口径：1 cm ≈ 37.8 pt）。
const HOME_BUTTON_WIDTH: f32 = 113.4;
/// 「主界面」与第一个文档标签之间的额外留白。egui 默认 item_spacing 已经
/// 给了 8pt，这里只补 2pt；原先 4pt + 6pt 两段叠加让两块盒子隔了 26pt。
const TITLEBAR_HOME_GAP: f32 = 2.0;
/// 标题栏「+ 新建」按钮宽度：标签条末尾的小方块，约 40 pt。
const NEW_TAB_BUTTON_WIDTH: f32 = 40.0;
/// 标题栏右上角控件组：VIP 标志 | 头像（终端按钮已移至底部状态栏）。
const TITLEBAR_RIGHT_PAD: f32 = 8.0;
const TITLEBAR_AVATAR_W: f32 = 26.0;
const TITLEBAR_AVATAR_H: f32 = 26.0;
const TITLEBAR_VIP_W: f32 = 26.0;
const TITLEBAR_VIP_H: f32 = 20.0;
const TITLEBAR_VIP_AVATAR_GAP: f32 = 2.0;
/// 标签条给右上角控件组预留的宽度（VIP + 头像 + 右侧留白）。
const TITLEBAR_RIGHT_RESERVE: f32 = 72.0;
/// 标题栏标签宽度：所有标签同宽的圆角胶囊，默认物理宽度 6.5 cm
/// （6.5 / 2.54 × 96 ≈ 245.7 pt）。
const TAB_CHIP_WIDTH: f32 = 245.7;

/// 标签页很多时允许收缩到的最小宽度：仍留得下图标与激活标签的关闭 ×，
/// 再窄才退化成省略号兜底（正常窗口能放下的标签都会按比例收缩、全部显示）。
const TAB_CHIP_MIN_WIDTH: f32 = 40.0;
/// 标签之间的间隔。egui 默认 item_spacing.x 是 8pt，浏览器式标签条里显得太松；
/// 标签循环内单独把它压到 3pt（用 ui.scope 隔离，不影响菜单栏其它按钮间距）。
const TAB_CHIP_GAP: f32 = 6.0;

/// 格式工具条总高度 122 pt：上半 42 pt 放选项卡（比原 46 pt 收紧 4 pt），
/// 下半：分隔线到功能组胶囊顶 9 pt、胶囊 66 pt（内含 60 pt 功能盒）、底部 5 pt。
/// 功能盒顶边距分隔线 12 pt，相较原先整体下移 3 pt，但盒高与工具条总高不变。
const TOOLBAR_HEIGHT: f32 = 122.0;
const TOOLBAR_RESERVED_HEIGHT: f32 = 42.0;
/// 下半区功能盒子与选项卡下分隔线之间的呼吸缝；胶囊顶边在盒顶上方 3pt，
/// 因此胶囊与分隔线之间留 9pt，盒子整体比旧布局下移一丢丢，底部仍留 5pt。
const TOOLBAR_BOX_TOP_GAP: f32 = 12.0;
/// 下半区每个功能按钮的独立盒子：宽 56.7pt、高 60pt（高度对齐参考页的 60pt）。
const TOOLBOX_WIDTH: f32 = 56.7;
const TOOLBOX_HEIGHT: f32 = 60.0;
/// 各选项卡的功能组胶囊：对齐参考页 `.grp`（gap 2pt、padding 4pt、圆角 13pt），
/// 组间距 11pt。纵向留 3pt 以贴合固定工具条高度。
const TOOL_GROUP_INNER_GAP: f32 = 2.0;
const TOOL_GROUP_PAD_X: f32 = 4.0;
const TOOL_GROUP_PAD_Y: f32 = 3.0;
const TOOL_GROUP_GAP: f32 = 11.0;
const TOOL_GROUP_RADIUS: u8 = 14;

#[derive(Clone, Copy, PartialEq)]
enum MenuKind {
    File,
    Edit,
    Paragraph,
    Format,
    View,
    Theme,
    Window,
    Help,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum SideTab {
    Files,
    Outline,
}

/// 格式工具条上方的功能区选项卡。「开始 / 插入 / 高级 / 视图 / 工具」会画出按钮，
/// 「图表」与「AI」先留白备用，等后续功能填进来。原「代码和公式」页的 6 个按钮
/// 已并入「高级」页，选项卡本身不再显示。
#[derive(Clone, Copy, Debug, PartialEq)]
enum ToolbarTab {
    Start,
    Insert,
    Advanced,
    View,
    Tools,
    Charts,
    AI,
}

/// 编辑区的五种视图模式：源码 / 专注 / 打字机 / 阅读互斥，四项全关即默认的即时渲染视图。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ViewMode {
    Render,
    Source,
    Focus,
    Typewriter,
    Reading,
}

impl ViewMode {
    /// 工具条按钮上的文字，也是状态栏提示用的名字。
    fn label(self) -> &'static str {
        match self {
            ViewMode::Render => "即时视图",
            ViewMode::Source => "源码视图",
            ViewMode::Focus => "专注视图",
            ViewMode::Typewriter => "打字机视图",
            ViewMode::Reading => "阅读视图",
        }
    }

    /// 鼠标悬停提示：说明模式做什么。
    fn hint(self) -> &'static str {
        match self {
            ViewMode::Render => "即时视图：默认的所见即所得编辑模式",
            ViewMode::Source => "源码视图：直接编辑 Markdown 源码",
            ViewMode::Focus => "专注视图：聚焦当前段落，淡化其它内容",
            ViewMode::Typewriter => "打字机视图：当前编辑行始终停在屏幕中部",
            ViewMode::Reading => "阅读视图：只读浏览，不能编辑；退出阅读视图后可继续编辑",
        }
    }

    /// 工具条按钮上半区的自绘图标名（见 `paint.rs::toolbar_icon`）。
    fn icon(self) -> &'static str {
        match self {
            ViewMode::Render => "ref_eye",
            ViewMode::Source => "ref_code",
            ViewMode::Focus => "ref_focus",
            ViewMode::Typewriter => "ref_typewriter",
            ViewMode::Reading => "ref_book",
        }
    }
}

/// 插入链接弹窗：先把选中文字和选区记下来，用户粘贴 URL 后再写回。
/// 这样点工具条/菜单导致编辑框失焦、选区被清掉时也不会丢掉选中的文字。
#[derive(Default)]
struct LinkDialog {
    open: bool,
    /// 链接地址输入框（支持直接 Cmd/Ctrl+V 粘贴）。
    url: String,
    /// 显示文字；选中文字时预填，未选中文字时留空表示用 URL 当文字。
    text: String,
    /// (块下标, 起始字符, 结束字符)：打开弹窗时记住的选区。
    target: Option<(usize, usize, usize)>,
    /// 活动表格单元格里的选区 (块, 行, 列, 起, 止)：表格内插入链接走这条路径，
    /// 确认时直接改写单元格草稿里的 `[文字](URL)`。
    table_target: Option<(usize, usize, usize, usize, usize)>,
    /// 打开后的第一帧把焦点交给第一个输入框（参考页 form 自动聚焦首个 input）。
    focus_text: bool,
    /// 校验失败（链接地址为空）时把焦点交给地址输入框。
    focus_url: bool,
    /// 轻弹窗锚点：打开时记下光标（或选区）的屏幕矩形，弹窗贴在它右侧。
    anchor: Option<egui::Rect>,
    /// 上一帧轻弹窗卡片矩形，用于点击外部关闭。
    popup_rect: Option<egui::Rect>,
    /// 打开当帧不触发「点击外部关闭」，避免点工具条打开时被同一次点击立刻关掉。
    just_opened: bool,
}

/// 插入锚点弹窗：选一个跳转目标（本文/其它文件的标题，或自定义 id），
/// 生成各编辑器通用的 `[文字](#slug)` / `[文字](相对路径.md#slug)`。
///
/// 目标列表来自 `markd_core::anchor::collect`：标题按 GitHub 规则算 slug，
/// 手写的 `<a id="…">` 也一并列出，所以别处粘来的文档一样能选。
#[derive(Default)]
struct AnchorDialog {
    open: bool,
    /// 显示文字；打开时有选中文字就预填，没选就留空（插入时用标题原文）。
    text: String,
    /// (块下标, 起始, 结束)：打开弹窗时记住的选区，确认时按它写回。
    target: Option<(usize, usize, usize)>,
    /// 目标文件：None = 当前文档；Some(path) = 工作区里另一个 Markdown。
    file: Option<PathBuf>,
    /// 目标列表（标题 + 显式锚点）。
    anchors: Vec<crate::anchor::Anchor>,
    /// 列表已经为哪个文件算过；与 `file` 不一致就要重算（切文件时置脏）。
    loaded_file: Option<PathBuf>,
    /// 工作区里可选的 Markdown 文件：(路径, 相对文档目录的显示名)。
    /// 只在打开弹窗 / 切目标文件时扫一次盘——每帧扫工作区会卡。
    files: Vec<(PathBuf, String)>,
    /// 列表是否就绪；打开弹窗、切文件时置 false，下一帧加载。
    loaded: bool,
    /// 选中的锚点在 `anchors` 里的下标。
    picked: Option<usize>,
    /// 标题列表筛选关键词（参考页「筛选标题」输入框）。
    search: String,
    /// 自定义锚点 id；填了就优先用它（对应文档里手写的 `<a id>`）。
    custom: String,
    /// 同时在本文件光标处插入 `<a id="…"></a>`（只有「自定义 id + 本文件」才有意义）。
    insert_node: bool,
    /// 打开后的第一帧把焦点交给「显示文字」输入框。
    focus_text: bool,
}

/// 块引用弹窗里的块类型筛选（对齐参考网页 5 项：全部 / 标题 / 段落 / 列表 / 代码）。
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
enum EmbedFilter {
    #[default]
    All,
    Heading,
    Paragraph,
    List,
    Code,
}

/// 插入块引用弹窗：左侧文档、右侧搜索/筛选/块列表/实时预览/语法。
#[derive(Debug, Default)]
struct EmbedDialog {
    open: bool,
    /// true = 插入「块引用」`[[文档#目标]]`；false = 插入「块嵌入」`![[文档#目标]]`。
    block_ref: bool,
    doc: usize,
    filter: EmbedFilter,
    query: String,
    /// 当前选中的条目语法 `![[doc#target]]`。
    selected: String,
    focus_search: bool,
}

/// 书签弹窗：显示当前光标位置 / 选中书签的位置，以及「我的书签」列表。
#[derive(Default)]
struct BookmarkDialog {
    open: bool,
    /// 当前高亮 / 刚点击的书签 id。
    selected: Option<String>,
}

/// 插入视频弹窗：粘贴 B 站分享链接，确认后插入 ```video 围栏。
#[derive(Default)]
struct VideoDialog {
    open: bool,
    /// 粘贴板里的链接原文，解析成功后才落到文档。
    url: String,
    focus_url: bool,
    /// 提交失败时的行内错误提示（替换旧的状态栏提示）。
    error: Option<String>,
}

/// 插入文件弹窗：地址可以是远程链接，也可以是本地文件路径。
///
/// 名称留空时按地址末段自动推断（`name_of`），用户可以改——远程链接的最后一段
/// 常常是 `download?id=123` 这类没法看的名字。
#[derive(Default)]
struct AttachmentDialog {
    open: bool,
    /// 链接或本地路径原文。
    url: String,
    /// 显示名，空串表示按地址推断。
    name: String,
    focus_url: bool,
    /// 提交失败时的行内错误提示。
    error: Option<String>,
}

/// 插入图片弹窗的来源页签：本地图片（写本地路径）/ 上传图床（本地图片上传后写图床 URL）/ 截图粘贴。
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
enum ImageDialogTab {
    #[default]
    Local,
    Host,
    Paste,
}

/// 插入图片弹窗（卡片样式参考 `markdown-toolbar.html#imgModal`）：
/// 本地图片 / 上传图床 / 截图粘贴三个来源页签 + 预览卡片 + 底部提示与操作按钮。
#[derive(Default)]
struct ImageInsertDialog {
    open: bool,
    tab: ImageDialogTab,
    /// 选中的本地图片（「本地图片」与「上传图床」两个页签共用同一份选中文件）。
    local_path: Option<std::path::PathBuf>,
    local_name: String,
    local_size: u64,
    /// SVG 本地图片的栅格化预览纹理（位图走 `ImageCache`）。
    local_svg_texture: Option<egui::TextureHandle>,

    /// 截图粘贴选中的剪贴板图片（原始像素 + 预览纹理）。
    paste_image: Option<egui::ColorImage>,
    paste_texture: Option<egui::TextureHandle>,
    paste_bytes: u64,
    /// 预览纹理自增序号，保证每次新截图生成独立纹理名。
    paste_seq: u64,
    /// 用户手动点过「清除截图」后，切回页签不再自动把同一张剪贴板图塞回来。
    paste_cleared: bool,
}

/// Mermaid 工作室弹窗：独立窗口外壳，内部是 `MermaidStudio` 状态。
#[derive(Default)]
struct MermaidDialog {
    open: bool,
    /// true = 用 eframe 子 viewport 显示，可拖到主窗口之外。
    detached: bool,
    /// 每次打开递增；不同 Window id 保证嵌入态的 default_size 重新生效。
    open_seq: u32,
    /// 编辑已有 Mermaid 块时的块下标；新建模式为 `None`。
    target_block: Option<usize>,
    studio: crate::mermaid::MermaidStudio,
}

/// 架构图编辑器弹窗：顶部选项卡 + 中间自绘画布 + 右侧快捷抽屉。
#[derive(Default)]
struct ArchitectureDialog {
    open: bool,
    /// true = 用 eframe 子 viewport 显示，可拖到主窗口之外。
    detached: bool,
    /// 每次打开递增；不同 Window id 保证嵌入态的 default_size 重新生效。
    open_seq: u32,
    /// SlotMap 节点 + Vec 连线的数据层，写回文档前只改这里。
    graph: markd_ui_architecture::ArchitectureGraph,
    /// 平移缩放、拖拽、连线中的画布状态。
    canvas: markd_ui_architecture::ArchitectureCanvas,
    /// 顶部功能区页签：0 开始 / 1 插入 / 2 样式 / 3 画布 / 4 导出。
    ribbon_tab: usize,
    /// 右侧抽屉是否展开。
    drawer_open: bool,
    /// 新建 = None；编辑已有块 = Some(块下标)。
    target_block: Option<usize>,
    /// 导出页里的 Mermaid 文本框。
    mermaid_text: String,
    /// 从图形库拖到画布时暂存的预设。
    drag_preset: Option<crate::app::dialogs::architecture::ShapePreset>,
    /// 画布左侧图形库面板是否展开。
    library_open: bool,
    /// 图形库面板宽度，可由用户拖动分隔条调整。
    library_width: f32,
    /// Ribbon 中复用的编译期 SVG 图标纹理缓存。
    icon_cache: markd_ui_icons::icons::IconCache,
    /// 字体颜色下拉里的“最近使用颜色”。
    recent_colors: Vec<egui::Color32>,
    /// 字体类型下拉里的“最近使用字体”：存 node.style.font_family 的原值
    /// （含系统字体的 "sys:" 前缀），选中时去重置顶，上限 8 个。
    recent_fonts: Vec<String>,
    /// 无选中节点时字体栏显示的默认字体；选中字体时同步更新，新建节点沿用。
    default_font_family: String,
    /// 格式刷暂存的节点样式覆盖。
    format_brush: Option<markd_ui_architecture::NodeStyleOverride>,
    /// Ribbon 工具下拉的当前状态。
    shape_tool: u8,
    connector_tool: u8,
    /// 四个工具按钮的单选激活态（持久高亮）。
    active_tool: crate::app::dialogs::architecture::ActiveTool,
    /// 自动换行开关；None=尚未设置，按默认开启（与文本节点默认 text_wrap=true 一致）。
    auto_wrap: Option<bool>,
    /// 新插入文本节点的默认尺寸策略；None=按默认贴合文字（与 ArchNode 默认一致）。
    text_auto_size: Option<bool>,
    /// 当前选中的样式预设索引。
    style_preset: usize,
    /// 插入选项卡当前打开的输入浮层类型。
    insert_kind: Option<crate::app::dialogs::architecture::InsertKind>,
    /// 插入浮层里的文本内容。
    insert_text: String,
    /// 模板插入浮层里选中的模板。
    insert_template: Option<markd_ui_architecture::TemplateKind>,
    /// 画布水印文本，空字符串表示不显示。
    watermark: String,
    /// 插入注释弹窗：None=未打开。
    annotation_dialog: Option<crate::app::dialogs::architecture::AnnotationDialogState>,
    /// 批量替换颜色弹窗：None=未打开。
    replace_color_dialog: Option<crate::app::dialogs::architecture::ReplaceColorDialogState>,
    /// 主题样式弹窗里的分类筛选：0 全部 / 1 商务风 / 2 工程风 / 3 时尚风 / 4 简约风。
    theme_category: usize,
    /// 插入竖排文本弹窗：None=未打开。
    vertical_text_dialog: Option<crate::app::dialogs::architecture::VerticalTextDialogState>,
    /// 插入评论弹窗：None=未打开。
    comment_dialog: Option<crate::app::dialogs::architecture::CommentDialogState>,
    /// 添加矢量文本弹窗：None=未打开。
    vector_text_dialog: Option<crate::app::dialogs::architecture::VectorTextDialogState>,
    /// 时间线模板选择弹窗：None=未打开。
    timeline_dialog: Option<crate::app::dialogs::architecture::TimelineDialogState>,
    /// 确认插入时间线并勾选「同时打开时间线相关图库」后，强制展开图形库的「智能图形」分类。
    library_force_smart_open: bool,
    /// 插入表格弹窗：None=未打开；Some 存当前输入的行列数。
    table_dialog: Option<crate::app::dialogs::architecture::TableDialogState>,
    /// 模板选择弹窗是否打开。
    template_dialog: bool,
    /// 模板选择弹窗的浏览状态（左栏选中分类、搜索关键词、展开的分类组）。
    template_state: crate::app::dialogs::architecture::TemplateBrowserState,
    /// 导出配置弹窗：None=未打开。
    export_dialog: Option<crate::app::dialogs::architecture::ExportDialogState>,
    /// 「画布大小」弹窗是否打开。
    canvas_size_dialog: bool,
    /// 「画布大小」弹窗里编辑中的宽高（世界坐标像素）。
    canvas_size_w: f32,
    canvas_size_h: f32,
    /// 「水印设置」弹窗是否打开。
    canvas_watermark_dialog: bool,
    /// 「水印设置」弹窗里编辑中的水印草稿。
    canvas_watermark_draft: markd_ui_architecture::CanvasWatermark,
    /// 公式弹窗：None=未打开；Some 存当前 LaTeX 源码。
    latex_dialog: Option<crate::app::dialogs::architecture::LatexDialogState>,
    /// 链接弹窗：None=未打开；Some 存当前输入的链接。
    link_dialog: Option<String>,
    /// 图表弹窗：None=未打开；Some 存当前编辑的图表类型、标题与数据。
    chart_dialog: Option<crate::app::dialogs::architecture::ChartDialogState>,
    /// 金融图表模板选择弹窗是否打开。
    finance_dialog: bool,
    /// 地图选择弹窗：None=未打开；Some 存当前分类、选中地图与（编辑时）节点。
    map_dialog: Option<crate::app::dialogs::architecture::MapDialogState>,
    /// 架构图操作提示（应用模板、导出完成、图片上传/解码、快捷操作反馈等），
    /// 以画布底部居中的轻提示浮层展示，1.5 秒后自动淡出。
    image_notice: Option<String>,
    /// 轻提示当前展示的文案（用于识别新消息并重新计时）。
    notice_seen: Option<String>,
    /// 轻提示开始展示的时间（egui 秒）。
    notice_at: Option<f64>,
    /// 图片菜单：点击图片按钮后弹出「上传本地图片 / 上传网络图片」两个选项。
    image_menu_open: bool,
    /// 后台 SVG 矢量化任务：None=空闲；Some 时 UI 显示进度并轮询结果（本地图片）。
    image_task: Option<markd_ui_architecture::SvgConvertJob>,
    /// 后台图床上传任务：None=空闲；Some 时 UI 显示进度并轮询结果（网络图片）。
    image_upload_task: Option<crate::app::dialogs::architecture::ImageUploadJob>,
    /// 「大小」菜单里的视图单位：0 = 毫米，1 = 厘米，2 = 像素。
    size_view_unit: u8,
    /// 「大小」菜单里的精确度：0 = 0，1 = 0.0，2 = 0.00。
    size_view_precision: u8,
    /// 是否记住视图单位/精确度选择（下次打开架构图时沿用）。
    size_remember: bool,
    /// 修改宽高时是否锁定纵横比（链环按钮）。
    size_lock_aspect: bool,
}

/// 插入思维导图弹窗：左边是缩进大纲，右边是实时预览。
/// 文档里存的仍是标准 ```mermaid mindmap 围栏，这里只编辑它的正文。
#[derive(Default)]
struct MindMapDialog {
    open: bool,
    /// 每行一个节点，4 个空格为一级缩进（与 Mermaid 示例一致）。
    text: String,
    /// 画布里点中的节点对应的源码行；结构按钮作用于这一行。
    selected_line: Option<usize>,
    /// Ctrl+A 全选所有节点：此时快捷加粗等按钮作用于整张图。
    select_all: bool,
    /// 画布上框选出来的多行节点；删除等结构操作会一起处理。
    selected_lines: Vec<usize>,
    /// 正在画布上直接改文字的节点行；None 表示没有进行中的编辑。
    editing_line: Option<usize>,
    edit_buffer: String,
    /// 编辑框里隐藏的标记前缀（如 `ri:circle`），提交时原样拼回，避免用户看到源码。
    edit_mark_prefix: String,
    /// 双击命中的节点矩形，用来把输入框盖在节点原位置上。
    edit_rect: Option<egui::Rect>,
    /// 正在拖动的节点：(行号, 起始中心, 按下坐标, 半宽高)。
    drag: Option<(usize, egui::Vec2, egui::Pos2, egui::Vec2)>,
    /// 框选起点：必须跨帧保存，否则松开鼠标那一帧起点已丢失，框选永远不生效。
    box_start: Option<egui::Pos2>,
    /// 空白拖拽平移的起点，同样跨帧保存。
    pan_start: Option<egui::Pos2>,
    /// 平移开始时的滚动偏移。
    pan_origin: egui::Vec2,
    /// 新建 = None；编辑已有块 = Some(块下标)。
    target_block: Option<usize>,
    /// 顶部功能区标签：0 开始 / 1 样式 / 2 插入（对齐截图里的三页）。
    ribbon_tab: usize,
    /// 左侧大纲面板是否收起；收起后画布占满整个下半窗口。
    outline_collapsed: bool,
    /// 每次打开递增，用不同 Window id 让 default_size 重新生效，但仍可拖动/缩放。
    open_seq: u32,
    /// 自绘标题栏后由我们记录的窗口位置；None 表示用默认位置。
    pos: Option<egui::Pos2>,
    /// 右侧样式设置面板：是否展开、当前是画布样式还是主题样式。
    settings_open: bool,
    settings_tab: u8,
    /// 主题样式里「文本」「形状」「分支」区块的折叠状态。
    text_open: bool,
    shape_open: bool,
    branch_open: bool,
    /// 骨架下拉的展开状态：默认收起，只显示当前骨架的缩略图。
    skeleton_open: bool,
    /// 画布样式里「骨架」区块的折叠状态。
    /// 画布样式里「布局」区块的折叠状态。
    layout_open: bool,
    /// 画布样式里「主题间距」弹窗的水平/垂直切换。
    spacing_branch_vertical: bool,
    spacing_child_vertical: bool,
    /// 画布滚动偏移；空白处拖拽平移与滚动条共用同一个状态。
    canvas_scroll: egui::Vec2,
    /// 中心主题拖动时，记录按下那一刻的画布滚动值（支持上下左右平移）。
    drag_scroll0: egui::Vec2,
    /// 弹窗打开后是否已经按内容尺寸把画布滚动到中心。
    canvas_centered: bool,
    /// 方向 / 配色 / 背景 / 形状，写回围栏里的 `%% markd-style` 注释。
    style: MindStyle,
    /// 右侧「创建风格」生成的会话内预设，点卡片即可套用。
    custom_styles: Vec<MindStyle>,
    /// 打开后的第一帧把焦点交给大纲输入框。
    focus_text: bool,
    /// 大纲编辑的撤销 / 重做快照（只存文字，样式改动不追溯）。
    undo: Vec<String>,
    redo: Vec<String>,
    /// 顶栏「查找替换」展开条。
    find_open: bool,
    find: String,
    replace: String,
    /// 画布缩放倍率；底部 ± 按钮与百分比共用。
    zoom: f32,
    /// 底部状态栏的拖动模式：开启后在画布任意位置拖动都平移视图。
    pan_mode: bool,
    /// 是否已脱离主窗口，放进独立原生窗口里。
    detached: bool,
    /// 「标注 / 超链接 / 概要 / 水印」共用的行内输入框。
    prompt: Option<MindPrompt>,
    prompt_text: String,
    /// 节点背景色选择器：Hex 输入缓冲。
    fill_hex: String,
    /// 字体颜色选择器：Hex 输入缓冲。
    text_hex: String,
    /// 最近使用过的节点背景色（只在本次弹窗内保存）。
    recent_colors: Vec<egui::Color32>,
    /// 「更多颜色」「填充类型」两个折叠区的状态。
    picker_more: bool,
    picker_type: bool,
    /// 连线颜色选择器：Hex 输入缓冲、最近使用与「更多颜色」折叠状态。
    line_hex: String,
    line_recent_colors: Vec<egui::Color32>,
    line_picker_more: bool,
    /// 边框颜色选择器的 Hex 缓冲、最近使用与「更多颜色」状态。
    border_hex: String,
    border_recent_colors: Vec<egui::Color32>,
    border_picker_more: bool,
    /// 画布背景选择器：Hex 缓冲、最近使用与「更多颜色」状态。
    canvas_hex: String,
    canvas_recent_colors: Vec<egui::Color32>,
    canvas_picker_more: bool,
    /// 主题间距菜单里「分支主题 / 子主题」当前展示的是否为垂直方向。
    gap_branch_vertical: bool,
    gap_child_vertical: bool,
    /// 「关联」弹窗里选中的目标节点（解析树顺序的下标）。
    relation_target: Option<usize>,
    /// 「导出图片」弹窗：开关、格式、品质、水印、背景、内容范围与预览缩放。
    export_open: bool,
    export_format: MindExportFormat,
    export_high_quality: bool,
    export_watermark: MindExportWatermark,
    export_watermark_text: String,
    export_transparent: bool,
    export_selected_only: bool,
    export_preview_zoom: f32,
    /// 图片按钮的双来源菜单：点击后弹「网络图片（推荐）/ 本地图片」。
    image_menu_open: bool,
    /// 本地图片后台矢量化任务（与架构图同款 vtracer 异步逻辑）。
    image_task: Option<markd_ui_architecture::SvgConvertJob>,
    /// 网络图片后台图床上传任务（与架构图同款校验+上传逻辑）。
    image_upload_task: Option<crate::app::dialogs::architecture::ImageUploadJob>,
    /// 图片操作提示（上传/解码错误），显示在画布工具栏下方。
    image_notice: Option<String>,
}

/// 插入 Git 图弹窗：事件列表 + 实时预览，源码就是标准 Mermaid gitGraph。
/// 分支颜色用 `%% @lane-color <lane> #RRGGBB` 注释承载，Mermaid 侧当普通注释忽略。
#[derive(Default)]
struct GitGraphDialog {
    open: bool,
    /// 完整围栏正文（含 `gitGraph` 头行与颜色注释行）。
    text: String,
    /// 事件列表中选中的源码行。
    selected_line: Option<usize>,
    /// 双击后原地编辑的行。
    editing_line: Option<usize>,
    edit_buffer: String,
    /// 分支 / 切换 / 合并用的名称输入。
    add_name: String,
    /// 提交说明 / 合并标签输入。
    add_message: String,
    /// 颜色面板当前选择的分支。
    lane_name: String,
    /// 颜色面板当前选择的颜色。
    lane_rgb: [u8; 3],
    /// 「导入仓库」后的结果提示（路径 / 提交数 / 错误）。
    repo_hint: String,
    /// 导入时间窗，YYYY-MM-DD；空表示不限。
    since_date: String,
    until_date: String,
    /// 当前点击选中的提交下标（提交按 DAG 顺序，界面反向显示）。
    selected_commit: Option<usize>,
    /// 详情面板的可编辑字段。
    detail_message: String,
    detail_author: String,
    detail_time: String,
    /// 点击节点后的轻量提示：位置与自动消失时间。
    tooltip_pos: Option<egui::Pos2>,
    tooltip_until: Option<std::time::Instant>,
    /// 「切换分支」选择弹窗是否打开。
    checkout_picker_open: bool,
    /// 「合并分支」选择弹窗是否打开。
    merge_picker_open: bool,
    /// 「新建分支」弹窗是否打开，以及选中的源分支。
    branch_picker_open: bool,
    branch_source: String,
    /// 新建分支弹窗的快捷类型：main / develop / feature。
    branch_kind: String,
    /// Git Tag 弹窗是否打开，以及待填写的版本号。
    tag_picker_open: bool,
    tag_version: String,
    /// 变基弹窗：把 rebase_source 变基到 rebase_target 之上。
    rebase_picker_open: bool,
    rebase_source: String,
    rebase_target: String,
    /// 变基后是否把 target 快进到 source（让两个分支完全一致）。
    rebase_fast_forward: bool,
    /// 「压缩提交」弹窗：把分支最近 N 个提交合成一个。
    squash_picker_open: bool,
    squash_branch: String,
    squash_count: String,
    squash_message: String,
    /// 「提交」弹窗：提交说明 / 作者 / 时间 / ID。
    commit_dialog_open: bool,
    commit_dialog_message: String,
    commit_dialog_author: String,
    commit_dialog_time: String,
    commit_dialog_id: String,
    remote_url: String,
    remote_name: String,
    clone_url: String,
    /// 克隆目标路径（直接在输入框填写，避免原生文件夹对话框卡住）。
    clone_target: String,
    /// Git Init 弹窗：在指定目录创建真实本地仓库。
    git_init_picker_open: bool,
    git_init_dir: String,
    /// 远程页签里需要填路径的操作弹窗（增/关联/克隆）。
    remote_add_dialog_open: bool,
    link_pull_dialog_open: bool,
    clone_dialog_open: bool,
    /// 「查看关联」弹窗：展示本地分支与远程跟踪分支的对应关系。
    remote_view_open: bool,
    /// 「初始化远程仓库」弹窗：在指定路径建裸仓库并与当前本地仓库关联。
    remote_init_open: bool,
    remote_init_dir: String,
    /// 「推送分支」弹窗：选本地分支 → 远程分支名。
    push_dialog_open: bool,
    push_local_branch: String,
    push_remote_branch: String,
    push_remote_name: String,
    /// 提交模式：false=画布编辑（只改源码，不碰磁盘）；true=真实仓库（git commit 落盘）。
    commit_mode_real: bool,
    /// 当前仓库上次 fetch 的时间描述（导入仓库时刷新）。
    last_fetch_label: String,
    /// 当前仓库路径（远程操作复用，避免每次弹文件选择框）。
    repo_path: String,
    /// 顶部功能区页签：0 开始 / 1 插入 / 2 样式。
    ribbon_tab: usize,
    /// 左侧事件大纲是否展开（思维导图那套的 outline 对应物）。
    outline_open: bool,
    /// 右侧插入功能栏是否展开。
    insert_panel_open: bool,
    /// 新建 = None；编辑已有块 = Some(块下标)。
    target_block: Option<usize>,
    /// 每次打开递增，不同 Window id 保证 default_size 生效。
    open_seq: u32,
    /// true = 用 eframe 子 viewport 显示，可拖到主窗口之外。
    detached: bool,
    /// 保存的窗口几何只在打开的第一帧喂给 ViewportBuilder，避免每帧 patch 造成窗口振荡。
    geometry_applied: bool,
}

/// 思维导图弹窗里需要输入一小段文字的动作。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MindPrompt {
    Note,
    Link,
    Summary,
    Watermark,
    /// 外框没有输入内容，只需要一个确认浮窗。
    Frame,
    /// 关联两个节点：选择目标节点，可附一段说明。
    Relation,
    /// 给选中节点打标签：输入区 + 自动排序开关 + 已有标签 chips。
    Tags,
}

/// 「导出图片」弹窗的输出格式。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
enum MindExportFormat {
    #[default]
    Png,
    Jpg,
    Svg,
}

impl MindExportFormat {
    fn label(self) -> &'static str {
        match self {
            Self::Png => "PNG",
            Self::Jpg => "JPG",
            Self::Svg => "SVG",
        }
    }
}

/// 「导出图片」弹窗的水印选项。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
enum MindExportWatermark {
    #[default]
    None,
    Custom,
    Default,
}

/// 字体颜色调色板状态：色板 / 自定义颜色页 / 取色器。
/// 确认时给选中文字（或整行）包一层 `<span style="color:#RRGGBB">`，
/// 复用内嵌 HTML 的解析/渲染/导出链路。
#[derive(Clone)]
struct FontColorDialog {
    open: bool,
    /// 当前最近一次选中的颜色（sRGB 三通道）。
    rgb: [u8; 3],
    /// 「更多填充色 / 其他字体颜色」子页是否展开。
    custom_open: bool,
    /// 拾色器里刚改动、等待鼠标松开/关闭弹窗时提交的颜色。
    pending_rgb: Option<[u8; 3]>,
    eyedropper: FontColorEyedropper,
}

impl Default for FontColorDialog {
    fn default() -> Self {
        Self {
            open: false,
            rgb: [0xD9, 0x3A, 0x3A],
            custom_open: false,
            pending_rgb: None,
            eyedropper: FontColorEyedropper::default(),
        }
    }
}

/// 高亮颜色弹窗状态：在工具条「高亮」按钮下方展开，选色后立即关闭。
#[derive(Clone, Default)]
struct HighlightDialog {
    open: bool,
    /// 本帧弹窗的实际矩形：交给编辑区 `pointer_guard`，避免点选/关闭弹窗
    /// 被正文层误判为「点在编辑区」而清掉原本的选区。
    last_rect: Option<egui::Rect>,
    /// 拾色器里刚改动、等待鼠标松开/关闭弹窗时提交的颜色。
    pending_rgb: Option<[u8; 3]>,
}

/// 取色器状态：关闭调色板后先隐去浮层请求一帧窗口截图，再在覆盖层上点击取色。
#[derive(Clone, Default)]
struct FontColorEyedropper {
    active: bool,
    capture_pending: bool,
    /// 请求截图的那一帧不画覆盖层，避免把提示条/十字线拍进待取色的画面。
    skip_overlay_frame: bool,
    image: std::sync::Arc<std::sync::Mutex<Option<egui::ColorImage>>>,
}

/// PDF 排版引擎安装引导弹窗：检测不到 Typst / XeLaTeX / WeasyPrint 时弹出。
/// 保存待重试的 PDF 导出目标与导出属性，安装成功后自动继续之前的导出，无需用户再点一次。
#[derive(Default)]
struct PdfEngineInstallDialog {
    open: bool,
    /// 是否展开「手动安装方法」与本地可执行文件选择。
    show_manual: bool,
    pending_target: Option<PathBuf>,
    pending_options: Option<crate::pandoc::PandocExportOptions>,
    /// 安装进度文案与比例（0..=1）。
    progress_text: String,
    progress_ratio: f32,
    /// 安装失败或手动检测失败的中文提示。
    error: String,
}

/// 找不到 Pandoc 时的安装引导弹窗（安装包不再内置 Pandoc）。
/// 挂起本次导出的目标与选项，用户安装/选择成功后自动继续。
#[derive(Default)]
struct PandocInstallDialog {
    open: bool,
    pending_target: Option<PathBuf>,
    pending_format: Option<crate::pandoc::ExportFormat>,
    pending_options: Option<crate::pandoc::PandocExportOptions>,
    /// 选择文件或重新检测失败时的中文提示。
    error: String,
}

/// 一个标签页的完整文档状态。除活动标签外，其余标签的状态都暂存在这里，
/// 切换时与 MarkdApp 上的 doc/editor/outline/stats 字段整体换出换入。
struct TabState {
    doc: Document,
    editor: EditorState,
    outline: Vec<OutlineItem>,
    stats: crate::document::Stats,
}

/// 标签页类型：普通 Markdown 文档，或内置页面（个人中心 / MarkdAI）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
enum TabKind {
    #[default]
    Document,
    /// 账号「个人中心」页（不是文档，没有路径，也不需要保存；同一时刻最多一个）。
    Profile,
    /// MarkdAI 智能体页（不是文档，没有路径，也不需要保存；同一时刻最多一个）。
    MarkdAi,
}

/// 一个标签页：只有元信息常驻，重状态在 state 里（活动标签的 state 为 None）。
struct Tab {
    /// 标签唯一编号，用于区分 egui 状态下不同标签的编辑控件。
    uid: u64,
    /// 文档标签或内置页面。
    kind: TabKind,
    /// 已落盘的文档路径；未命名的新文档为 None。
    path: Option<PathBuf>,
    /// 未命名文档的编号，用来区分多个空白标签并生成默认文件名。
    seq: usize,
    state: Option<TabState>,
}

pub struct MarkdApp {
    doc: Document,
    config: Config,
    theme: Theme,
    editor: EditorState,
    /// 编辑区右下角悬浮跳转按钮（开头 ↔ 结尾自动切换）的动画与感应区状态。
    jump_buttons: jump_buttons::JumpButtons,
    /// 选中文字后的轻量快捷工具栏（与参考网页 `.selbar` 对齐）。
    selbar: markd_ui_selbar::State,
    /// 上一帧编辑区滚动偏移：滚动时收起快捷栏，直到选区变化。
    selbar_scroll: f32,
    /// 选中文字快捷栏的锚点缓存：点工具栏/调色板导致编辑框暂时失焦时仍能保持原位。
    selbar_anchor: Option<egui::Rect>,
    images: ImageCache,
    /// 侧栏文件树图标纹理缓存（SVG 在首次显示时栅格化）。
    icons: crate::icons::IconCache,
    root: Option<PathBuf>,
    tree: Vec<FileNode>,
    /// 主界面目录浏览页（工作空间 / 桌面 / 文稿）的当前根目录。
    home_tree_root: Option<PathBuf>,
    /// 主界面目录浏览页的目录树（含所有文件，不只 Markdown）。
    home_tree: Vec<FileNode>,
    expanded: HashSet<PathBuf>,
    outline: Vec<OutlineItem>,
    /// 缓存统计结果：Document::stats() 是 O(全文) 的，不能每帧都算。
    stats_cache: crate::document::Stats,
    stats_at: std::time::Instant,
    side_tab: SideTab,
    /// 侧栏大纲里被折叠的条目下标（按 outline 顺序）。
    outline_folded: HashSet<usize>,
    /// 大纲是否收起成 58px 图标窄栏（对应参考页 `outline-collapsed`）。
    menu: Option<MenuKind>,
    workspace_input: String,
    /// 首页搜索框内容。
    home_search: String,
    /// 首页「最近文档」排序：0 按最近编辑时间倒序（默认）、1 按名称、2 按大小。
    home_sort: u8,
    /// 首页「最近文档」文件类型筛选：0 全部、1 本地文件、2 云盘文件、3 其他文件。
    home_type_filter: u8,
    /// 首页「最近文档」列表是否被一键隐藏（仅本次会话，按钮可再显示）。
    home_recent_hidden: bool,
    /// 首页「添加标签」小弹窗当前操作的文件路径。
    tag_dialog_path: Option<PathBuf>,
    /// 首页「添加标签」弹窗里的输入草稿。
    tag_input: String,
    /// 首页「新建标签」小弹窗是否打开。
    new_tag_dialog: bool,
    /// 首页「新建标签」弹窗里的输入草稿。
    new_tag_input: String,
    /// 首页侧栏「标签」折叠分组是否展开，默认展开。
    home_tags_expanded: bool,
    /// 首页侧栏「云文件」折叠分组是否展开，默认展开。
    home_cloud_expanded: bool,
    /// 首页侧栏「位置 / 云盘 / 本地」三个分组的展开状态：默认只展开「位置」。
    home_nav_groups: [bool; 3],
    /// 云文件分组下当前子页面：0 云服务器（FTP）、1 光压网盘。
    home_cloud_sub: usize,
    /// 首页当前选中的标签筛选项（如「红色」）；None 表示查看所有标签。
    home_tag_filter: Option<String>,
    /// 首页侧栏选中的导航项下标（HOME_NAV 顺序）。目前只是高亮占位，业务后续再接。
    home_nav: usize,
    /// 主界面左侧功能栏宽度（拖拽分隔条调整）；0 表示使用默认物理宽度。
    home_rail_width: f32,
    /// 主界面右侧消息抽屉是否展开（点击顶栏通知按钮切换）。
    message_drawer_open: bool,
    /// 账号中心：登录 / 注册弹窗、登录态与后台请求调度。
    account: account::AccountUi,
    /// 「个人中心」页：当前页签、登录设备列表与后台请求调度。
    profile: profile::ProfileUi,
    /// 会员体系：权益缓存、套餐 / 订单 / 兑换后台任务与升级引导 / 收银台弹窗。
    membership: membership::MembershipUi,
    /// 许可心跳（作为许可条件的遥测）：安装标识、签名凭证与企业能力门控。
    license: license::LicenseUi,
    palette: Palette,
    search: SearchPanel,
    /// 文档内查找/替换弹窗（Cmd/Ctrl+F、Ctrl+H）。
    find: FindPanel,
    graph: GraphPanel,
    stats: WritingStats,
    backup: crate::app::dialogs::backup::BackupUi,
    /// 状态栏「本地备份」设置弹窗状态。
    local_backup_settings: crate::app::dialogs::local_backup::LocalBackupDialog,
    /// 状态栏「统计」上弹小窗状态（字数 / 字符数 / 行数）。
    status_stats: status_stats::PopupState,
    /// 状态栏消息通知按钮：未读红点、最近消息列表与上弹小窗状态。
    status_notify: status_notify::State,
    status: String,
    /// 轻提示弹窗：(文案, 弹出时间)。复制代码等操作的浮动反馈，淡出后自动清除。
    toast: Option<(String, f64)>,
    /// 待弹出的轻提示：`open_file` 这类没有 `egui::Context` 的入口先记下文案，
    /// 由下一帧统一转成 `notify` 弹出（带正确时间戳）。
    pending_notice: Option<String>,
    about: bool,
    table_dialog: bool,
    /// 插入表格轻弹窗的可选标题输入缓冲。
    table_caption_text: String,
    /// 插入表格轻弹窗当前选中的行数（含表头，2–20）与列数（1–10）。
    table_picker_rows: usize,
    table_picker_cols: usize,
    /// 轻弹窗锚定的光标/选区矩形。
    table_picker_anchor: Option<egui::Rect>,
    /// 上一帧轻弹窗实际矩形，用于判断点击弹窗外关闭。
    table_picker_rect: Option<egui::Rect>,
    /// 打开当帧的点击来自工具条，不能立刻按「点击弹窗外」关闭。
    table_picker_just_opened: bool,
    /// 表格卡片「标题」按钮 / 点击标题打开的标题编辑弹窗。
    table_caption_dialog: Option<crate::app::dialogs::table_dialog::TableCaptionDialogState>,
    /// 插入链接弹窗。
    link_dialog: LinkDialog,
    /// 插入锚点弹窗（本文/跨文件标题跳转、自定义 `<a id>`）。
    anchor_dialog: AnchorDialog,
    /// 插入块引用弹窗（全库检索可引用块 + 预览 + 语法）。
    embed_dialog: EmbedDialog,
    /// 块引用索引（全库可嵌入块、映射与反链）；渲染层经 ctx 临时数据读取。
    embed_index: std::sync::Arc<crate::embed::EmbedIndex>,
    /// 上次建索引时的标签/修订签名，变化时自动刷新。
    embed_index_sig: Vec<(u64, u64, Option<PathBuf>)>,
    /// 强制下一帧重建索引（打开文档、插入引用、保存完成等）。
    embed_index_dirty: bool,
    /// 上次重建索引的时间（避免连续输入时每个按键都全库扫描）。
    embed_index_at: std::time::Instant,
    /// 书签弹窗（位置信息 + 我的书签列表 + 添加 / 删除 / 跳转）。
    bookmark_dialog: BookmarkDialog,
    /// 下一帧打开文章时置顶右上角「我的书签」提示卡（用一次就清）。
    bookmark_tip_pending: bool,
    /// 提示卡展示期间缓存的书签总数（只在弹出那一帧算一次，不能每帧扫全文）。
    bookmark_tip_count: usize,
    /// 提示卡里最多展示 3 条最近书签的摘要。
    bookmark_tip_items: Vec<crate::anchor::Bookmark>,
    /// 右上角「我的书签」提示卡的自动隐藏时刻（egui 时间，秒）。
    bookmark_tip_until: Option<f64>,
    /// 插入视频弹窗。
    video_dialog: VideoDialog,
    /// 插入文件弹窗（本地附件 / 远程链接）。
    attachment_dialog: AttachmentDialog,
    /// 插入图片弹窗（网络图床 / 本地图片）。
    image_dialog: ImageInsertDialog,
    /// 架构图编辑器弹窗（独立窗口外壳，功能待接入）。
    architecture_dialog: ArchitectureDialog,
    /// Mermaid 工作室弹窗（独立 viewport 窗口：分类 + 配置选项卡 + 实时代码）。
    mermaid_dialog: MermaidDialog,
    /// 编辑文档元数据（YAML Front Matter）弹窗。
    yfm_modal: Option<dialogs::yfm_modal::YfmModal>,
    /// 「开始 → 列表」样式选择弹窗状态。
    list_picker: list_picker::ListPickerState,
    /// 「插入 → 内容提示」类型选择弹窗是否打开。
    callout_picker_open: bool,
    /// 「插入 → 活表」模板选择 / 调整 / 自定义字段弹窗状态。
    live_table_picker: markd_ui_livetable::PickerState,
    /// 插入思维导图弹窗（缩进大纲 + 实时树预览）。
    mindmap_dialog: MindMapDialog,
    /// 插入 Git 图弹窗（提交事件列表 + 实时提交历史预览）。
    git_graph_dialog: GitGraphDialog,
    /// 字体颜色弹窗（色板 / 自定义色，写 `<span style="color:…">`）。
    font_color_dialog: FontColorDialog,
    /// 高亮颜色弹窗（默认高亮 / 预设底色 / 清除高亮）。
    highlight_dialog: HighlightDialog,
    emoji_picker: markd_ui_emoji::EmojiPickerState,
    /// 行内标签背景色弹窗状态。
    tag_pop: tag_pop::TagPopState,
    /// 「插入行内代码」样式轻弹窗状态。
    pub(super) inline_code_popup: inline_code_popup::InlineCodePopupState,
    /// 批注弹窗（标签 + 正文，写 `<span data-note="…" data-tag="…">`）。
    comment_dialog: dialogs::comment::CommentManager,
    /// Pandoc 导出格式选择弹窗。
    pandoc_dialog: PandocExportDialog,
    /// 未检测到 Pandoc 时的安装引导弹窗。
    pandoc_install_dialog: PandocInstallDialog,
    /// 工具页「PDF 导出」的排版与路径配置弹窗。
    pdf_export_dialog: PdfExportDialog,
    /// PDF 排版引擎一键安装引导弹窗。
    pdf_engine_dialog: PdfEngineInstallDialog,
    /// 后台下载附件的结果通道：地址自己留着，通道断开（线程意外退出）时好把
    /// 卡片上的「下载中…」摘掉，否则那一栏会永远挂着。
    file_downloads: Vec<(
        String,
        std::sync::mpsc::Receiver<Result<std::path::PathBuf, String>>,
    )>,
    /// Pandoc 导出任务：后台进程 + 代际取消，结果每帧回收。
    pandoc: pandoc_export::PandocExport,
    /// Typst 一键安装任务：后台下载 + 校验 + 解压 + 复验。
    pdf_engine_install: pdf_engine_install::PdfEngineInstall,
    /// PDF 打印任务：浏览器无头转换 + 代际取消。
    pdf: pdf_export::PdfExport,
    /// 自研 PDF 引擎任务：独立于浏览器导出。
    pub(super) self_pdf: self_pdf::SelfPdfExport,
    /// 找不到可用浏览器时显示的阻塞式提示弹窗。
    pub(super) pdf_browser_prompt: bool,
    link_docs: HashMap<String, Vec<String>>,
    /// 后台线程算好的链接图，算完通过它回传。
    link_rx: Option<std::sync::mpsc::Receiver<HashMap<String, Vec<String>>>>,
    last_autosave: u64,
    /// 上次记录自动备份版本的时间戳（秒），由 `backup_interval_mins` 控制间隔。
    last_backup: u64,
    /// 自动备份上次观察到的活动文档修订号（用于识别文档修改）。
    backup_seen_rev: u64,
    /// 最近一次检测到文档修改的时间戳（秒）；0 表示当前没有待备份修改。
    backup_pending_at: u64,
    /// 自动备份最近一次真正写入版本库的时间戳（秒），用于最小写入间隔。
    backup_last_auto_at: u64,
    /// 崩溃恢复草稿：独立于自动保存与 `doc.path` 的旁路影子，覆盖未命名文档。
    recovery: markd_core::backup::RecoveryStore,
    /// 每个标签最近一次写恢复草稿的时间戳（秒），按标签 key 隔离。
    recovery_at: HashMap<String, u64>,
    /// 启动时扫出的待恢复草稿；Some 时显示恢复提示弹窗。
    recovery_prompt: Option<Vec<markd_core::backup::RecoveryEntry>>,
    /// 关闭窗口前的「有未保存文件」确认弹窗。
    exit_dialog: bool,
    /// 关闭单个有未保存修改的标签页前，待确认的标签下标。
    close_tab_confirm: Option<usize>,
    /// 待确认删除的代码块 / 代码组 / 公式块下标：点「删除」按钮或右键删除项后弹窗，确定才真正删除。
    code_delete_confirm: Option<usize>,
    /// 待确认删除的表格块下标：点「删除表格」后弹窗，确定才真正删除。
    table_delete_confirm: Option<usize>,
    /// 后台图床上传任务；完成后自动把本地链接替换成远程 URL。
    image_uploads: Vec<std::sync::mpsc::Receiver<ImageUpload>>,
    /// 直接 Ctrl+V 粘贴图片的后台落盘任务：PNG 写进 `images/` 后回收。
    clipboard_image_saves: Vec<ClipboardImageSave>,
    /// 插入本地图片后的后台无损压缩任务：完成后让纹理缓存重新解码。
    local_image_optimizes: Vec<LocalImageOptimizeJob>,
    /// 当前进行中的一键图片瘦身任务（同一时间只允许跑一批）。
    image_slim_jobs: Vec<ImageSlimJob>,
    /// Base64 内联 / 还原任务；后台逐张完成后替换文档链接。
    image_inline_jobs: Vec<image_tools::ImageInlineJob>,
    /// 当前文档外部图片链接的健康状态：URL -> 检测中 / 正常 / 失效原因。
    image_health: HashMap<String, crate::render::ImageLinkHealth>,
    /// 正在后台检测的外链结果接收端。
    image_health_checks:
        Vec<std::sync::mpsc::Receiver<(String, crate::image_host::ImageLinkCheck, bool)>>,
    /// 已起线程、尚未返回的外链集合（防重复扫描）。
    image_health_inflight: HashSet<String>,
    /// 上一次自动扫描时文档里的外链列表：变化时触发防抖扫描并清理过期记录。
    image_health_last_urls: Vec<String>,
    /// 下一次自动扫描的 egui 时间点（秒）。
    image_health_next_scan: Option<f64>,
    /// 当前这轮是否是手动检查（全部结束后汇总提示一次）。
    image_health_manual_scan: bool,
    /// 用户已选择「不保存」，下次关闭请求直接放行。
    force_quit: bool,
    theme_dirty: bool,
    /// 系统当前是不是深色档（每帧从 egui 同步）。只在「跟随系统」打开时参与主题解析。
    system_dark: bool,
    menu_guard: bool,
    workspace_dialog: bool,
    quick_cache_dir: String,
    quick_cache: Vec<PathBuf>,
    menu_queue: crate::native_menu::CommandQueue,
    terminal: Terminal,
    /// 是否处于全屏显示（运行时窗口状态，不写入配置）。
    fullscreen: bool,
    /// 已发出全屏切换命令、等待窗口后端回报；期间不用旧的 viewport 状态覆盖。
    fullscreen_pending: bool,
    settings: crate::settings::Settings,
    /// 首页：显示欢迎页与最近打开的文件，点标题栏的「首页」按钮切换。
    home: bool,
    /// 云文件（FTP）页面的连接与浏览状态。
    home_ftp: home_ftp::FtpUiState,
    /// 云文件（光压网盘 / 光鸭云盘）页面的连接与浏览状态。
    home_guangyapan: home_guangyapan::GuangyaUiState,
    /// Markd 云盘（同步 / 秒开 / 自定义云盘）界面状态。
    cloud: markd_ui_cloud::CloudUiState,
    /// 云盘页面拖入 Markdown 文件后待选择处理方式的文件列表。
    cloud_drop_choice: Option<dialogs::cloud_drop_choice::CloudDropDialog>,
    /// 首页工作空间列表右键菜单：(目标路径, 弹出位置)。
    workspace_ctx_menu: Option<(PathBuf, egui::Pos2)>,
    /// 工作空间「上传到云服务器」弹窗状态。
    workspace_upload_dialog: home_upload::WorkspaceUploadDialog,
    /// 格式工具条当前选项卡；开始/插入/高级/视图/工具会画出按钮，AI 留白备用。
    toolbar_tab: ToolbarTab,
    /// 工具区折叠：真时工具条只剩 0.7 cm 选项卡行，下半按钮区不画。
    toolbar_collapsed: bool,
    /// 「视图 → 边距」悬浮调节面板的锚点（工具条按钮下缘中心）；None 表示关闭。
    margin_popup: Option<egui::Pos2>,
    /// 「视图 → 滚动同步」悬浮选择面板的锚点；None 表示关闭。
    scroll_sync_popup: Option<egui::Pos2>,
    /// 代码块断点 / 书签标记：块下标 → 行号（1 起）集合（仅本次会话）。
    code_marks: HashMap<usize, Vec<usize>>,
    /// 粘贴代码后的语言识别确认卡片。
    code_guess: Option<code_guess::CodeGuess>,
    /// 块左侧「+」快捷插入轻弹窗：目标块与加号锚点。
    block_plus: Option<block_plus::BlockPlusMenuState>,
    /// 高级选项卡三个公式按钮的模态弹窗状态（行内 / 代码块 / 化学）。
    formula_studio: formula_studio::FormulaStudio,
    /// 「高级 → 公式识别」模态弹窗状态（图片转 LaTeX）。
    formula_ocr: markd_formula_ocr::FormulaOcrState,
    /// 公式弹出框卡片预览的原生形状缓存（复用 RaTeX 排版结果，避免每帧重排）。
    formula_cache: crate::render::FormulaCache,
    /// 右侧 ACP Agent 面板（连接外部编码 Agent、流式会话、权限确认）。
    acp: markd_ui_acp::AcpPanel,
    /// MarkdAI 标签页内的自有智能体面板（仅连接内置 `markd-ai`）。
    markd_ai_acp: markd_ui_acp::AcpPanel,
    /// P2-A 工作区本地检索浮层状态。
    workspace_search: workspace_index_ui::WorkspaceSearchUi,
    /// P2-C 导出前发布前检查面板状态。
    export_precheck: export_ai::ExportPrecheckUi,
    /// MarkdAI 页输入草稿。
    markd_ai_input: String,
    /// MarkdAI 页输入框首次聚焦标记。
    markd_ai_focus: bool,
    /// P1：导出前检查工作流待自动发送的 prompt（打开 MarkdAI 页后提交）。
    markd_ai_auto_prompt: Option<String>,
    /// MarkdAI 模型配置弹窗草稿：`(设置, API Key 明文)`；Some 表示弹窗打开。
    markd_ai_settings_draft: Option<(markd_acp::markd_ai::MarkdAiSettings, String)>,
    /// 保存配置失败时的提示。
    markd_ai_settings_error: Option<String>,
    markd_ai_mcp_probe: Option<std::sync::mpsc::Receiver<markd_acp::mcp_probe::McpProbeResult>>,
    markd_ai_mcp_probe_notice: Option<(bool, String)>,
    /// 下一帧用最新配置重连 MarkdAI。
    markd_ai_reconnect: bool,
    /// 首次进入 MarkdAI 页已经初始化并自动连接过。
    markd_ai_started: bool,
    /// 最近一次处于活动状态的文档标签 uid。
    /// MarkdAI 页没有自己的文档，读写智能体工具都绑定到该标签对应的文档上。
    last_doc_tab_uid: Option<u64>,
    /// MarkdAI 当前显式选定的写入目标文档标签 uid。
    /// `None` 表示自动跟随「最近活动的文档标签」；用户在输入卡选择或智能体调用
    /// 文档切换工具时会写入这里，切换回文档标签再进入 MarkdAI 时复位。
    markd_ai_target_uid: Option<u64>,
    /// 后台静默连接默认智能体的文章上下文自动补全服务。
    completion: completion::CompletionService,
    /// 右侧 AI 助手面板是否展开（由工具条「AI助手」按钮切换）。
    ai_panel_open: bool,
    /// AI 面板里的输入草稿。
    ai_input: String,
    /// 最近一次「发送」的内容：AI 还没接，先留一个接入点。
    ai_last_sent: String,
    /// 打开面板后的第一帧把焦点交给输入框。
    ai_focus: bool,
    /// 超大文档的后台加载任务（进度条浮层的数据源）；None 表示空闲。
    loading_doc: Option<document_loading::DocumentLoading>,
    /// 大文档异步加载完成后需要自动上传到云盘的文件路径（来自「上传并打开」选择）。
    pending_cloud_upload_after_open: Option<PathBuf>,
    /// 所有打开的标签页；为空时只显示首页。
    tabs: Vec<Tab>,
    /// 活动标签下标（tabs 非空时有效）。
    active: usize,
    /// 未命名文档编号自增器。
    untitled_seq: usize,
    /// 标签编号自增器。
    next_uid: u64,
    frame_count: u64,
    /// 文件树右键菜单：显示位置 + 目标路径。
    ctx_menu: Option<(PathBuf, egui::Pos2)>,
    /// 大纲右键菜单的显示位置（展开 / 折叠所有小节）。
    outline_ctx_menu: Option<(egui::Pos2, Option<usize>)>,
    /// 图片右键菜单：目标图片（块号 / 序号 / URL）+ 显示位置；与通用编辑区菜单互斥。
    image_ctx_menu: Option<ImageMenuTarget>,
    /// 图片图注编辑弹窗：目标图片 + 图注输入缓冲 + 是否首次聚焦。
    image_caption_dialog: Option<ImageCaptionDialog>,
    /// 正文书签标记的右键菜单：书签 id + 显示位置。
    bookmark_ctx_menu: Option<(String, egui::Pos2)>,
    /// 目录卡片的右键菜单：目录块下标 + 显示位置。
    toc_ctx_menu: Option<(usize, egui::Pos2)>,
    /// 表格单元格的右键菜单：(块下标, 行, 列, 显示位置)。
    table_ctx_menu: Option<(usize, usize, usize, egui::Pos2)>,
    /// 文件剪贴板：(路径, 是否剪切)。剪切在粘贴成功后才会删除源文件。
    file_clipboard: Option<(PathBuf, bool)>,
    /// 重命名对话框：(原路径, 名称输入缓冲)。
    rename_dialog: Option<(PathBuf, String)>,
    /// 删除确认对话框：待删除路径。
    delete_confirm: Option<PathBuf>,
    /// 新建对话框：(父目录, 是否文件夹, 名称输入缓冲)。
    new_dialog: Option<(PathBuf, bool, String)>,
}

/// 图片图注编辑弹窗状态。
#[derive(Clone, Debug)]
pub(super) struct ImageCaptionDialog {
    pub(super) block: usize,
    pub(super) no: usize,
    pub(super) text: String,
    pub(super) focus: bool,
}

/// 图片右键菜单的目标：哪一块、该段里第几张图、地址以及弹出位置。
#[derive(Clone, Debug)]
pub(super) struct ImageMenuTarget {
    pub(super) block: usize,
    pub(super) no: usize,
    pub(super) url: String,
    pub(super) pos: egui::Pos2,
}

/// 首页上可点的入口。
enum HomeAction {
    New,
    OpenFile,
    Recent(PathBuf),
    /// 点击「工作空间」导航：确保工作空间目录存在并刷新右侧文件列表。
    OpenWorkspace,
    /// 打开工作空间设置对话框。
    WorkspaceSettings,
    /// 打开（或切到）「MarkdAI」内置标签页。
    OpenMarkdAi,
    /// 用系统默认程序打开非 Markdown 文件。
    OpenExternal(PathBuf),
    /// 在右侧工作空间目录树里展开/收起一个文件夹。
    ToggleWorkspaceDir(PathBuf),
    /// 清空首页「最近打开」记录。
    ClearRecent,
    /// 在首页打开本地标准文件夹（HOME_NAV_DESKTOP / HOME_NAV_DOCUMENTS）。
    OpenLocalFolder(usize),
    /// 刷新首页当前打开的本地标准文件夹。
    RefreshLocalFolder,
    /// 切换某个文件的星标状态。
    ToggleStar(PathBuf),
    /// 打开给某个文件新增标签的小弹窗。
    OpenTagDialog(PathBuf),
    /// 打开「新建标签」小弹窗。
    NewTag,
    /// 工作空间列表右键某个文件/文件夹（路径 + 弹出位置）。
    WorkspaceFileMenu(PathBuf, egui::Pos2),
}

/// 后台上传图片的结果：是否替换链接在发起上传时按模式与设置固定下来。
struct ImageUpload {
    /// 插入图片时所在标签页的 uid：切换标签后不要把别的文档改掉。
    tab_uid: u64,
    /// 插入时写进文档的本地 URL（替换目标）。
    old_url: String,
    /// 图片名（用于提示；转 WebP 后是新的远端名）。
    name: String,
    /// 上传前压缩摘要（如“已压缩并转 WebP：3.2 MB → 600 KB”），没有优化时为 None。
    detail: Option<String>,
    /// 上传成功后是否把本地链接换成图床 URL；false 时只提示云端地址。
    replace: bool,
    result: Result<String, String>,
}
