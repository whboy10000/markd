//! Author: aurelianus <aurelianus@126.com>

//! 工作区文件系统：目录扫描、Markdown 读写、配置持久化、路径解析。

use markd_core_theme::theme::{
    ColorOverrides, DEFAULT_HEADING_SPACE_AFTER, DEFAULT_HEADING_SPACE_BEFORE, HeadingAlign,
    HeadingStyle, ListStyle, ParagraphStyle, QuoteStyle, ThemeKind, default_heading_styles,
    default_list_style, default_paragraph_style, default_quote_style,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

fn default_sidebar_header() -> bool {
    true
}

fn default_line_height() -> f32 {
    1.4
}

/// 界面语言。目前只写入配置文件，界面文字仍是中文——设置页的下拉也这么标注，
/// 等真接上多语言再改读取端。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Language {
    #[default]
    #[serde(alias = "zh-CN")]
    ZhCn,
    #[serde(alias = "zh-TW", alias = "zh-Hant")]
    ZhTw,
    En,
    #[serde(alias = "ja", alias = "ja-JP")]
    Ja,
}

/// 本地备份方式：Auto（文档修改后按智能节流备份）、Timed（按时间间隔备份）、Off（关闭自动备份）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum BackupMode {
    #[default]
    Auto,
    Timed,
    Off,
}

impl BackupMode {
    pub fn label(self) -> &'static str {
        match self {
            BackupMode::Auto => "自动备份",
            BackupMode::Timed => "定时备份",
            BackupMode::Off => "关闭备份",
        }
    }
}

impl Language {
    /// 下拉里的显示顺序，对齐参考页：简体中文 / 繁體中文 / English / 日本語。
    pub const ALL: [Language; 4] = [Language::ZhCn, Language::ZhTw, Language::En, Language::Ja];

    pub fn name(self) -> &'static str {
        match self {
            Language::ZhCn => "简体中文",
            Language::ZhTw => "繁體中文",
            Language::En => "English",
            Language::Ja => "日本語",
        }
    }
}

/// 新插入图片的模式。一篇文档可以同时含本地链接和云端链接：
/// 工具条的「本地图片」始终写本地路径，「云端图片」始终上传后写公网 URL。
///
/// `Both`（两者共存，默认）：没有显式选择的路径（剪贴板粘贴等）先写本地链接、
/// 后台上传成功后换成公网 URL，本地副本留在资源目录。
/// `Cloud`（云端模式）：同上但强调云端为主；`Local`（本地模式）：一律不上传。
/// `Auto` 只用于迁移老配置——按当时「图床平台是否启用」推断，升级不悄悄改行为。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ImageInsertMode {
    #[default]
    Auto,
    /// 云端模式：兼容上一版写在配置里的 `host`。
    #[serde(alias = "host")]
    Cloud,
    Local,
    Both,
}

impl ImageInsertMode {
    /// 设置页只暴露这三个明确档位，`Auto` 在界面上显示为推断出来的那一档。
    pub const ALL: [ImageInsertMode; 3] = [
        ImageInsertMode::Cloud,
        ImageInsertMode::Local,
        ImageInsertMode::Both,
    ];

    pub fn label(self) -> &'static str {
        match self {
            ImageInsertMode::Auto => "跟随旧设置",
            ImageInsertMode::Cloud => "云端模式",
            ImageInsertMode::Local => "本地模式",
            ImageInsertMode::Both => "两者共存",
        }
    }

    /// 没有显式指定来源时，这个模式要不要上传图床。
    pub fn uploads(self) -> bool {
        matches!(self, ImageInsertMode::Cloud | ImageInsertMode::Both)
    }
}

fn default_sidebar_width() -> f32 {
    // 5 厘米：egui 的 pt 按 96 pt/英寸 约定换算，5 / 2.54 * 96 ≈ 189。
    189.0
}

fn default_outline_width() -> f32 {
    // 8 厘米：长标题在 5cm 的侧栏里经常只显示一半，大纲单独给更宽的一档。
    // 8 / 2.54 * 96 ≈ 302。
    302.0
}

fn default_ai_panel_width() -> f32 {
    // 右侧 AI 面板默认 9 cm 左右，可拖动分隔线调整并持久化。
    340.0
}

fn default_show_line_numbers() -> bool {
    false
}

fn default_show_workspace_bar() -> bool {
    false
}

/// 左侧导航窗格（文档大纲）的显示模式，对齐参考页 `st.outlineMode` 三态：
/// 「打开」始终展开、「关闭」始终收起、「默认」沿新建/拖入文档的默认偏好
/// （当前项目尚未提供新建/拖入偏好开关，均按默认收起处理）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum OutlineMode {
    Open,
    #[default]
    Closed,
    /// 配置文件里写 `"default"`；设置页显示为「默认」。
    #[serde(rename = "default")]
    Auto,
}

impl OutlineMode {
    /// 设置页分段控件的显示顺序，对齐参考页：打开 / 关闭 / 默认。
    pub const ALL: [OutlineMode; 3] = [OutlineMode::Open, OutlineMode::Closed, OutlineMode::Auto];

    pub fn name(self) -> &'static str {
        match self {
            OutlineMode::Open => "打开",
            OutlineMode::Closed => "关闭",
            OutlineMode::Auto => "默认",
        }
    }
}

/// 表格框线样式（设置 → 编辑器 → 表格）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum TableBorderStyle {
    /// 行线 + 列线 + 外框，最完整。
    #[default]
    All,
    /// 只画行分隔线（表头底线加粗），不画列线。
    Horizontal,
    /// 极简：只保留圆角外框，内部无线。
    Minimal,
}

impl TableBorderStyle {
    pub const ALL: [TableBorderStyle; 3] = [
        TableBorderStyle::All,
        TableBorderStyle::Horizontal,
        TableBorderStyle::Minimal,
    ];

    pub fn name(self) -> &'static str {
        match self {
            TableBorderStyle::All => "全部框线",
            TableBorderStyle::Horizontal => "仅横线",
            TableBorderStyle::Minimal => "仅外框",
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub theme: ThemeKind,
    /// 主题跟着系统的深色/浅色走；为真时 `theme` 里的档位只当作手动档记录。
    #[serde(default)]
    pub theme_follow_system: bool,
    /// 界面语言，详见 `Language`：当前只存配置，不参与渲染。
    #[serde(default)]
    pub language: Language,
    pub focus_mode: bool,
    pub typewriter: bool,
    pub source_mode: bool,
    /// 阅读视图：编辑区只读、不可编辑；与源码/专注/打字机视图互斥。
    #[serde(default)]
    pub reading_view: bool,
    pub show_sidebar: bool,
    pub show_outline: bool,
    /// 导航窗格三态；旧配置没有该字段时按「关闭」处理。
    #[serde(default)]
    pub outline_mode: OutlineMode,
    pub auto_save: bool,
    pub font_size: f32,
    /// 源码模式的行距，按字号的倍数算（1.0 = 贴着排）。
    #[serde(default = "default_line_height")]
    pub line_height: f32,
    pub workspace: Option<String>,
    #[serde(default = "default_sidebar_header")]
    pub show_sidebar_header: bool,
    #[serde(default = "default_sidebar_width")]
    pub sidebar_width: f32,
    /// 大纲侧栏宽度（与文件树分开）：标题可能很长，默认比文件栏宽。
    #[serde(default = "default_outline_width")]
    pub outline_width: f32,
    /// 右侧 AI 助手面板宽度；拖动面板左缘的分隔条调整并写入配置。
    #[serde(default = "default_ai_panel_width")]
    pub ai_panel_width: f32,
    #[serde(default = "default_show_workspace_bar")]
    pub show_workspace_bar: bool,
    /// 编辑区上方的格式工具条；首次启动默认隐藏，可在偏好设置中打开。
    #[serde(default = "default_true")]
    pub show_toolbar: bool,
    /// 底部状态栏（视图模式 / 光标行列 / 文件编码 / 写作统计等）；默认显示。
    #[serde(default = "default_true")]
    pub show_statusbar: bool,
    /// 分屏预览滚动同步：默认保持同步，左右两侧一起滚动；关闭后各自独立滚动。
    #[serde(default = "default_true")]
    pub scroll_sync: bool,
    /// 紧凑工具栏：减小按钮/分组间距，一屏显示更多工具。
    #[serde(default)]
    pub compact_toolbar: bool,
    /// 编辑区是否显示行号（源码模式整栏行号 + 混合模式逐块行号）。
    #[serde(default = "default_show_line_numbers")]
    pub show_line_numbers: bool,
    /// 源码模式长行自动换行（默认开启）；关闭后长行保持单行并横向滚动。
    #[serde(default = "default_true")]
    pub source_wrap: bool,
    /// 正文区域到编辑区左边缘的距离（pt）。`None` 表示沿用随视图 / 窗口自适应的默认边距。
    #[serde(default)]
    pub editor_margin_left: Option<f32>,
    /// 正文区域到编辑区右边缘的距离（pt）。`None` 表示沿用随视图 / 窗口自适应的默认边距。
    #[serde(default)]
    pub editor_margin_right: Option<f32>,
    /// 编辑区右侧文档缩略图（滚动条缩略图）：开启后在右缘显示整篇概览，点击/拖动可快速跳转。
    #[serde(default)]
    pub show_minimap: bool,
    /// 右下角悬浮跳转按钮（按滚动位置自动在「前往结尾 / 回到开头」间切换）：
    /// 默认显示，指针进入右下角感应区时出现。
    #[serde(default = "default_true")]
    pub show_jump_button: bool,
    /// 编辑区空行左侧的紫色标记点（标记最新空行位置）。
    #[serde(default = "default_true")]
    pub show_blank_line_marker: bool,

    // ---- 设置弹窗里的可调项（全部带 serde 默认值，兼容旧配置） ----
    #[serde(default = "default_true")]
    pub auto_pair: bool,
    #[serde(default = "default_tab_size")]
    pub tab_size: usize,
    #[serde(default = "default_true")]
    pub highlight_code: bool,
    #[serde(default = "default_auto_save_interval")]
    pub auto_save_interval: u64,
    /// 定时备份间隔（分钟）：定时把当前文档内容记入本地版本库；0 表示不触发定时备份。
    /// 手动保存始终会立即产生版本，不受这个间隔限制。
    #[serde(default = "default_backup_interval_mins")]
    pub backup_interval_mins: u64,
    /// 本地备份方式：自动备份 / 定时备份 / 关闭备份。
    #[serde(default)]
    pub backup_mode: BackupMode,
    /// 本地版本保存周期（天，范围 7–120）：仅保留最近 N 天的备份版本。
    #[serde(default = "default_backup_retention_days")]
    pub backup_retention_days: u64,
    #[serde(default = "default_true")]
    pub restore_last_file: bool,
    /// 首次启动是否已经尝试把 `.md` / `.markdown` 关联到 Markd（安装后首次运行执行一次）。
    /// 只做一次，之后用户在系统里改回其他默认应用不会被再次覆盖。
    #[serde(default)]
    pub file_assoc_initialized: bool,
    #[serde(default)]
    pub last_file: Option<String>,
    /// 上次通过「打开 Markdown 文件」对话框选中文件所在目录。
    /// 下次打开对话框直接从该目录开始，避免每次重新切到桌面 / 文档目录。
    #[serde(default)]
    pub last_open_dir: Option<String>,
    /// 首页「最近打开」列表，最新的排在最前面。
    #[serde(default)]
    pub recent: Vec<String>,
    /// 首页里加星标的文件路径（最近加星的在前面）。
    #[serde(default)]
    pub starred: Vec<String>,
    /// 首页里给文件打的标签：文件路径 -> 标签列表。
    #[serde(default)]
    pub file_tags: BTreeMap<String, Vec<String>>,
    /// 用户在「新建标签」里创建的独立标签（即使还没有绑定文档也要保留）。
    #[serde(default)]
    pub custom_tags: Vec<String>,
    #[serde(default = "default_ui_scale")]
    pub ui_scale: f32,
    #[serde(default = "default_true")]
    pub insert_image_to_assets: bool,
    #[serde(default = "default_assets_dir")]
    pub image_assets_dir: String,
    #[serde(default = "default_true")]
    pub image_relative: bool,
    /// 插入本地图片复制到资源目录后，后台线程无损压缩副本（PNG 重压 / JPEG 去 EXIF）。
    #[serde(default = "default_true")]
    pub image_compress_on_insert: bool,
    /// 上传图床前在后台压缩图片、清理元数据。
    #[serde(default = "default_true")]
    pub image_upload_optimize: bool,
    /// 上传图床前尝试转成有损 WebP（仅在比原格式更小时采用，并同步改扩展名）。
    #[serde(default = "default_true")]
    pub image_upload_webp: bool,
    /// WebP 编码质量 60–95（默认 85：肉眼几乎无损）。
    #[serde(default = "default_image_webp_quality")]
    pub image_webp_quality: u8,
    /// 新插入图片的模式；新配置默认「两者共存」，老配置用 `Auto` 推断。
    #[serde(default)]
    pub image_insert_mode: ImageInsertMode,
    /// 「两者共存」下上传成功后是否仍写本地链接。
    /// 默认 false：上传成功后换成云端链接；本地副本始终保留在资源目录。
    #[serde(default)]
    pub image_both_keep_local: bool,
    /// 后台定期检测文档里的外部图片链接（404 等失效链接会在预览里醒目标记）。
    #[serde(default = "default_true")]
    pub image_link_check: bool,
    #[serde(default = "default_true")]
    pub export_embed_images: bool,
    #[serde(default)]
    pub export_open_after: bool,
    /// Pandoc 可执行文件路径；空字符串表示先用内置副本、再回退 PATH。
    #[serde(default = "default_pandoc_path")]
    pub pandoc_path: String,
    /// Pandoc 默认输出格式 id（见 `pandoc::FORMATS`）。
    #[serde(default = "default_pandoc_format")]
    pub pandoc_format: String,
    /// 透传给 pandoc 的额外参数，空格分隔（例如 `--pdf-engine=xelatex`）。
    #[serde(default)]
    pub pandoc_extra_args: String,
    /// PDF 排版引擎的可执行文件绝对路径（一键安装的 Typst 或用户手动指定）。
    /// 导出时通过 `--pdf-engine=<绝对路径>` 显式传给 pandoc，避开 PATH 未刷新的问题。
    #[serde(default)]
    pub pdf_engine_path: String,
    /// PDF 打印用的浏览器路径；留空自动探测 Chrome / Edge / Chromium。
    #[serde(default)]
    pub pdf_browser_path: String,
    #[serde(default = "default_true")]
    pub math_enabled: bool,
    #[serde(default = "default_true")]
    pub mermaid_enabled: bool,
    #[serde(default = "default_true")]
    pub toc_enabled: bool,
    #[serde(default = "default_true")]
    pub footnote_enabled: bool,
    /// 表格快捷工具条（显示在表格上方）。关闭后可在设置里重新开启。
    #[serde(default = "default_true")]
    pub table_quick_bar: bool,
    /// 表格单元格 Tab / Shift+Tab 导航。
    #[serde(default = "default_true")]
    pub table_tab_nav: bool,
    /// 数据行斑马纹底色。
    #[serde(default = "default_true")]
    pub table_zebra: bool,
    /// 表格内部框线样式。
    #[serde(default)]
    pub table_border: TableBorderStyle,
    /// 智能列宽：按列内容长度分配宽度，而不是所有列平分。
    #[serde(default = "default_true")]
    pub table_smart_width: bool,
    /// 长表格滚动时把表头冻结在可视区顶部。
    #[serde(default = "default_true")]
    pub table_freeze_header: bool,
    /// 列数超过 5 列时启用横向滚动条，可左右拖动查看全部列。
    #[serde(default = "default_true")]
    pub table_hscroll_over_five: bool,
    /// 长表格先只显示前若干数据行，其余折叠，可一键展开/收起。
    #[serde(default = "default_true")]
    pub table_partial_display: bool,
    /// 折叠状态下最多显示的数据行数（不含表头）。
    #[serde(default = "default_table_partial_rows")]
    pub table_partial_rows: usize,
    /// 表格单元格字体大小（px）。`None` 表示跟随正文普通段落并自动小一档（默认），
    /// 用户单独调整后写入 `Some(px)`；范围 10–36，步进 0.5。
    #[serde(default)]
    pub table_font_size: Option<f32>,
    /// 行内代码轻弹窗的持久化偏好：上次使用的样式 / 「我的样式」。
    #[serde(default)]
    pub inline_code_prefs: markd_core_ast::inline_code::InlineCodePrefs,
    /// 代码块 / 代码组自动换行：开启时长行在容器内折行，关闭时横向滚动。
    #[serde(default = "default_true")]
    pub code_wrap: bool,
    /// 代码块顶部功能栏默认显示；用户可在代码块设置或偏好设置里关闭。
    #[serde(default = "default_true")]
    pub code_show_toolbar: bool,
    /// 代码块行号默认关闭；开启后左侧显示行号并预留断点 / 书签边距。
    #[serde(default)]
    pub code_show_line_numbers: bool,
    /// 代码块 / 代码组敏感信息遮蔽：密钥、Token 等显示为圆点，悬停或点击临时展开。
    #[serde(default = "default_true")]
    pub code_mask_enabled: bool,
    /// 自动识别常见密钥 / Token 格式并遮蔽；关闭后只遮蔽行尾带 `// markd:mask` 的行。
    #[serde(default = "default_true")]
    pub code_mask_auto: bool,
    /// 最近使用的代码块语言（新的在前，最多 5 个）。
    #[serde(default = "default_code_recent_langs")]
    pub code_recent_langs: Vec<String>,
    /// 粘贴代码时是否弹出语言识别确认卡片。
    #[serde(default = "default_true")]
    pub code_guess_enabled: bool,
    /// 代码块盒子底部柔和阴影的大小（百分比，默认 100 = 网页默认，0 关闭，最大 200）。
    #[serde(default = "default_code_shadow_size")]
    pub code_shadow_size: f32,
    /// 折叠代码块时是否保留前 N 行预览（对齐参考网页「折叠时保留预览」，默认开启）。
    #[serde(default = "default_true")]
    pub code_fold_preview: bool,
    /// 折叠时保留的预览行数（默认 10，范围 1–50）。
    #[serde(default = "default_code_fold_preview_lines")]
    pub code_fold_preview_lines: usize,
    /// 行内代码的字体 id（候选见 `markd-core-font::fonts::CODE_FONTS`）。
    /// 未知 id 由字体层回落到 [`DEFAULT_CODE_FONT`]，不报错。
    #[serde(default = "default_code_font")]
    pub code_font_inline: String,
    /// 代码块的字体 id。
    #[serde(default = "default_code_font")]
    pub code_font_block: String,
    /// 代码组的字体 id。
    #[serde(default = "default_code_font")]
    pub code_font_group: String,
    #[serde(default)]
    pub auto_number_heading: bool,
    #[serde(default)]
    pub confirm_on_exit: bool,
    /// H1–H6 用户标题样式：只影响编辑器渲染，不写入 Markdown 源文。
    #[serde(default = "default_heading_styles")]
    pub heading_styles: [HeadingStyle; 6],
    /// 正文普通段落样式（设置 → 段落）。旧配置缺字段时回落到参考页默认值。
    #[serde(default = "default_paragraph_style")]
    pub paragraph: ParagraphStyle,
    /// 块与块之间的垂直间距（px，设置 → 编辑器 → 块间距）。
    /// 缺字段的老配置由 `migrate_legacy_paragraph_defaults` 从 `paragraph.spacing` 继承。
    #[serde(default = "missing_block_spacing")]
    pub block_spacing: f32,
    /// 块内换行的行距倍数（设置 → 编辑器 → 块内行距，默认 1.5）。
    /// 缺字段的老配置从 `paragraph.lh` 继承，避免覆盖用户自定义的段落行距。
    #[serde(default = "missing_block_inner_spacing")]
    pub block_inner_spacing: f32,
    /// 引用块外观（竖线颜色/粗细、背景强度、四角圆角），设置 → 引用。
    #[serde(default = "default_quote_style")]
    pub quote_style: QuoteStyle,
    /// 列表标记外观（大小百分比与颜色），设置 → 列表。
    #[serde(default = "default_list_style")]
    pub list_style: ListStyle,

    /// 用户设置的思维导图默认样式：存一整行 `@style ...` 文本。
    /// None 表示未设置，新建导图时用系统默认样式。
    #[serde(default)]
    pub mindmap_default_style: Option<String>,

    /// Git 图独立窗口上次的位置与大小（egui 点，屏幕坐标）。None = 用默认几何。
    #[serde(default)]
    pub git_graph_window_pos: Option<[f32; 2]>,
    #[serde(default)]
    pub git_graph_window_size: Option<[f32; 2]>,

    // ---- 图床：把图片上传到远端仓库，文档里直接写公网 URL ----
    /// 图床平台；`Disabled` 时图片仍写本地路径。
    #[serde(default)]
    pub image_host: crate::image_host::ImageHostKind,
    #[serde(default = "default_image_host_owner")]
    pub image_host_owner: String,
    #[serde(default = "default_image_host_repo")]
    pub image_host_repo: String,
    #[serde(default = "default_image_host_branch")]
    pub image_host_branch: String,
    #[serde(default = "default_image_host_dir")]
    pub image_host_dir: String,
    /// 仓库根目录下的保存路径模板，支持
    /// `{year}` `{month}` `{day}` `{hour}` `{minute}` `{random}` `{filename}`
    /// `{suffix}` `{.suffix}` 占位符。
    #[serde(default = "default_image_host_path")]
    pub image_host_path: String,
    /// 私人令牌：只保存在本地配置文件里，不会写进文档。
    #[serde(default)]
    pub image_host_token: String,
    /// 可选的自定义访问前缀（CDN）；留空按平台默认规则生成 URL。
    #[serde(default)]
    pub image_host_public_base: String,
    /// GitHub 图床是否走 jsDelivr 加速：开启后写进文档的是
    /// `https://cdn.jsdelivr.net/gh/<owner>/<repo>@<branch>/<path>` 链接；其它平台忽略。
    #[serde(default)]
    pub image_host_github_jsdelivr: bool,
    /// 阿里云 OSS 地域，写成 `oss-cn-shanghai` 或控制台的「华东2（上海）」都行。
    #[serde(default)]
    pub image_host_oss_region: String,
    /// 阿里云 OSS 存储空间名（Bucket）。
    #[serde(default)]
    pub image_host_oss_bucket: String,
    #[serde(default)]
    pub image_host_oss_key_id: String,
    /// AccessKey Secret：只保存在本地配置文件里，不会写进文档。
    #[serde(default)]
    pub image_host_oss_key_secret: String,
    /// 七牛云区域，写成 `z2` 或控制台的「华南-广东」都行。
    #[serde(default)]
    pub image_host_qiniu_region: String,
    /// 七牛云空间名称（Bucket）。
    #[serde(default)]
    pub image_host_qiniu_bucket: String,
    #[serde(default)]
    pub image_host_qiniu_access_key: String,
    /// SecretKey：只保存在本地配置文件里，不会写进文档。
    #[serde(default)]
    pub image_host_qiniu_secret_key: String,
    /// 七牛空间的访问域名；写进文档的 URL 前缀，七牛没法从空间名推出，必须填。
    /// 可以直接带 `http://` 或 `https://` 前缀。
    #[serde(default)]
    pub image_host_qiniu_domain: String,
    /// 火山引擎 TOS 地域，写成 `cn-beijing` 或控制台的「华北2（北京）」都行。
    #[serde(default)]
    pub image_host_volc_region: String,
    /// 火山引擎 TOS 存储桶名。
    #[serde(default)]
    pub image_host_volc_bucket: String,
    #[serde(default)]
    pub image_host_volc_access_key: String,
    /// Secret Access Key：只保存在本地配置文件里，不会写进文档。
    #[serde(default)]
    pub image_host_volc_secret_key: String,
    /// 百度智能云 BOS 地域，写成 `bj` 或控制台的「华北-北京」都行。
    #[serde(default)]
    pub image_host_bos_region: String,
    /// 百度智能云 BOS 存储桶名。
    #[serde(default)]
    pub image_host_bos_bucket: String,
    #[serde(default)]
    pub image_host_bos_access_key: String,
    /// Secret Access Key：只保存在本地配置文件里，不会写进文档。
    #[serde(default)]
    pub image_host_bos_secret_key: String,
    /// 华为云 OBS 区域，写成 `cn-east-3` 或控制台的「华东-上海一」都行。
    #[serde(default)]
    pub image_host_obs_region: String,
    /// 华为云 OBS 桶名。
    #[serde(default)]
    pub image_host_obs_bucket: String,
    #[serde(default)]
    pub image_host_obs_access_key: String,
    /// 秘密访问密钥：只保存在本地配置文件里，不会写进文档。
    #[serde(default)]
    pub image_host_obs_secret_key: String,
    /// 腾讯云 COS 地域，写成 `ap-nanjing` 或控制台的「南京」都行。
    #[serde(default)]
    pub image_host_cos_region: String,
    /// 腾讯云 COS 存储桶名，必须带 `-APPID` 后缀。
    #[serde(default)]
    pub image_host_cos_bucket: String,
    /// SecretId：访问密钥 ID。
    #[serde(default)]
    pub image_host_cos_secret_id: String,
    /// SecretKey：只保存在本地配置文件里，不会写进文档。
    #[serde(default)]
    pub image_host_cos_secret_key: String,
    /// 用户对主题颜色的覆盖；每项 None 表示跟随当前主题默认色。
    #[serde(default)]
    pub color_overrides: ColorOverrides,
    /// 下划线命令的默认颜色（`#rrggbb`）；工具栏 U 图标底线与写出时的
    /// `<u style="text-decoration-color:…">` 都取它。默认黑色。
    #[serde(default = "default_underline_color")]
    pub underline_color: String,
    /// Emoji 弹窗上次选中的肤色档位（0 = 默认，1..=5 = 浅→深）。
    #[serde(default)]
    pub emoji_tone: u8,
    /// Emoji 弹窗「最近使用」列表（原始 Unicode 表情，新的在前，上限 24）。
    #[serde(default)]
    pub emoji_recent: Vec<String>,
    /// 标签弹窗上次选中的背景色（`violet` / `none` / `custom:#rrggbb`）。
    #[serde(default = "default_tag_color")]
    pub tag_color: String,
    /// IPv6 连通性自检使用的探测地址（`[IPv6]:端口`、裸 IPv6 或可解析 AAAA 的主机名）。
    /// 留空或等于默认值时使用内置备用列表；只影响设置页状态提示，不影响主功能。
    #[serde(default = "default_ipv6_probe_endpoint")]
    pub ipv6_probe_endpoint: String,

    // ---- 云盘同步（docs/CLOUD_SYNC.md 第 7.4 / 10.3 节；全部带默认值兼容旧配置） ----
    /// 当前云盘提供方 id：空串或 `"official"` = Markd 官方云盘；其他 = 自定义云盘。
    #[serde(default)]
    pub cloud_active_provider: String,
    /// 云盘同步总开关：关闭时不做自动上传 / 拉取（仍可手动下载）。
    #[serde(default = "default_true")]
    pub cloud_sync_enabled: bool,
    /// 自动同步：保存后自动上传；关闭后仅手动「同步到云盘」。
    #[serde(default = "default_true")]
    pub cloud_auto_sync: bool,
    /// 本地文档自动云同步间隔（秒）。在 Markd 中打开 / 保存过的本地 Markdown 文档
    /// 每隔该时间检查一次，有改动就静默上传到当前云盘。默认 60 秒，范围 15–3600。
    #[serde(default = "default_cloud_doc_sync_interval_secs")]
    pub cloud_doc_sync_interval_secs: u64,
    /// 本地文档自动同步的默认云端文件夹（相对主云盘根目录；空串表示根目录）。
    /// 只影响首次同步的新文档；已经同步过的文档保留各自 `cloud_parent`。
    #[serde(default = "default_cloud_doc_sync_folder")]
    pub cloud_doc_sync_folder: String,
    /// 工作副本缓存上限（MB）。
    #[serde(default = "default_cloud_cache_limit_mb")]
    pub cloud_cache_limit_mb: u64,
    /// 列表空闲时预取最近文件。
    #[serde(default = "default_true")]
    pub cloud_prefetch: bool,
    /// 流量策略：`always` / `wifi` / `never`。
    #[serde(default = "default_cloud_traffic_policy")]
    pub cloud_traffic_policy: String,
    /// 冲突处理：`copy`（保留冲突副本，默认）/ `cloud` / `local`。
    #[serde(default = "default_cloud_conflict_policy")]
    pub cloud_conflict_policy: String,
    /// 官方云盘服务地址（留空 = 默认官方地址；自建/测试后端可填自己的）。
    #[serde(default)]
    pub cloud_official_base_url: String,
}

fn default_ipv6_probe_endpoint() -> String {
    markd_core_net::DEFAULT_PROBE_ENDPOINT.to_string()
}

fn default_true() -> bool {
    true
}
fn default_code_recent_langs() -> Vec<String> {
    vec!["python".into(), "javascript".into(), "rust".into()]
}
fn default_code_shadow_size() -> f32 {
    100.0
}
fn default_code_fold_preview_lines() -> usize {
    10
}
/// 代码字体（行内代码 / 代码块 / 代码组）的默认字体 id。
///
/// 候选清单与解析在 `markd-core-font::fonts::CODE_FONTS`；这里只存字符串，
/// 避免配置层反向依赖字体层。
pub const DEFAULT_CODE_FONT: &str = "jetbrains-mono";
fn default_code_font() -> String {
    DEFAULT_CODE_FONT.to_string()
}
/// 折叠预览行数收敛到 1–50；非有限/越界值回到默认 10。
pub fn clamp_code_fold_preview_lines(v: usize) -> usize {
    if v == 0 { 10 } else { v.min(50) }
}
/// 设置页步进器的取值范围与合法性收敛：0%（关闭）到 200%（两倍）；非有限值回落到 100。
pub fn clamp_code_shadow_size(v: f32) -> f32 {
    if !v.is_finite() {
        return default_code_shadow_size();
    }
    v.round().clamp(0.0, 200.0)
}
fn default_table_partial_rows() -> usize {
    10
}

/// 表格字体大小收敛到 10–36px（0.5 步进）；非有限值回落到正文默认 16px。
pub fn clamp_table_font_size(v: f32) -> f32 {
    if !v.is_finite() {
        return default_paragraph_style().size;
    }
    ((v * 2.0).round() / 2.0).clamp(10.0, 36.0)
}

/// 表格默认字号相对正文普通段落的比例：正文 16px 时表格为 14px，
/// 让表格比正文略小一档，信息密度更高、不会显得字太大。
pub const TABLE_FONT_SIZE_RATIO: f32 = 0.875;

/// 未单独设置表格字号时，按正文普通段落字号计算默认表格字号（0.5px 步进）。
pub fn table_font_size_for_body(paragraph_size: f32) -> f32 {
    clamp_table_font_size(ParagraphStyle::clamp_size(paragraph_size) * TABLE_FONT_SIZE_RATIO)
}

/// 当前配置下表格实际使用的字号：用户单独设置优先，否则跟随正文普通段落并小一档。
pub fn table_font_size_px(cfg: &Config) -> f32 {
    match cfg.table_font_size {
        Some(v) => clamp_table_font_size(v),
        None => table_font_size_for_body(cfg.paragraph.size),
    }
}
fn default_underline_color() -> String {
    "#111827".to_string()
}
fn default_tag_color() -> String {
    "violet".to_string()
}
fn default_tab_size() -> usize {
    2
}
fn default_auto_save_interval() -> u64 {
    20
}
fn default_backup_interval_mins() -> u64 {
    5
}
fn default_backup_retention_days() -> u64 {
    90
}
fn default_ui_scale() -> f32 {
    1.0
}
fn default_image_webp_quality() -> u8 {
    85
}

fn default_cloud_cache_limit_mb() -> u64 {
    500
}
pub fn default_cloud_doc_sync_interval_secs() -> u64 {
    60
}
fn default_cloud_doc_sync_folder() -> String {
    "本地文档".to_string()
}
/// 把用户配置 / 界面输入的自动同步间隔规整到可用范围（0 回落默认 60 秒）。
pub fn clamp_cloud_doc_sync_interval_secs(secs: u64) -> u64 {
    if secs == 0 {
        default_cloud_doc_sync_interval_secs()
    } else {
        secs.clamp(15, 3600)
    }
}
fn default_cloud_traffic_policy() -> String {
    "always".to_string()
}
fn default_cloud_conflict_policy() -> String {
    "copy".to_string()
}

fn default_assets_dir() -> String {
    "imgs".to_string()
}
fn default_image_host_owner() -> String {
    "domitius".to_string()
}
fn default_image_host_repo() -> String {
    "markd_images".to_string()
}
fn default_image_host_branch() -> String {
    "master".to_string()
}
fn default_image_host_dir() -> String {
    "images".to_string()
}
fn default_image_host_path() -> String {
    "{year}/{month}/{day}".to_string()
}
/// 留空表示优先用安装包内置的 pandoc，找不到再回退 PATH。
/// 老版本配置文件里显式写了 "pandoc" 的用户仍会走 PATH，行为不变。
fn default_pandoc_path() -> String {
    String::new()
}
fn default_pandoc_format() -> String {
    "pdf".to_string()
}

/// 新配置默认的块间距：与段落默认段距保持一致。
fn default_block_spacing() -> f32 {
    12.0
}
/// 新配置默认的块内行距：与段落默认行高保持一致。
fn default_block_inner_spacing() -> f32 {
    1.5
}
/// serde 缺字段哨兵（-1）：由迁移逻辑从 `paragraph.spacing` 继承真实值。
fn missing_block_spacing() -> f32 {
    -1.0
}
fn missing_block_inner_spacing() -> f32 {
    -1.0
}
pub fn clamp_block_spacing(v: f32) -> f32 {
    if !v.is_finite() {
        return default_block_spacing();
    }
    v.round().clamp(0.0, 48.0)
}
pub fn clamp_block_inner_spacing(v: f32) -> f32 {
    if !v.is_finite() {
        return default_block_inner_spacing();
    }
    ((v * 100.0).round() / 100.0).clamp(1.0, 3.0)
}

impl Default for Config {
    fn default() -> Self {
        Self {
            theme: ThemeKind::Light,
            theme_follow_system: false,
            language: Language::ZhCn,
            focus_mode: false,
            typewriter: false,
            source_mode: false,
            reading_view: false,
            show_sidebar: false,
            show_outline: false,
            outline_mode: OutlineMode::Closed,
            auto_save: true,
            font_size: 16.0,
            line_height: 1.4,
            workspace: None,
            show_sidebar_header: true,
            sidebar_width: 189.0,
            outline_width: 302.0,
            ai_panel_width: 340.0,
            show_workspace_bar: false,
            show_toolbar: false,
            show_statusbar: true,
            scroll_sync: true,
            compact_toolbar: false,
            show_line_numbers: false,
            source_wrap: true,
            editor_margin_left: None,
            editor_margin_right: None,
            show_minimap: false,
            show_jump_button: true,
            show_blank_line_marker: true,
            auto_pair: true,
            tab_size: 2,
            highlight_code: true,
            auto_save_interval: 20,
            backup_interval_mins: 5,
            backup_mode: BackupMode::Auto,
            backup_retention_days: 90,
            restore_last_file: true,
            file_assoc_initialized: false,
            last_file: None,
            last_open_dir: None,
            recent: Vec::new(),
            starred: Vec::new(),
            file_tags: BTreeMap::new(),
            custom_tags: Vec::new(),
            ui_scale: 1.0,
            insert_image_to_assets: true,
            image_assets_dir: "imgs".to_string(),
            image_relative: true,
            image_compress_on_insert: true,
            image_upload_optimize: true,
            image_upload_webp: true,
            image_webp_quality: 85,
            image_insert_mode: ImageInsertMode::Both,
            image_both_keep_local: false,
            image_link_check: true,
            export_embed_images: true,
            export_open_after: false,
            pandoc_path: default_pandoc_path(),
            pandoc_format: default_pandoc_format(),
            pandoc_extra_args: String::new(),
            pdf_engine_path: String::new(),
            pdf_browser_path: String::new(),
            math_enabled: true,
            mermaid_enabled: true,
            toc_enabled: true,
            footnote_enabled: true,
            table_quick_bar: true,
            table_tab_nav: true,
            table_zebra: true,
            table_border: TableBorderStyle::All,
            table_smart_width: true,
            table_freeze_header: true,
            table_hscroll_over_five: true,
            table_partial_display: true,
            table_partial_rows: 10,
            table_font_size: None,
            inline_code_prefs: markd_core_ast::inline_code::InlineCodePrefs::default(),
            code_wrap: true,
            code_show_toolbar: true,
            code_show_line_numbers: false,
            code_mask_enabled: true,
            code_mask_auto: true,
            code_recent_langs: default_code_recent_langs(),
            code_guess_enabled: true,
            code_shadow_size: default_code_shadow_size(),
            code_fold_preview: true,
            code_fold_preview_lines: default_code_fold_preview_lines(),
            code_font_inline: default_code_font(),
            code_font_block: default_code_font(),
            code_font_group: default_code_font(),
            auto_number_heading: false,
            confirm_on_exit: false,
            heading_styles: default_heading_styles(),
            paragraph: default_paragraph_style(),
            block_spacing: default_block_spacing(),
            block_inner_spacing: default_block_inner_spacing(),
            mindmap_default_style: None,
            git_graph_window_pos: None,
            git_graph_window_size: None,
            image_host: crate::image_host::ImageHostKind::Disabled,
            image_host_owner: default_image_host_owner(),
            image_host_repo: default_image_host_repo(),
            image_host_branch: default_image_host_branch(),
            image_host_dir: default_image_host_dir(),
            image_host_path: default_image_host_path(),
            image_host_token: String::new(),
            image_host_public_base: String::new(),
            image_host_github_jsdelivr: false,
            image_host_oss_region: String::new(),
            image_host_oss_bucket: String::new(),
            image_host_oss_key_id: String::new(),
            image_host_oss_key_secret: String::new(),
            image_host_qiniu_region: String::new(),
            image_host_qiniu_bucket: String::new(),
            image_host_qiniu_access_key: String::new(),
            image_host_qiniu_secret_key: String::new(),
            image_host_qiniu_domain: String::new(),
            image_host_volc_region: String::new(),
            image_host_volc_bucket: String::new(),
            image_host_volc_access_key: String::new(),
            image_host_volc_secret_key: String::new(),
            image_host_bos_region: String::new(),
            image_host_bos_bucket: String::new(),
            image_host_bos_access_key: String::new(),
            image_host_bos_secret_key: String::new(),
            image_host_obs_region: String::new(),
            image_host_obs_bucket: String::new(),
            image_host_obs_access_key: String::new(),
            image_host_obs_secret_key: String::new(),
            image_host_cos_region: String::new(),
            image_host_cos_bucket: String::new(),
            image_host_cos_secret_id: String::new(),
            image_host_cos_secret_key: String::new(),
            color_overrides: ColorOverrides::default(),
            quote_style: default_quote_style(),
            list_style: default_list_style(),
            underline_color: default_underline_color(),
            emoji_tone: 0,
            emoji_recent: Vec::new(),
            tag_color: default_tag_color(),
            ipv6_probe_endpoint: default_ipv6_probe_endpoint(),
            cloud_active_provider: String::new(),
            cloud_sync_enabled: true,
            cloud_auto_sync: true,
            cloud_doc_sync_interval_secs: default_cloud_doc_sync_interval_secs(),
            cloud_doc_sync_folder: default_cloud_doc_sync_folder(),
            cloud_cache_limit_mb: default_cloud_cache_limit_mb(),
            cloud_prefetch: true,
            cloud_traffic_policy: default_cloud_traffic_policy(),
            cloud_conflict_policy: default_cloud_conflict_policy(),
            cloud_official_base_url: String::new(),
        }
    }
}

impl Config {
    /// 规整后的下划线默认颜色（`#rrggbb` 小写，非法值回落到默认黑色）。
    pub fn underline_color_hex(&self) -> String {
        markd_core_ast::ast::normalize_hex_color(&self.underline_color)
            .unwrap_or_else(default_underline_color)
    }

    /// 手动选主题档位的唯一入口：菜单、命令面板、设置页都走这里。
    /// 选了具体档位就不可能还在「跟随系统」，一起清掉，避免两个字段互相盖。
    pub fn set_theme(&mut self, kind: ThemeKind) {
        self.theme = kind;
        self.theme_follow_system = false;
    }

    /// 实际生效的图片模式。`Auto` 按老配置里的图床开关推断：
    /// 已配好平台的老用户继续走云端，没配平台的继续写本地路径。
    pub fn effective_image_mode(&self) -> ImageInsertMode {
        match self.image_insert_mode {
            ImageInsertMode::Auto => {
                if self.image_host.is_enabled() {
                    ImageInsertMode::Cloud
                } else {
                    ImageInsertMode::Local
                }
            }
            mode => mode,
        }
    }

    /// 记住本次通过打开对话框选中的文件所在目录；目录没变时返回 `false`
    /// （调用方可以跳过写盘）。
    pub fn remember_open_dir(&mut self, file: &Path) -> bool {
        let Some(dir) = file.parent().filter(|d| d.is_dir()) else {
            return false;
        };
        let next = dir.to_string_lossy().to_string();
        if self.last_open_dir.as_deref() == Some(next.as_str()) {
            return false;
        }
        self.last_open_dir = Some(next);
        true
    }

    /// 上次打开对话框的目录；目录已被删除或从未打开过时返回 `None`。
    pub fn last_open_dir_path(&self) -> Option<PathBuf> {
        self.last_open_dir
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(PathBuf::from)
            .filter(|p| p.is_dir())
    }

    pub fn dir() -> PathBuf {
        let home = std::env::var("HOME").unwrap_or_else(|_| ".".to_string());
        PathBuf::from(home).join(".markd")
    }

    pub fn load() -> Self {
        let p = Self::dir().join("config.json");
        let Ok(text) = fs::read_to_string(p) else {
            return Self::default();
        };
        if let Ok(c) = serde_json::from_str::<Config>(&text) {
            return c
                .migrate_legacy_pandoc_format()
                .migrate_legacy_paragraph_defaults()
                .migrate_legacy_heading_line_heights()
                .migrate_legacy_heading_fonts()
                .migrate_legacy_heading_defaults();
        }
        Self::load_lenient(&text)
            .migrate_legacy_pandoc_format()
            .migrate_legacy_paragraph_defaults()
            .migrate_legacy_heading_line_heights()
            .migrate_legacy_heading_fonts()
            .migrate_legacy_heading_defaults()
    }

    /// 旧版本的 Pandoc 默认输出格式是 HTML5；默认值调整为 PDF 后，
    /// 仍停留在旧默认值的配置跟随升级，用户主动选过的其它格式保持不动。
    fn migrate_legacy_pandoc_format(mut self) -> Self {
        if self.pandoc_format.trim().is_empty() || self.pandoc_format == "html5" {
            self.pandoc_format = default_pandoc_format();
        }
        self
    }

    /// 旧版本会把整份段落样式写进 config.json。段落默认值逐版收紧/放开：
    /// 1.70 / 8 → 15.5 / 1.85 / 11 → 16 / 1.5 / 12。若一份旧配置的三项仍恰好
    /// 等于上一版默认值，就整体升级到当前默认值；用户自己改过的值（任意一项不同）保持不动。
    /// 独立的块间距 / 块内行距若也仍是旧默认值，则同步到新的默认值。
    fn migrate_legacy_paragraph_defaults(mut self) -> Self {
        let fresh = default_paragraph_style();

        // 上一版默认：15.5px / 1.85 / 11px。
        let is_prev_default = (self.paragraph.size - 15.5).abs() < 0.005
            && (self.paragraph.lh - 1.85).abs() < 0.005
            && (self.paragraph.spacing - 11.0).abs() < 0.01;

        // 更早一版默认：字号 15.5px / 行高 1.70 / 段距 8px。
        let is_legacy_170 =
            (self.paragraph.lh - 1.70).abs() < 0.005 && (self.paragraph.spacing - 8.0).abs() < 0.01;

        if is_prev_default {
            self.paragraph.size = fresh.size;
            self.paragraph.lh = fresh.lh;
            self.paragraph.spacing = fresh.spacing;
            if (self.block_spacing - 11.0).abs() < 0.01 {
                self.block_spacing = fresh.spacing;
            }
            if (self.block_inner_spacing - 1.85).abs() < 0.005 {
                self.block_inner_spacing = fresh.lh;
            }
        } else if is_legacy_170 {
            if (self.paragraph.size - 15.5).abs() < 0.005 {
                self.paragraph.size = fresh.size;
            }
            self.paragraph.lh = fresh.lh;
            self.paragraph.spacing = fresh.spacing;
            if (self.block_spacing - 8.0).abs() < 0.01 || (self.block_spacing - 11.0).abs() < 0.01 {
                self.block_spacing = fresh.spacing;
            }
            if (self.block_inner_spacing - 1.70).abs() < 0.005
                || (self.block_inner_spacing - 1.85).abs() < 0.005
            {
                self.block_inner_spacing = fresh.lh;
            }
        }
        // 老配置没有独立的块间距 / 块内行距字段：从段落样式继承，保留用户自定义值。
        if !self.block_spacing.is_finite() || self.block_spacing < 0.0 {
            self.block_spacing = self.paragraph.spacing;
        }
        if !self.block_inner_spacing.is_finite() || self.block_inner_spacing < 0.0 {
            self.block_inner_spacing = self.paragraph.lh;
        }
        self.block_spacing = clamp_block_spacing(self.block_spacing);
        self.block_inner_spacing = clamp_block_inner_spacing(self.block_inner_spacing);
        self
    }

    /// 旧版五、六级标题默认行高是 1.85（其余级别 1.35），小号标题被撑出
    /// 一大圈上下空白。只升级「整项都还是旧默认值」的 H5/H6，用户改过的保持不动。
    fn migrate_legacy_heading_line_heights(mut self) -> Self {
        let fresh = default_heading_styles();
        for i in 4..6 {
            let mut legacy = fresh[i].clone();
            legacy.lh = 1.85;
            if self.heading_styles[i] == legacy {
                self.heading_styles[i] = fresh[i].clone();
            }
        }
        self
    }

    /// 旧版 H1–H6 默认英文字体是 Times New Roman，现在默认统一为
    /// 阿里巴巴普惠体（中英文一致，缺失时回退当前平台系统默认字体）。
    /// 只有整项仍是旧默认值的标题才升级，用户自己改过字体/字号/对齐等的保持不动；
    /// 更早版本的普惠体英文默认也会保持/升级到当前默认。
    fn migrate_legacy_heading_fonts(mut self) -> Self {
        let fresh = default_heading_styles();
        for i in 0..6 {
            let mut legacy = fresh[i].clone();
            legacy.latin = "Times New Roman".to_string();
            let mut legacy_lh85 = None;
            if i >= 4 {
                let mut old = legacy.clone();
                old.lh = 1.85;
                legacy_lh85 = Some(old);
            }
            if self.heading_styles[i] == legacy
                || legacy_lh85.as_ref() == Some(&self.heading_styles[i])
            {
                self.heading_styles[i] = fresh[i].clone();
            }
        }
        self
    }

    /// 旧版 H1–H6 默认字号为 29 / 21 / 17 / 15 / 13.5 / 12.5px，且没有独立的
    /// 段前 / 段后距字段（反序列化按新默认 24 / 16 补上）。若某一级仍完整保持
    /// 旧默认样式（中英文普惠体、粗体、左对齐、默认行高），就升级到新默认字号；
    /// 用户改过任意属性（字号、字体、加粗、对齐等）的级别保持不动。
    fn migrate_legacy_heading_defaults(mut self) -> Self {
        const LEGACY_SIZES: [f32; 6] = [29.0, 21.0, 17.0, 15.0, 13.5, 12.5];
        let fresh = default_heading_styles();
        for i in 0..6 {
            let st = &self.heading_styles[i];
            let text_default = st.cjk == "阿里巴巴普惠体"
                && (st.latin == "阿里巴巴普惠体" || st.latin == "Times New Roman")
                && st.bold
                && !st.underline
                && st.align == HeadingAlign::Left;
            let lh_default =
                (st.lh - 1.35).abs() < 0.005 || (i >= 4 && (st.lh - 1.85).abs() < 0.005);
            let spacing_default = (st.space_before - DEFAULT_HEADING_SPACE_BEFORE).abs() < 0.01
                && (st.space_after - DEFAULT_HEADING_SPACE_AFTER).abs() < 0.01;
            let size_legacy = (st.size - LEGACY_SIZES[i]).abs() < 0.005;
            if text_default && lh_default && spacing_default && size_legacy {
                self.heading_styles[i] = fresh[i].clone();
            }
        }
        self
    }

    /// 逐字段回退。整体解析失败多半是**某一个字段**的值这个版本读不懂——
    /// 例如旧版本的程序碰到新版本写进配置的平台名——此时只该丢那一项，
    /// 而不是像直接 `unwrap_or_default()` 那样把用户的全部偏好清零。
    fn load_lenient(text: &str) -> Self {
        let Ok(map) = serde_json::from_str::<serde_json::Map<String, serde_json::Value>>(text)
        else {
            return Self::default();
        };
        let mut kept = serde_json::Map::new();
        for (key, value) in map {
            let mut trial = kept.clone();
            trial.insert(key, value);
            let probe = serde_json::Value::Object(trial.clone());
            if serde_json::from_value::<Config>(probe).is_ok() {
                kept = trial;
            }
        }
        serde_json::from_value::<Config>(serde_json::Value::Object(kept)).unwrap_or_default()
    }

    pub fn save(&self) {
        let dir = Self::dir();
        let _ = fs::create_dir_all(&dir);
        if let Ok(s) = serde_json::to_string_pretty(self) {
            let _ = fs::write(dir.join("config.json"), s);
        }
    }
}

/// 当前用户的主目录：Unix 用 `HOME`，Windows 优先 `USERPROFILE`（再回退 `HOMEDRIVE`+`HOMEPATH`）。
pub fn home_dir() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        std::env::var_os("USERPROFILE")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .or_else(|| {
                let drive = std::env::var_os("HOMEDRIVE")?;
                let path = std::env::var_os("HOMEPATH")?;
                Some(PathBuf::from(format!(
                    "{}{}",
                    drive.to_string_lossy(),
                    path.to_string_lossy()
                )))
            })
            .or_else(|| {
                std::env::var_os("HOME")
                    .filter(|v| !v.is_empty())
                    .map(PathBuf::from)
            })
    }
    #[cfg(not(windows))]
    {
        std::env::var_os("HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .or_else(|| {
                std::env::var_os("USERPROFILE")
                    .filter(|v| !v.is_empty())
                    .map(PathBuf::from)
            })
    }
}

fn default_workspace_from(home: Option<PathBuf>) -> PathBuf {
    home.unwrap_or_else(|| PathBuf::from(".")).join("Markd")
}

/// 默认工作空间：`$HOME/Markd`（Windows 为 `%USERPROFILE%\Markd`）。
pub fn default_workspace() -> PathBuf {
    default_workspace_from(home_dir())
}

/// 解析生效的工作空间：用户配置过就用用户路径，否则用默认的 `$HOME/Markd`。
/// 只负责得到路径，不创建目录（点击「工作空间」时才按需创建）。
pub fn resolve_workspace(configured: Option<&str>) -> PathBuf {
    configured
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(default_workspace)
}

/// 解析 XDG `user-dirs.dirs` 里某个键（如 `XDG_DESKTOP_DIR`）对应的目录。
/// 支持 `$HOME` 展开和双引号；找不到或不是绝对路径时返回 `None`。
#[cfg(any(target_os = "linux", test))]
fn parse_xdg_dir_value(content: &str, key: &str, home: &Path) -> Option<PathBuf> {
    for raw in content.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let line = line.strip_prefix("export ").unwrap_or(line).trim();
        let Some((k, value)) = line.split_once('=') else {
            continue;
        };
        if k.trim() != key {
            continue;
        }
        let value = value.trim().trim_matches('"').trim();
        let expanded = if let Some(rest) = value.strip_prefix("$HOME") {
            home.join(rest.trim_start_matches('/'))
        } else if let Some(rest) = value.strip_prefix("${HOME}") {
            home.join(rest.trim_start_matches('/'))
        } else {
            PathBuf::from(value)
        };
        if expanded.is_absolute() {
            return Some(expanded);
        }
    }
    None
}

#[cfg(target_os = "linux")]
fn xdg_user_dir(key: &str, fallback_name: &str, home: &Path) -> PathBuf {
    let config_home = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".config"));
    if let Ok(content) = fs::read_to_string(config_home.join("user-dirs.dirs"))
        && let Some(dir) = parse_xdg_dir_value(&content, key, home)
        && dir.is_dir()
    {
        return dir;
    }
    home.join(fallback_name)
}

fn platform_user_dir(kind: &str) -> PathBuf {
    let home = home_dir().unwrap_or_else(|| PathBuf::from("."));
    #[cfg(target_os = "linux")]
    {
        match kind {
            "desktop" => return xdg_user_dir("XDG_DESKTOP_DIR", "Desktop", &home),
            _ => return xdg_user_dir("XDG_DOCUMENTS_DIR", "Documents", &home),
        }
    }
    #[cfg(windows)]
    {
        let sub = if kind == "desktop" {
            "Desktop"
        } else {
            "Documents"
        };
        let mut candidates = vec![home.clone()];
        for key in ["OneDrive", "OneDriveConsumer", "OneDriveCommercial"] {
            if let Some(v) = std::env::var_os(key).filter(|v| !v.is_empty()) {
                candidates.push(PathBuf::from(v));
            }
        }
        for base in candidates {
            let candidate = base.join(sub);
            if candidate.is_dir() {
                return candidate;
            }
        }
        return home.join(sub);
    }
    #[cfg(not(any(target_os = "linux", windows)))]
    {
        let sub = if kind == "desktop" {
            "Desktop"
        } else {
            "Documents"
        };
        home.join(sub)
    }
}

/// 当前用户的「桌面」目录（macOS/Windows 用系统标准路径，Linux 优先读 XDG 配置）。
pub fn desktop_dir() -> PathBuf {
    platform_user_dir("desktop")
}

/// 当前用户的「文稿 / 文档」目录（macOS/Windows 用系统标准路径，Linux 优先读 XDG 配置）。
pub fn documents_dir() -> PathBuf {
    platform_user_dir("documents")
}

#[derive(Clone, Debug)]
pub struct FileNode {
    pub name: String,
    pub path: PathBuf,
    pub is_dir: bool,
    /// 符号链接 / 目录联接 / Windows `.lnk` 快捷方式：界面上叠加小箭头角标。
    pub is_shortcut: bool,
    pub children: Vec<FileNode>,
    pub expanded: bool,
}

fn hidden(name: &str) -> bool {
    name.starts_with('.') || name == "target" || name == "node_modules" || name == "build"
}

fn is_md(name: &str) -> bool {
    let l = name.to_lowercase();
    l.ends_with(".md") || l.ends_with(".markdown")
}

/// Windows `.lnk` 快捷方式是否指向文件夹。
///
/// 先看 Shell Link 头里的目标属性位 `FILE_ATTRIBUTE_DIRECTORY (0x10)`；没写属性时
/// 再尝试读 `LinkInfo.LocalBasePath` 看本地路径是不是目录。解析失败按文件快捷方式处理。
fn lnk_target_is_dir(path: &Path) -> bool {
    fs::read(path)
        .map(|bytes| lnk_bytes_target_is_dir(&bytes, path))
        .unwrap_or(false)
}

fn lnk_bytes_target_is_dir(bytes: &[u8], link_path: &Path) -> bool {
    const FILE_ATTRIBUTE_DIRECTORY: u32 = 0x10;
    if bytes.len() < 0x4c || u32::from_le_bytes(bytes[0..4].try_into().unwrap()) != 0x4c {
        return false;
    }
    let attrs = u32::from_le_bytes(bytes[24..28].try_into().unwrap());
    if attrs & FILE_ATTRIBUTE_DIRECTORY != 0 {
        return true;
    }
    let flags = u32::from_le_bytes(bytes[20..24].try_into().unwrap());
    let mut off = 0x4cusize;
    if flags & 0x1 != 0 {
        if bytes.len() < off + 2 {
            return false;
        }
        let id_size = u16::from_le_bytes([bytes[off], bytes[off + 1]]) as usize;
        off = match off.checked_add(2).and_then(|v| v.checked_add(id_size)) {
            Some(v) => v,
            None => return false,
        };
    }
    if flags & 0x2 == 0 || bytes.len() < off + 0x1c {
        return false;
    }
    let info_flags = u32::from_le_bytes(bytes[off + 8..off + 12].try_into().unwrap());
    if info_flags & 0x1 == 0 {
        return false;
    }
    let header_size = u32::from_le_bytes(bytes[off + 4..off + 8].try_into().unwrap());
    let mut candidates: Vec<String> = Vec::new();
    if header_size >= 0x24 && bytes.len() >= off + 0x20 {
        let uni_off = u32::from_le_bytes(bytes[off + 28..off + 32].try_into().unwrap()) as usize;
        if uni_off != 0 && off + uni_off < bytes.len() {
            let tail = &bytes[off + uni_off..];
            let units: Vec<u16> = tail
                .chunks_exact(2)
                .map(|c| u16::from_le_bytes([c[0], c[1]]))
                .take_while(|u| *u != 0)
                .collect();
            if !units.is_empty() {
                candidates.push(String::from_utf16_lossy(&units));
            }
        }
    }
    let ansi_off = u32::from_le_bytes(bytes[off + 16..off + 20].try_into().unwrap()) as usize;
    if ansi_off != 0 && off + ansi_off < bytes.len() {
        let tail = &bytes[off + ansi_off..];
        let end = tail.iter().position(|b| *b == 0).unwrap_or(tail.len());
        if end > 0 {
            candidates.push(String::from_utf8_lossy(&tail[..end]).to_string());
        }
    }
    candidates.iter().any(|candidate| {
        let expanded = candidate
            .replace(
                "%USERPROFILE%",
                &std::env::var("USERPROFILE").unwrap_or_default(),
            )
            .replace(
                "%SystemRoot%",
                &std::env::var("SystemRoot").unwrap_or_default(),
            );
        let target = Path::new(&expanded);
        if target.is_dir() {
            return true;
        }
        // 相对路径按快捷方式所在目录解析。
        link_path
            .parent()
            .map(|dir| dir.join(target).is_dir())
            .unwrap_or(false)
    })
}

pub fn scan_tree(root: &Path, expanded: &HashSet<PathBuf>) -> Vec<FileNode> {
    scan_tree_inner(root, expanded, false)
}

/// 主界面「工作空间」页的目录树：与侧栏文件树同一套排序与隐藏规则，
/// 但列出目录下的所有普通文件（不只 Markdown），方便在工作空间里浏览文件。
pub fn scan_explorer_tree(root: &Path, expanded: &HashSet<PathBuf>) -> Vec<FileNode> {
    scan_tree_inner(root, expanded, true)
}

fn scan_tree_inner(root: &Path, expanded: &HashSet<PathBuf>, all_files: bool) -> Vec<FileNode> {
    fn walk(
        dir: &Path,
        depth: usize,
        expanded: &HashSet<PathBuf>,
        all_files: bool,
    ) -> Vec<FileNode> {
        if depth > 6 {
            return Vec::new();
        }
        let mut entries: Vec<_> = match fs::read_dir(dir) {
            Ok(rd) => rd.filter_map(|e| e.ok()).collect(),
            Err(_) => return Vec::new(),
        };
        entries.sort_by(|a, b| {
            let ad = fs::metadata(a.path()).map(|m| m.is_dir()).unwrap_or(false)
                || a.file_type().map(|t| t.is_dir()).unwrap_or(false);
            let bd = fs::metadata(b.path()).map(|m| m.is_dir()).unwrap_or(false)
                || b.file_type().map(|t| t.is_dir()).unwrap_or(false);
            bd.cmp(&ad).then_with(|| a.file_name().cmp(&b.file_name()))
        });
        let mut out = Vec::new();
        for e in entries {
            let raw_name = e.file_name().to_string_lossy().to_string();
            if hidden(&raw_name) {
                continue;
            }
            let path = e.path();
            let ft = e.file_type().ok();
            let is_symlink = ft.map(|t| t.is_symlink()).unwrap_or(false)
                || fs::symlink_metadata(&path)
                    .map(|m| m.file_type().is_symlink())
                    .unwrap_or(false);
            let is_lnk = raw_name.to_ascii_lowercase().ends_with(".lnk");
            // fs::metadata 会跟随符号链接/目录联接，这样指向目录的快捷方式也能当文件夹展开。
            let metadata = fs::metadata(&path).ok();
            let link_dir = is_lnk && lnk_target_is_dir(&path);
            let is_dir = metadata.as_ref().map(|m| m.is_dir()).unwrap_or(false) || link_dir;
            let is_shortcut = is_symlink || is_lnk;
            // Windows 资源管理器默认隐藏 .lnk 后缀，界面上也只显示快捷方式名称。
            let name = if is_lnk {
                raw_name[..raw_name.len() - 4].to_string()
            } else {
                raw_name
            };
            if is_dir {
                let is_open = expanded.contains(&path) && !is_lnk;
                let children = if is_open {
                    walk(&path, depth + 1, expanded, all_files)
                } else {
                    Vec::new()
                };
                out.push(FileNode {
                    name,
                    path,
                    is_dir: true,
                    is_shortcut,
                    children,
                    expanded: is_open,
                });
            } else if all_files || is_md(&name) {
                out.push(FileNode {
                    name,
                    path,
                    is_dir: false,
                    is_shortcut,
                    children: Vec::new(),
                    expanded: false,
                });
            }
        }
        out
    }
    walk(root, 0, expanded, all_files)
}

/// 链接图扫描的上限：文件数与遍历条目数都要封顶。
/// 把桌面、家目录甚至整盘当成工作区时，无上限遍历会让启动卡死。
const MAX_MARKDOWN_FILES: usize = 4000;
const MAX_SCAN_ENTRIES: usize = 60_000;

pub fn collect_markdown(root: &Path) -> Vec<PathBuf> {
    fn walk(dir: &Path, out: &mut Vec<PathBuf>, depth: usize, seen: &mut usize) {
        if depth > 8 || out.len() >= MAX_MARKDOWN_FILES || *seen >= MAX_SCAN_ENTRIES {
            return;
        }
        if let Ok(rd) = fs::read_dir(dir) {
            for e in rd.filter_map(|e| e.ok()) {
                *seen += 1;
                if out.len() >= MAX_MARKDOWN_FILES || *seen >= MAX_SCAN_ENTRIES {
                    return;
                }
                let name = e.file_name().to_string_lossy().to_string();
                if hidden(&name) {
                    continue;
                }
                let p = e.path();
                if e.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                    walk(&p, out, depth + 1, seen);
                } else if is_md(&name) {
                    out.push(p);
                }
            }
        }
    }
    let mut v = Vec::new();
    let mut seen = 0usize;
    walk(root, &mut v, 0, &mut seen);
    v.sort();
    v
}

pub fn read(path: &Path) -> std::io::Result<String> {
    fs::read_to_string(path)
}

pub fn write(path: &Path, s: &str) -> std::io::Result<()> {
    if let Some(p) = path.parent() {
        fs::create_dir_all(p)?;
    }
    fs::write(path, s)
}

/// 解析 Markdown 中的本地图片/链接路径；http(s) 与 data: 返回 None。
pub fn resolve(base: Option<&Path>, url: &str) -> Option<PathBuf> {
    let u = url.trim();
    if u.starts_with("http://")
        || u.starts_with("https://")
        || u.starts_with("data:")
        || u.is_empty()
    {
        return None;
    }
    let p = PathBuf::from(u);
    if p.is_absolute() {
        return Some(p);
    }
    let root = base
        .map(|b| b.to_path_buf())
        .or_else(|| std::env::current_dir().ok())
        .unwrap_or_else(|| PathBuf::from("."));
    Some(root.join(p))
}

pub fn is_image(url: &str) -> bool {
    let l = url.to_lowercase();
    l.ends_with(".png")
        || l.ends_with(".jpg")
        || l.ends_with(".jpeg")
        || l.ends_with(".gif")
        || l.ends_with(".webp")
        || l.ends_with(".bmp")
}

/// 退出时清理本程序产生的缓存文件，避免长期积累成千上万个下载/导出残留。
/// 清缓存目录 + 系统临时目录下所有 `markd-` 前缀的条目（视频封面、附件卡片、
/// 图片导出、PDF/Pandoc 中间产物、导入仓库的临时副本等），不碰用户文档、
/// 配置、字体和快照。`markd-` 前缀只有本程序使用，不会误删别人的文件。
pub fn clear_cache() -> usize {
    let mut removed = clear_dir_contents(&Config::dir().join("attachments"));
    let temp = std::env::temp_dir();
    if let Ok(entries) = fs::read_dir(&temp) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            // 用统一前缀而非白名单：白名单漏一个前缀（如 markd-video- /
            // markd-att-card-）就会让成百上千个临时目录永久残留。
            if !name.starts_with("markd-") {
                continue;
            }
            let path = entry.path();
            let ok = if path.is_dir() {
                fs::remove_dir_all(&path)
            } else {
                fs::remove_file(&path)
            };
            if ok.is_ok() {
                removed += 1;
            }
        }
    }
    removed
}

fn clear_dir_contents(dir: &std::path::Path) -> usize {
    let Ok(entries) = fs::read_dir(dir) else {
        return 0;
    };
    let mut removed = 0;
    for entry in entries.flatten() {
        let path = entry.path();
        let ok = if path.is_dir() {
            fs::remove_dir_all(&path)
        } else {
            fs::remove_file(&path)
        };
        if ok.is_ok() {
            removed += 1;
        }
    }
    removed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_font_size_defaults_to_paragraph_and_clamps_custom_override() {
        let mut cfg = Config::default();
        assert_eq!(cfg.table_font_size, None);
        assert!(
            (table_font_size_px(&cfg) - 14.0).abs() < 0.001,
            "默认正文 16px 时表格字号应小一档为 14px"
        );
        cfg.paragraph.size = 13.5;
        assert!(
            (table_font_size_px(&cfg) - 12.0).abs() < 0.001,
            "未单独设置时应跟随段落字号并按比例缩小"
        );
        cfg.table_font_size = Some(11.26);
        assert!((table_font_size_px(&cfg) - 11.5).abs() < 0.001);
        cfg.table_font_size = Some(99.0);
        assert!((table_font_size_px(&cfg) - 36.0).abs() < 0.001);
    }

    #[test]
    fn legacy_small_heading_line_heights_migrate_but_custom_values_stay() {
        let fresh = default_heading_styles();
        let mut old = Config::default();
        old.heading_styles[4].lh = 1.85;
        old.heading_styles[5].lh = 1.85;
        let migrated = old.migrate_legacy_heading_line_heights();
        assert!((migrated.heading_styles[4].lh - fresh[4].lh).abs() < 0.001);
        assert!((migrated.heading_styles[5].lh - fresh[5].lh).abs() < 0.001);

        // 用户自定义过 H5 行高时整项保持不动，H6 仍按旧默认升级。
        let mut custom = Config::default();
        custom.heading_styles[4].size = 15.0;
        custom.heading_styles[4].lh = 1.85;
        custom.heading_styles[5].lh = 1.85;
        let kept = custom.migrate_legacy_heading_line_heights();
        assert!((kept.heading_styles[4].size - 15.0).abs() < 0.001);
        assert!((kept.heading_styles[4].lh - 1.85).abs() < 0.001);
        assert!((kept.heading_styles[5].lh - fresh[5].lh).abs() < 0.001);
    }

    #[test]
    fn legacy_heading_latin_font_migrates_but_custom_values_stay() {
        let fresh = default_heading_styles();
        // 上一版所有级别默认英文是 Times New Roman；即使 H5/H6 行高还停留在旧 1.85 也应迁移。
        let mut old = Config::default();
        for st in &mut old.heading_styles {
            st.latin = "Times New Roman".to_string();
        }
        old.heading_styles[4].lh = 1.85;
        old.heading_styles[5].lh = 1.85;
        let migrated = old
            .migrate_legacy_heading_line_heights()
            .migrate_legacy_heading_fonts();
        for (i, st) in migrated.heading_styles.iter().enumerate() {
            assert_eq!(st.latin, "阿里巴巴普惠体", "H{} 应迁移到默认英文", i + 1);
            assert_eq!(st.cjk, "阿里巴巴普惠体", "H{} 默认中文不变", i + 1);
        }

        // 用户手动改过某级英文（如 Times New Roman 以外的字体）或中文，整项不动。
        let mut custom = Config::default();
        custom.heading_styles[0].latin = "Times New Roman".to_string();
        custom.heading_styles[0].size = 30.0;
        custom.heading_styles[1].latin = "Times New Roman".to_string();
        custom.heading_styles[1].cjk = "宋体".to_string();
        let kept = custom.migrate_legacy_heading_fonts();
        assert_eq!(kept.heading_styles[0].latin, "Times New Roman");
        assert_eq!(kept.heading_styles[1].cjk, "宋体");
        assert_eq!(kept.heading_styles[2].latin, fresh[2].latin);
    }

    #[test]
    fn legacy_heading_sizes_and_spacing_migrate_but_custom_values_stay() {
        let fresh = default_heading_styles();
        // 模拟上一版配置：旧字号、无段前/段后字段（反序列化后由 serde 补 24/16）。
        let old_json = r#"{
            "heading_styles": [
                {"size": 29.0, "cjk": "阿里巴巴普惠体", "latin": "阿里巴巴普惠体", "bold": true, "underline": false, "align": "left", "lh": 1.35},
                {"size": 21.0, "cjk": "阿里巴巴普惠体", "latin": "Times New Roman", "bold": true, "underline": false, "align": "left", "lh": 1.35},
                {"size": 17.0, "cjk": "阿里巴巴普惠体", "latin": "阿里巴巴普惠体", "bold": true, "underline": false, "align": "left", "lh": 1.35},
                {"size": 15.0, "cjk": "阿里巴巴普惠体", "latin": "阿里巴巴普惠体", "bold": true, "underline": false, "align": "left", "lh": 1.35},
                {"size": 13.5, "cjk": "阿里巴巴普惠体", "latin": "阿里巴巴普惠体", "bold": true, "underline": false, "align": "left", "lh": 1.85},
                {"size": 12.5, "cjk": "阿里巴巴普惠体", "latin": "阿里巴巴普惠体", "bold": true, "underline": false, "align": "left", "lh": 1.35}
            ]
        }"#;
        let old: Config = serde_json::from_str(old_json).expect("旧标题配置应能解析");
        assert!((old.heading_styles[0].space_before - 24.0).abs() < 0.001);
        assert!((old.heading_styles[0].space_after - 16.0).abs() < 0.001);
        let migrated = old.migrate_legacy_heading_defaults();
        for (i, st) in migrated.heading_styles.iter().enumerate() {
            assert_eq!(st, &fresh[i], "H{} 旧默认应升级到新默认", i + 1);
        }
        assert!((migrated.heading_styles[0].size - 32.0).abs() < 0.001);
        assert!((migrated.heading_styles[1].size - 24.0).abs() < 0.001);
        assert!((migrated.heading_styles[2].size - 20.0).abs() < 0.001);
        assert!((migrated.heading_styles[3].size - 16.0).abs() < 0.001);
        assert!((migrated.heading_styles[4].size - 14.0).abs() < 0.001);
        assert!((migrated.heading_styles[5].size - 14.0).abs() < 0.001);

        // 用户改过字号 / 加粗 / 对齐的级别整项保留。
        let mut custom = Config::default();
        custom.heading_styles[0].size = 29.0;
        custom.heading_styles[0].bold = false;
        let kept = custom.migrate_legacy_heading_defaults();
        assert!((kept.heading_styles[0].size - 29.0).abs() < 0.001);
        assert!(!kept.heading_styles[0].bold);

        let mut custom_size = Config::default();
        custom_size.heading_styles[2].size = 30.0;
        let kept = custom_size.migrate_legacy_heading_defaults();
        assert!((kept.heading_styles[2].size - 30.0).abs() < 0.001);
    }

    #[test]
    fn legacy_paragraph_defaults_migrate_but_custom_values_stay() {
        let fresh = default_paragraph_style();
        assert!((fresh.size - 16.0).abs() < 0.001, "段落默认字号应为 16px");
        assert!((fresh.lh - 1.5).abs() < 0.001, "段落默认行高应为 1.5");
        assert!(
            (fresh.spacing - 12.0).abs() < 0.001,
            "段落默认段距应为 12px"
        );

        // 上一版默认值（15.5 / 1.85 / 11）随版本升级到新默认值，块间距/块内行距同步升级。
        let mut prev = Config::default();
        prev.paragraph.size = 15.5;
        prev.paragraph.lh = 1.85;
        prev.paragraph.spacing = 11.0;
        prev.block_spacing = 11.0;
        prev.block_inner_spacing = 1.85;
        let migrated_prev = prev.migrate_legacy_paragraph_defaults();
        assert!((migrated_prev.paragraph.size - fresh.size).abs() < 0.001);
        assert!((migrated_prev.paragraph.lh - fresh.lh).abs() < 0.001);
        assert!((migrated_prev.paragraph.spacing - fresh.spacing).abs() < 0.001);
        assert!((migrated_prev.block_spacing - fresh.spacing).abs() < 0.001);
        assert!((migrated_prev.block_inner_spacing - fresh.lh).abs() < 0.001);

        // 更早的默认值（1.70 / 8）同样升级到新默认值。
        let mut old = Config::default();
        old.paragraph.size = 15.5;
        old.paragraph.lh = 1.70;
        old.paragraph.spacing = 8.0;
        old.block_spacing = -1.0;
        old.block_inner_spacing = -1.0;
        let migrated = old.migrate_legacy_paragraph_defaults();
        assert!((migrated.paragraph.size - fresh.size).abs() < 0.001);
        assert!((migrated.paragraph.lh - fresh.lh).abs() < 0.001);
        assert!((migrated.paragraph.spacing - fresh.spacing).abs() < 0.001);

        // 用户改过任意一项（行高不是旧默认值，或段距不是旧默认值）都不动。
        let mut custom_lh = Config::default();
        custom_lh.paragraph.lh = 1.6;
        custom_lh.paragraph.spacing = 8.0;
        let kept = custom_lh.migrate_legacy_paragraph_defaults();
        assert!((kept.paragraph.lh - 1.6).abs() < 0.001);
        assert!((kept.paragraph.spacing - 8.0).abs() < 0.001);

        let mut custom_spacing = Config::default();
        custom_spacing.paragraph.lh = 1.70;
        custom_spacing.paragraph.spacing = 4.0;
        let kept = custom_spacing.migrate_legacy_paragraph_defaults();
        assert!((kept.paragraph.lh - 1.70).abs() < 0.001);
        assert!((kept.paragraph.spacing - 4.0).abs() < 0.001);
    }

    #[test]
    fn block_spacing_and_inner_spacing_default_and_inherit_legacy_paragraph() {
        let fresh = Config::default();
        assert!((fresh.block_spacing - 12.0).abs() < 0.001);
        assert!((fresh.block_inner_spacing - 1.5).abs() < 0.001);

        // 旧配置没有 block_spacing / block_inner_spacing 字段：反序列化得到哨兵，
        // 迁移时继承用户自定义的段落段距与行距，不覆盖用户调过的值。
        let json = r#"{
            "theme": "Light",
            "paragraph": {
                "indent": 0.0,
                "cjk": "阿里巴巴普惠体",
                "latin": "阿里巴巴普惠体",
                "size": 15.5,
                "bold": false,
                "underline": false,
                "italic": false,
                "align": "left",
                "lh": 1.6,
                "spacing": 18.0
            }
        }"#;
        let old: Config = serde_json::from_str(json).expect("老配置应能解析");
        assert!(old.block_spacing < 0.0 && old.block_inner_spacing < 0.0);
        let migrated = old.migrate_legacy_paragraph_defaults();
        assert!((migrated.block_spacing - 18.0).abs() < 0.001);
        assert!((migrated.block_inner_spacing - 1.6).abs() < 0.001);

        // 新字段已存在时保持自身值，不再被段落样式覆盖。
        let mut custom = Config::default();
        custom.block_spacing = 24.0;
        custom.block_inner_spacing = 2.2;
        let kept = custom.migrate_legacy_paragraph_defaults();
        assert!((kept.block_spacing - 24.0).abs() < 0.001);
        assert!((kept.block_inner_spacing - 2.2).abs() < 0.001);
    }

    #[test]
    fn default_workspace_is_markd_under_home() {
        assert_eq!(
            default_workspace_from(Some(PathBuf::from("/home/alice"))),
            PathBuf::from("/home/alice/Markd")
        );
        assert_eq!(
            default_workspace_from(Some(PathBuf::from("C:\\Users\\alice"))),
            PathBuf::from("C:\\Users\\alice").join("Markd")
        );
        assert_eq!(
            default_workspace_from(None),
            PathBuf::from(".").join("Markd")
        );
    }

    #[test]
    fn resolve_workspace_prefers_configured_path() {
        assert_eq!(
            resolve_workspace(Some("  /tmp/notes  ")),
            PathBuf::from("/tmp/notes")
        );
        assert_eq!(resolve_workspace(Some("   ")), default_workspace());
        assert_eq!(resolve_workspace(None), default_workspace());
    }

    #[test]
    fn explorer_tree_lists_all_files_but_skips_hidden() {
        // 不能用 markd- 前缀：同 crate 的 clear_cache 测试会并发删除 /tmp 下全部 markd-*。
        let root =
            std::env::temp_dir().join(format!("mdtest-explorer-tree-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("notes")).unwrap();
        fs::write(root.join("a.md"), "# A").unwrap();
        fs::write(root.join("pic.png"), b"x").unwrap();
        fs::write(root.join(".secret"), "x").unwrap();
        fs::write(root.join("notes").join("b.txt"), "b").unwrap();
        let tree = scan_explorer_tree(&root, &HashSet::new());
        assert!(tree.iter().any(|n| n.name == "a.md"));
        assert!(tree.iter().any(|n| n.name == "pic.png"));
        assert!(
            tree.iter()
                .any(|n| n.name == "notes" && n.is_dir && !n.expanded)
        );
        assert!(!tree.iter().any(|n| n.name == ".secret"));
        let mut expanded = HashSet::new();
        expanded.insert(root.join("notes"));
        let tree = scan_explorer_tree(&root, &expanded);
        let notes = tree.iter().find(|n| n.name == "notes").unwrap();
        assert!(notes.children.iter().any(|n| n.name == "b.txt"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn explorer_tree_marks_lnk_folder_shortcut() {
        let root = std::env::temp_dir().join(format!(
            "mdtest-lnk-shortcut-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        // 最小 Shell Link 头：FileAttributes 带 FILE_ATTRIBUTE_DIRECTORY (0x10)。
        let mut lnk = vec![0u8; 0x4c];
        lnk[0..4].copy_from_slice(&0x4cu32.to_le_bytes());
        lnk[24..28].copy_from_slice(&0x10u32.to_le_bytes());
        fs::write(root.join("civil_servant.lnk"), &lnk).unwrap();
        let tree = scan_explorer_tree(&root, &HashSet::new());
        let node = tree.iter().find(|n| n.name == "civil_servant").unwrap();
        assert!(node.is_dir, "指向目录的快捷方式应显示为文件夹");
        assert!(node.is_shortcut, "快捷方式需要带角标");
        assert_eq!(node.path, root.join("civil_servant.lnk"));
        assert!(lnk_bytes_target_is_dir(
            &lnk,
            &root.join("civil_servant.lnk")
        ));
        let _ = fs::remove_dir_all(&root);
    }

    #[cfg(unix)]
    #[test]
    fn explorer_tree_marks_symlink_folder_as_shortcut_dir() {
        use std::os::unix::fs::symlink;
        let root = std::env::temp_dir().join(format!(
            "mdtest-symlink-shortcut-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("real")).unwrap();
        fs::write(root.join("real").join("a.md"), "# A").unwrap();
        symlink(root.join("real"), root.join("civil_servant")).unwrap();
        let tree = scan_explorer_tree(&root, &HashSet::new());
        let node = tree.iter().find(|n| n.name == "civil_servant").unwrap();
        assert!(node.is_dir, "目录符号链接应按文件夹展示");
        assert!(node.is_shortcut, "目录符号链接需要快捷方式角标");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn clear_dir_contents_removes_files_and_dirs() {
        let dir = std::env::temp_dir().join(format!(
            "mdtest-cache-clear-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(dir.join("nested")).unwrap();
        std::fs::write(dir.join("a.txt"), "a").unwrap();
        std::fs::write(dir.join("nested/b.txt"), "b").unwrap();
        assert_eq!(clear_dir_contents(&dir), 2);
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// 退出清理必须覆盖所有 markd- 前缀的临时目录，尤其是视频封面和附件卡片——
    /// 之前白名单漏掉这两个前缀，导致 /tmp 下积累了几百个残留目录。
    /// 注意：本测试会删除 /tmp 下全部 markd-*，同 crate 的其他测试临时目录
    /// 必须用别的前缀（如 mdtest-），否则并行执行时会被误删导致随机 NotFound。
    #[test]
    fn clear_cache_removes_all_markd_temp_prefixes() {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let temp = std::env::temp_dir();
        let names: Vec<String> = [
            "markd-video",
            "markd-att-card",
            "markd-img",
            "markd-pdf",
            "markd-pandoc",
            "markd-mindmap",
        ]
        .iter()
        .map(|p| format!("{p}-{stamp}"))
        .collect();
        for name in &names {
            let dir = temp.join(name);
            std::fs::create_dir_all(dir.join("nested")).unwrap();
            std::fs::write(dir.join("nested/a.txt"), "a").unwrap();
        }
        // 一个非 markd 前缀的对照目录必须保留。
        let other = temp.join(format!("other-app-{stamp}"));
        std::fs::create_dir_all(&other).unwrap();

        let removed = clear_cache();
        assert!(removed >= names.len());
        for name in &names {
            assert!(!temp.join(name).exists(), "{name} 应被清除");
        }
        assert!(other.exists(), "非 markd 前缀不能误删");
        std::fs::remove_dir_all(other).unwrap();
    }

    #[test]
    fn config_backward_compatible() {
        // 模拟旧版 config.json（缺少两个新增字段），反序列化不能失败，
        // 也不能把用户已保存的设置回退成全默认值。
        let json = r#"{"theme":"Dark","focus_mode":true,"typewriter":false,"source_mode":false,"show_sidebar":true,"show_outline":false,"auto_save":true,"font_size":18.0,"workspace":"/tmp/notes"}"#;
        let c: Config = serde_json::from_str(json).unwrap();
        assert_eq!(c.theme, ThemeKind::Dark);
        assert!(c.focus_mode);
        assert!(!c.show_outline);
        assert_eq!(c.font_size, 18.0);
        // 本轮新增的三项在老配置里没有键：必须落默认值，既不能解析失败也不能乱填。
        assert_eq!(c.language, Language::ZhCn, "老配置的语言应落默认值");
        assert_eq!(c.line_height, 1.4, "老配置的源码行距应落 1.4");
        assert!(!c.theme_follow_system, "老配置不该凭空开启跟随系统");
        assert!(c.show_sidebar_header);
        assert_eq!(c.sidebar_width, 189.0);
        assert_eq!(c.outline_width, 302.0, "老配置缺大纲宽度时要落 8cm");
        assert!(!c.show_workspace_bar);
        // 旧配置缺字段时保留工具条，避免老用户升级后功能栏突然消失。
        assert!(c.show_toolbar);
        // 全新配置则默认隐藏工具条（首次启动只看编辑区）。
        assert!(!Config::default().show_toolbar);
        // 导航窗格三态：旧配置缺字段默认「关闭」，全新配置同样默认关闭。
        assert_eq!(c.outline_mode, OutlineMode::Closed);
        assert_eq!(Config::default().outline_mode, OutlineMode::Closed);
        // 行号栏默认关闭：全新配置与缺少该字段的旧配置都不显示，可在设置里再打开。
        assert!(!c.show_line_numbers, "老配置缺行号字段时应默认关闭");
        assert!(
            !Config::default().show_line_numbers,
            "全新配置默认隐藏行号栏"
        );
        // 旧配置没有颜色覆盖字段，应安全地得到空覆盖（跟随主题默认色）。
        assert!(c.color_overrides.is_empty());
        // 旧配置缺自动换行字段：默认开启（长行在容器内折行）。
        assert!(c.code_wrap, "老配置缺 code_wrap 应默认开启");
        assert!(Config::default().code_wrap, "全新配置默认开启自动换行");
        // 源码模式同样默认自动换行。
        assert!(c.source_wrap, "老配置缺 source_wrap 应默认开启");
        assert!(
            Config::default().source_wrap,
            "全新配置源码模式默认自动换行"
        );
    }

    /// Pandoc 默认输出格式改为 PDF；旧配置里仍是旧默认值 html5 时跟随升级，
    /// 用户主动选过的其它格式保持不动。
    #[test]
    fn pandoc_format_defaults_to_pdf_and_migrates_legacy_html5() {
        assert_eq!(Config::default().pandoc_format, "pdf");
        let legacy: Config = serde_json::from_str(r#"{"pandoc_format":"html5"}"#).unwrap();
        assert_eq!(
            legacy.migrate_legacy_pandoc_format().pandoc_format,
            "pdf",
            "旧默认值 html5 应迁移为 PDF"
        );
        let custom: Config = serde_json::from_str(r#"{"pandoc_format":"docx"}"#).unwrap();
        assert_eq!(
            custom.migrate_legacy_pandoc_format().pandoc_format,
            "docx",
            "用户自己选过的格式不应被改掉"
        );
    }

    /// 源码模式自动换行偏好：默认开启，关闭后保存再读取保持关闭，缺字段回落开启。
    #[test]
    fn source_wrap_config_roundtrips() {
        let mut c = Config::default();
        assert!(c.source_wrap);
        c.source_wrap = false;
        let json = serde_json::to_string(&c).unwrap();
        assert!(
            json.contains("\"source_wrap\":false"),
            "序列化应写出 source_wrap：{json}"
        );
        let back: Config = serde_json::from_str(&json).unwrap();
        assert!(!back.source_wrap, "往返后应保持源码模式自动换行关闭");
        let legacy: Config = serde_json::from_str("{}").unwrap();
        assert!(legacy.source_wrap, "缺字段时应回退为默认开启");
    }

    /// 自动换行偏好序列化往返：关闭后保存再读取仍是关闭，缺字段回退默认开启。
    #[test]
    fn code_wrap_config_roundtrips() {
        let mut c = Config::default();
        assert!(c.code_wrap);
        c.code_wrap = false;
        let json = serde_json::to_string(&c).unwrap();
        assert!(
            json.contains("\"code_wrap\":false"),
            "序列化应写出 code_wrap：{json}"
        );
        let back: Config = serde_json::from_str(&json).unwrap();
        assert!(!back.code_wrap, "往返后应保持自动换行关闭");
        let legacy: Config = serde_json::from_str("{}").unwrap();
        assert!(legacy.code_wrap, "缺字段时应回退为默认开启");
    }

    /// 折叠预览偏好：默认开启、10 行；缺字段的旧配置安全回落默认值，行数收敛到 1–50。
    #[test]
    fn code_fold_preview_config_defaults_and_clamps() {
        let c = Config::default();
        assert!(c.code_fold_preview, "折叠预览默认开启");
        assert_eq!(c.code_fold_preview_lines, 10);
        let legacy: Config = serde_json::from_str("{}").unwrap();
        assert!(legacy.code_fold_preview);
        assert_eq!(legacy.code_fold_preview_lines, 10);
        assert_eq!(clamp_code_fold_preview_lines(0), 10);
        assert_eq!(clamp_code_fold_preview_lines(5), 5);
        assert_eq!(clamp_code_fold_preview_lines(999), 50);
    }

    /// 敏感信息遮蔽偏好：新配置默认开启总开关与自动识别；老配置缺字段回落开启。
    #[test]
    fn code_mask_config_defaults_and_roundtrips() {
        let c = Config::default();
        assert!(c.code_mask_enabled);
        assert!(c.code_mask_auto);
        let mut c = c;
        c.code_mask_enabled = false;
        c.code_mask_auto = false;
        let json = serde_json::to_string(&c).unwrap();
        let back: Config = serde_json::from_str(&json).unwrap();
        assert!(!back.code_mask_enabled);
        assert!(!back.code_mask_auto);
        let legacy: Config = serde_json::from_str("{}").unwrap();
        assert!(legacy.code_mask_enabled, "缺字段时遮蔽默认开启");
        assert!(legacy.code_mask_auto, "缺字段时自动识别默认开启");
    }

    #[test]
    fn config_color_overrides_roundtrip() {
        use markd_core_theme::theme::ThemeColor;
        let mut c = Config::default();
        c.color_overrides.set(ThemeColor::Heading, Some([1, 2, 3]));
        c.color_overrides.set(ThemeColor::Bg, Some([250, 251, 252]));
        c.color_overrides
            .set(ThemeColor::Highlight, Some([9, 8, 7]));
        let json = serde_json::to_string(&c).unwrap();
        let back: Config = serde_json::from_str(&json).unwrap();
        assert_eq!(
            back.color_overrides.get(ThemeColor::Heading),
            Some([1, 2, 3])
        );
        assert_eq!(
            back.color_overrides.get(ThemeColor::Bg),
            Some([250, 251, 252])
        );
        assert_eq!(
            back.color_overrides.get(ThemeColor::Highlight),
            Some([9, 8, 7])
        );
        assert_eq!(back.color_overrides.get(ThemeColor::Link), None);
        // 空覆盖也能 round-trip。
        let empty = Config::default();
        let json = serde_json::to_string(&empty).unwrap();
        let back: Config = serde_json::from_str(&json).unwrap();
        assert!(back.color_overrides.is_empty());
    }

    #[test]
    fn config_roundtrip_with_new_fields() {
        let mut c = Config::default();
        c.show_sidebar_header = false;
        c.show_outline = false;
        c.sidebar_width = 320.0;
        c.outline_width = 380.0;
        c.ai_panel_width = 420.0;
        c.show_workspace_bar = true;
        c.show_toolbar = false;
        let s = serde_json::to_string(&c).unwrap();
        let back: Config = serde_json::from_str(&s).unwrap();
        assert!(!back.show_sidebar_header);
        assert!(!back.show_outline);
        assert_eq!(back.sidebar_width, 320.0);
        assert_eq!(back.outline_width, 380.0);
        assert_eq!(back.ai_panel_width, 420.0);
        assert!(back.show_workspace_bar);
        assert!(!back.show_toolbar);
    }

    /// 单个字段读不懂时，只丢那一项，不许把用户全部偏好清零。
    /// （旧版本程序碰到新版本写的平台名就是这种情形：实测旧实例把整份
    /// config.json 回写成了默认值，用户名/仓库/令牌一起没了。）
    #[test]
    fn one_unreadable_field_keeps_the_rest() {
        let json = r#"{"theme":"Dark","font_size":19.0,"focus_mode":true,"show_sidebar":false,
            "recent":["/tmp/a.md","/tmp/b.md"],"image_host":"brand-new-host",
            "image_host_owner":"me","image_host_oss_bucket":"my-bucket"}"#;
        let c = Config::load_lenient(json);
        assert_eq!(c.theme, ThemeKind::Dark, "主题要保住");
        assert_eq!(c.font_size, 19.0);
        assert!(c.focus_mode);
        assert!(!c.show_sidebar);
        assert_eq!(
            c.recent,
            vec!["/tmp/a.md".to_string(), "/tmp/b.md".to_string()]
        );
        assert_eq!(c.image_host_owner, "me", "同族里能读的字段要留下");
        assert_eq!(c.image_host_oss_bucket, "my-bucket");
        assert_eq!(
            c.image_host,
            crate::image_host::ImageHostKind::Disabled,
            "认不出的平台名退回默认"
        );
        // 整份不是 JSON：安静回退默认，不 panic。
        let bad = Config::load_lenient("{ 这不是 json");
        assert_eq!(bad.theme, ThemeKind::Light);
        assert!(bad.recent.is_empty());
        // 每项都坏：结果仍是默认值。
        let all_bad = Config::load_lenient(r#"{"theme":"紫","font_size":"很大"}"#);
        assert_eq!(all_bad.theme, ThemeKind::Light);
        assert_eq!(all_bad.font_size, 16.0);
        // 好文件走原来的路径也必须照样通过（别让回退逻辑掩盖主路径的回归）。
        let good: Config = serde_json::from_str(
            r#"{"theme":"Dark","font_size":19.0,"image_host":"oss","image_host_oss_bucket":"b"}"#,
        )
        .unwrap();
        assert_eq!(good.image_host, crate::image_host::ImageHostKind::Oss);
        assert_eq!(good.image_host_oss_bucket, "b");
    }

    /// 旧配置没有图床字段：应回退到「关闭」+ 预置仓库信息，不能反序列化失败。
    #[test]
    fn old_config_gets_image_host_defaults() {
        let json = r#"{"theme":"Dark","focus_mode":false,"typewriter":false,"source_mode":false,"show_sidebar":true,"show_outline":false,"auto_save":true,"font_size":16.0,"workspace":null}"#;
        let c: Config = serde_json::from_str(json).unwrap();
        assert_eq!(c.image_host, crate::image_host::ImageHostKind::Disabled);
        assert_eq!(c.image_host_owner, "domitius");
        assert_eq!(c.image_host_repo, "markd_images");
        assert_eq!(c.image_host_branch, "master");
        assert_eq!(c.image_host_dir, "images");
        assert_eq!(c.image_host_path, "{year}/{month}/{day}");
        assert!(c.image_host_token.is_empty());
        assert!(
            !c.image_host_github_jsdelivr,
            "旧配置缺位时 jsDelivr 加速默认关闭"
        );
        // 七牛那几项也一样：缺字段回退空值，不报错。
        assert_eq!(c.image_host_qiniu_region, "");
        assert!(c.image_host_qiniu_bucket.is_empty());
        assert!(c.image_host_qiniu_domain.is_empty());
        assert!(c.image_host_qiniu_access_key.is_empty());
        assert!(c.image_host_qiniu_secret_key.is_empty());
        // 百度那几项也一样：缺字段回退空值，不报错。
        assert_eq!(c.image_host_bos_region, "");
        assert!(c.image_host_bos_bucket.is_empty());
        assert!(c.image_host_bos_access_key.is_empty());
        assert!(c.image_host_bos_secret_key.is_empty());
        // 华为那几项也一样：缺字段回退空值，不报错。
        assert_eq!(c.image_host_obs_region, "");
        assert!(c.image_host_obs_bucket.is_empty());
        assert!(c.image_host_obs_access_key.is_empty());
        assert!(c.image_host_obs_secret_key.is_empty());
    }

    /// 别人传来的 MD 里写的是相对路径：按文档所在目录解析，仍能找到本地图片。
    #[test]
    fn local_image_from_shared_doc_resolves_next_to_doc() {
        let dir = std::env::temp_dir().join(format!(
            "mdtest-shared-img-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let doc = dir.join("note.md");
        let img = dir.join("imgs/a.png");
        std::fs::create_dir_all(img.parent().unwrap()).unwrap();
        std::fs::write(&doc, "![图](imgs/a.png)").unwrap();
        std::fs::write(&img, b"png").unwrap();

        let resolved = resolve(doc.parent(), "imgs/a.png").expect("相对路径应能解析");
        assert_eq!(resolved, img);
        assert!(is_image(resolved.to_str().unwrap()));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 新装用户默认「两者共存」；老配置没这个键时按「平台是否启用」推断，
    /// 升级前后行为一致，不会突然把原来写本地路径的文档改成上传。
    #[test]
    fn image_insert_mode_defaults_and_legacy_inference() {
        assert_eq!(Config::default().image_insert_mode, ImageInsertMode::Both);
        assert_eq!(
            Config::default().effective_image_mode(),
            ImageInsertMode::Both
        );
        assert!(ImageInsertMode::Both.uploads());
        assert!(!ImageInsertMode::Local.uploads());

        let old: Config = serde_json::from_str(
            r#"{"theme":"Dark","insert_image_to_assets":true,"image_assets_dir":"imgs"}"#,
        )
        .unwrap();
        assert_eq!(old.image_insert_mode, ImageInsertMode::Auto);
        assert_eq!(old.effective_image_mode(), ImageInsertMode::Local);
        // 老配置没有压缩相关字段，反序列化后要落到新默认值而不是 false/0。
        assert!(old.image_compress_on_insert);
        assert!(old.image_upload_optimize);
        assert!(old.image_upload_webp);
        assert_eq!(old.image_webp_quality, 85);

        let old_with_host: Config =
            serde_json::from_str(r#"{"image_host":"gitee","image_insert_mode":"auto"}"#).unwrap();
        assert_eq!(old_with_host.effective_image_mode(), ImageInsertMode::Cloud);

        let local: Config =
            serde_json::from_str(r#"{"image_insert_mode":"local","image_host":"gitee"}"#).unwrap();
        assert_eq!(local.effective_image_mode(), ImageInsertMode::Local);

        // 上一版写进配置文件的 `host` 要能读成新的 `cloud`。
        let old_host: Config = serde_json::from_str(r#"{"image_insert_mode":"host"}"#).unwrap();
        assert_eq!(old_host.image_insert_mode, ImageInsertMode::Cloud);
    }

    /// 三个明确档位都要能存能取。
    #[test]
    fn image_insert_mode_roundtrip() {
        assert_eq!(ImageInsertMode::ALL.len(), 3);
        for mode in ImageInsertMode::ALL {
            let mut c = Config::default();
            c.image_insert_mode = mode;
            let back: Config = serde_json::from_str(&serde_json::to_string(&c).unwrap()).unwrap();
            assert_eq!(back.image_insert_mode, mode);
        }
    }

    /// 共存模式的链接保留开关默认关闭（上传后写云端链接），显式设置要能存能取。
    #[test]
    fn image_both_keep_local_roundtrip() {
        assert!(!Config::default().image_both_keep_local);
        let old: Config = serde_json::from_str(r#"{"theme":"Dark"}"#).unwrap();
        assert!(!old.image_both_keep_local, "老配置缺字段时保持默认");
        let mut c = Config::default();
        c.image_both_keep_local = true;
        let back: Config = serde_json::from_str(&serde_json::to_string(&c).unwrap()).unwrap();
        assert!(back.image_both_keep_local);
    }

    /// 七牛字段要能存能取；「平台=七牛」在配置里写的是小写 `qiniu`。
    #[test]
    fn qiniu_fields_roundtrip() {
        let mut c = Config::default();
        c.image_host = crate::image_host::ImageHostKind::Qiniu;
        c.image_host_qiniu_region = "华南-广东".to_string();
        c.image_host_qiniu_bucket = "markd-markd".to_string();
        c.image_host_qiniu_access_key = "AKID".to_string();
        c.image_host_qiniu_secret_key = "SECRET".to_string();
        c.image_host_qiniu_domain = "img.example.com".to_string();
        let json = serde_json::to_string(&c).unwrap();
        let back: Config = serde_json::from_str(&json).unwrap();
        assert_eq!(back.image_host, crate::image_host::ImageHostKind::Qiniu);
        assert_eq!(back.image_host_qiniu_region, "华南-广东");
        assert_eq!(back.image_host_qiniu_bucket, "markd-markd");
        assert_eq!(back.image_host_qiniu_access_key, "AKID");
        assert_eq!(back.image_host_qiniu_secret_key, "SECRET");
        assert_eq!(back.image_host_qiniu_domain, "img.example.com");
        // 密钥不落在文档里，只在这份 JSON 里；确认没被别的字段串台。
        assert!(back.image_host_oss_key_secret.is_empty());
    }

    /// 旧实例读不懂新平台名时逐字段回退，七牛那几项要原样保住。
    #[test]
    fn lenient_load_keeps_qiniu_fields() {
        let json = r#"{"theme":"Dark","image_host":"qiniu","image_host_qiniu_bucket":"markd-markd",
            "image_host_qiniu_domain":"touadcd4p.hn-bkt.clouddn.com","font_size":"很大"}"#;
        let c = Config::load_lenient(json);
        assert_eq!(c.theme, ThemeKind::Dark);
        assert_eq!(c.image_host, crate::image_host::ImageHostKind::Qiniu);
        assert_eq!(c.image_host_qiniu_bucket, "markd-markd");
        assert_eq!(c.image_host_qiniu_domain, "touadcd4p.hn-bkt.clouddn.com");
        // 只有那一项坏：字号退回默认。
        assert_eq!(c.font_size, 16.0);
    }

    /// 火山引擎 TOS 字段要能存能取；旧配置缺这几项时回退空值不报错。
    #[test]
    fn volc_fields_roundtrip_and_default_to_empty() {
        let mut c = Config::default();
        c.image_host = crate::image_host::ImageHostKind::Volcengine;
        c.image_host_volc_region = "华北2（北京）".to_string();
        c.image_host_volc_bucket = "markd-markd".to_string();
        c.image_host_volc_access_key = "AKID".to_string();
        c.image_host_volc_secret_key = "SECRET".to_string();
        let json = serde_json::to_string(&c).unwrap();
        let back: Config = serde_json::from_str(&json).unwrap();
        assert_eq!(
            back.image_host,
            crate::image_host::ImageHostKind::Volcengine
        );
        assert_eq!(back.image_host_volc_region, "华北2（北京）");
        assert_eq!(back.image_host_volc_bucket, "markd-markd");
        assert_eq!(back.image_host_volc_access_key, "AKID");
        assert_eq!(back.image_host_volc_secret_key, "SECRET");
        // 不与七牛/OSS 的字段串台。
        assert!(back.image_host_qiniu_bucket.is_empty());
        assert!(back.image_host_oss_bucket.is_empty());
        // 旧配置（还没有火山字段）照读，火山各项为空。
        let old_json = r#"{"theme":"Dark","image_host":"oss","image_host_oss_bucket":"b"}"#;
        let old: Config = serde_json::from_str(old_json).unwrap();
        assert!(old.image_host_volc_bucket.is_empty());
        assert!(old.image_host_volc_region.is_empty());
        assert!(old.image_host_volc_access_key.is_empty());
        assert!(old.image_host_volc_secret_key.is_empty());
        // 逐字段回退路径也要保住火山那几项。
        let lenient = Config::load_lenient(
            r#"{"theme":"Dark","image_host":"volcengine","image_host_volc_bucket":"markd-markd","font_size":"很大"}"#,
        );
        assert_eq!(
            lenient.image_host,
            crate::image_host::ImageHostKind::Volcengine
        );
        assert_eq!(lenient.image_host_volc_bucket, "markd-markd");
        assert_eq!(lenient.font_size, 16.0);
    }

    /// 百度 BOS 四个字段要能存能取；平台在配置里写的是小写 `baidu`；
    /// 缺字段的旧配置与逐字段回退路径都不能把它们连带清零。
    #[test]
    fn bos_fields_roundtrip_and_default_to_empty() {
        let mut c = Config::default();
        c.image_host = crate::image_host::ImageHostKind::Baidu;
        c.image_host_bos_region = "华北-北京".to_string();
        c.image_host_bos_bucket = "markd-markd".to_string();
        c.image_host_bos_access_key = "ALTAKid".to_string();
        c.image_host_bos_secret_key = "SECRET".to_string();
        let json = serde_json::to_string(&c).unwrap();
        let back: Config = serde_json::from_str(&json).unwrap();
        assert_eq!(back.image_host, crate::image_host::ImageHostKind::Baidu);
        assert_eq!(back.image_host_bos_region, "华北-北京");
        assert_eq!(back.image_host_bos_bucket, "markd-markd");
        assert_eq!(back.image_host_bos_access_key, "ALTAKid");
        assert_eq!(back.image_host_bos_secret_key, "SECRET");
        // 不与火山/七牛/OSS 的字段串台。
        assert!(back.image_host_volc_bucket.is_empty());
        assert!(back.image_host_qiniu_bucket.is_empty());
        assert!(back.image_host_oss_bucket.is_empty());
        // 旧配置（还没有百度字段）照读，百度各项为空。
        let old_json = r#"{"theme":"Dark","image_host":"baidu","image_host_bos_bucket":"b"}"#;
        let old: Config = serde_json::from_str(old_json).unwrap();
        assert_eq!(old.image_host_bos_bucket, "b");
        assert!(old.image_host_bos_region.is_empty());
        assert!(old.image_host_bos_access_key.is_empty());
        assert!(old.image_host_bos_secret_key.is_empty());
        // 逐字段回退路径（有个字段类型写错时）也要保住百度那几项。
        let lenient = Config::load_lenient(
            r#"{"theme":"Dark","image_host":"baidu","image_host_bos_bucket":"markd-markd","font_size":"很大"}"#,
        );
        assert_eq!(lenient.image_host, crate::image_host::ImageHostKind::Baidu);
        assert_eq!(lenient.image_host_bos_bucket, "markd-markd");
        assert!(lenient.image_host_bos_region.is_empty());
    }

    /// 华为云 OBS 四个字段要能存能取；平台在配置里写的是小写 `huawei`；
    /// 缺字段的旧配置与逐字段回退路径都不能把它们连带清零。
    #[test]
    fn obs_fields_roundtrip_and_default_to_empty() {
        let mut c = Config::default();
        c.image_host = crate::image_host::ImageHostKind::Huawei;
        c.image_host_obs_region = "华东-上海一".to_string();
        c.image_host_obs_bucket = "markd-makrd".to_string();
        c.image_host_obs_access_key = "HWAKID".to_string();
        c.image_host_obs_secret_key = "SECRET".to_string();
        let json = serde_json::to_string(&c).unwrap();
        let back: Config = serde_json::from_str(&json).unwrap();
        assert_eq!(back.image_host, crate::image_host::ImageHostKind::Huawei);
        assert_eq!(back.image_host_obs_region, "华东-上海一");
        assert_eq!(back.image_host_obs_bucket, "markd-makrd");
        assert_eq!(back.image_host_obs_access_key, "HWAKID");
        assert_eq!(back.image_host_obs_secret_key, "SECRET");
        // 不与百度/火山/阿里云的字段串台（阿里云那几项同样叫 bucket，但是另一个键名）。
        assert!(back.image_host_bos_bucket.is_empty());
        assert!(back.image_host_volc_bucket.is_empty());
        assert!(back.image_host_oss_bucket.is_empty());
        // 旧配置（还没有华为字段）照读，华为各项为空。
        let old_json = r#"{"theme":"Dark","image_host":"huawei","image_host_obs_bucket":"b"}"#;
        let old: Config = serde_json::from_str(old_json).unwrap();
        assert_eq!(old.image_host_obs_bucket, "b");
        assert!(old.image_host_obs_region.is_empty());
        assert!(old.image_host_obs_access_key.is_empty());
        assert!(old.image_host_obs_secret_key.is_empty());
        // 逐字段回退路径也要保住华为那几项。
        let lenient = Config::load_lenient(
            r#"{"theme":"Dark","image_host":"huawei","image_host_obs_bucket":"markd-makrd","font_size":"很大"}"#,
        );
        assert_eq!(lenient.image_host, crate::image_host::ImageHostKind::Huawei);
        assert_eq!(lenient.image_host_obs_bucket, "markd-makrd");
        assert!(lenient.image_host_obs_region.is_empty());
    }

    /// 腾讯云 COS 四个字段要能存能取；平台在配置里写的是小写 `tencent`；
    /// 缺字段的旧配置与逐字段回退路径都不能把它们连带清零。
    #[test]
    fn cos_fields_roundtrip_and_default_to_empty() {
        let mut c = Config::default();
        c.image_host = crate::image_host::ImageHostKind::Tencent;
        c.image_host_cos_region = "公有云园区-中国-南京".to_string();
        c.image_host_cos_bucket = "markd-1253518225".to_string();
        c.image_host_cos_secret_id = "AKIDX".to_string();
        c.image_host_cos_secret_key = "SECKEYX".to_string();
        let json = serde_json::to_string(&c).unwrap();
        let back: Config = serde_json::from_str(&json).unwrap();
        assert_eq!(back.image_host, crate::image_host::ImageHostKind::Tencent);
        assert_eq!(back.image_host_cos_region, "公有云园区-中国-南京");
        assert_eq!(back.image_host_cos_bucket, "markd-1253518225");
        assert_eq!(back.image_host_cos_secret_id, "AKIDX");
        assert_eq!(back.image_host_cos_secret_key, "SECKEYX");
        // 与另外五家对象存储的字段互不串台（华为那几项同样存桶名，但是另一个键名）。
        assert!(back.image_host_obs_bucket.is_empty());
        assert!(back.image_host_bos_bucket.is_empty());
        assert!(back.image_host_volc_bucket.is_empty());
        assert!(back.image_host_oss_bucket.is_empty());
        assert!(back.image_host_qiniu_bucket.is_empty());
        // 默认值与旧配置（还没有腾讯字段）照读，腾讯各项为空。
        let d = Config::default();
        assert_eq!(d.image_host_cos_region, "");
        assert!(d.image_host_cos_bucket.is_empty());
        assert!(d.image_host_cos_secret_id.is_empty());
        assert!(d.image_host_cos_secret_key.is_empty());
        let old: Config = serde_json::from_str(
            r#"{"theme":"Dark","image_host":"tencent","image_host_cos_bucket":"b-1"}"#,
        )
        .unwrap();
        assert_eq!(old.image_host_cos_bucket, "b-1");
        assert!(old.image_host_cos_region.is_empty());
        assert!(old.image_host_cos_secret_key.is_empty());
        // 逐字段回退路径也要保住腾讯那几项。
        let lenient = Config::load_lenient(
            r#"{"theme":"Dark","image_host":"tencent","image_host_cos_bucket":"markd-1253518225","font_size":"很大"}"#,
        );
        assert_eq!(
            lenient.image_host,
            crate::image_host::ImageHostKind::Tencent
        );
        assert_eq!(lenient.image_host_cos_bucket, "markd-1253518225");
        assert!(lenient.image_host_cos_region.is_empty());
    }

    /// 读到不认识的 `image_host` 时会怎样：逐字段回退会**丢掉这一项**（落回 `disabled`），
    /// 其余字段原样保住。这正是「装不上新平台的旧实例」遇到新平台名时的遭遇——
    /// 旧进程一存盘就把图床关掉，所以加平台后要提醒用户用新版界面重选一次。
    #[test]
    fn unknown_image_host_kind_falls_back_to_disabled_and_keeps_the_rest() {
        let lenient = Config::load_lenient(
            r#"{"theme":"Dark","image_host":"tencent-two","image_host_cos_bucket":"markd-1253518225","image_host_obs_bucket":"markd-makrd","font_size":"很大"}"#,
        );
        assert_eq!(
            lenient.image_host,
            crate::image_host::ImageHostKind::Disabled,
            "解析不了的平台名要落回默认值"
        );
        assert_eq!(lenient.image_host_cos_bucket, "markd-1253518225");
        assert_eq!(lenient.image_host_obs_bucket, "markd-makrd");
        // 出错那项之前的 theme、之后的两家桶名都要活下来。
        assert_eq!(lenient.theme, markd_core_theme::theme::ThemeKind::Dark);
        assert_eq!(lenient.image_host_cos_secret_id, "", "没写的项保持为空");
    }

    #[test]
    fn config_git_graph_window_geometry_roundtrip() {
        let mut c = Config::default();
        assert_eq!(c.git_graph_window_pos, None);
        assert_eq!(c.git_graph_window_size, None);
        c.git_graph_window_pos = Some([120.0, 80.0]);
        c.git_graph_window_size = Some([1024.0, 768.0]);
        let back: Config = serde_json::from_str(&serde_json::to_string(&c).unwrap()).unwrap();
        assert_eq!(back.git_graph_window_pos, Some([120.0, 80.0]));
        assert_eq!(back.git_graph_window_size, Some([1024.0, 768.0]));
        // 老配置缺字段时仍应能反序列化。
        let old: Config = serde_json::from_str(r#"{"theme":"Light"}"#).unwrap();
        assert_eq!(old.git_graph_window_pos, None);
    }

    #[test]
    fn parse_xdg_user_dirs_expands_home_and_ignores_comments() {
        let home = PathBuf::from("/home/alice");
        let content = r#"
# comment
XDG_DESKTOP_DIR="$HOME/桌面"
XDG_DOCUMENTS_DIR="${HOME}/文档"
"#;
        assert_eq!(
            parse_xdg_dir_value(content, "XDG_DESKTOP_DIR", &home),
            Some(PathBuf::from("/home/alice/桌面"))
        );
        assert_eq!(
            parse_xdg_dir_value(content, "XDG_DOCUMENTS_DIR", &home),
            Some(PathBuf::from("/home/alice/文档"))
        );
        assert_eq!(parse_xdg_dir_value(content, "XDG_MISSING", &home), None);
    }

    #[test]
    fn desktop_and_documents_dirs_are_non_empty() {
        assert!(!desktop_dir().as_os_str().is_empty());
        assert!(!documents_dir().as_os_str().is_empty());
    }

    /// 列表样式缺省为 100% 且跟随主题分级色，旧配置没有 list_style 字段时自动补齐。
    #[test]
    fn list_style_defaults_to_theme_colors_and_roundtrips() {
        let cfg = Config::default();
        assert_eq!(cfg.list_style.marker_scale, 100.0);
        assert_eq!(cfg.list_style.marker_color, None);
        let old: Config = serde_json::from_str(r#"{"theme":"Light"}"#).unwrap();
        assert_eq!(old.list_style, cfg.list_style);
        let mut custom = cfg.clone();
        custom.list_style.marker_scale = 135.0;
        custom.list_style.marker_color = Some([20, 40, 60]);
        let back: Config = serde_json::from_str(&serde_json::to_string(&custom).unwrap()).unwrap();
        assert_eq!(back.list_style, custom.list_style);
    }

    #[test]
    fn last_open_dir_remembers_pick_and_ignores_missing_dir() {
        let mut cfg = Config::default();
        assert!(cfg.last_open_dir_path().is_none());

        let dir = std::env::temp_dir().join(format!(
            "markd-last-open-dir-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("桌面文档.md");

        assert!(cfg.remember_open_dir(&file), "首次应记录目录");
        assert_eq!(cfg.last_open_dir_path().as_deref(), Some(dir.as_path()));
        let stored = cfg.last_open_dir.clone().unwrap();
        assert!(!cfg.remember_open_dir(&file), "目录没变不应重复写盘");

        // 旧配置缺 last_open_dir 字段时按 None 反序列化。
        let mut json = serde_json::to_value(&cfg).unwrap();
        json.as_object_mut().unwrap().remove("last_open_dir");
        let old: Config = serde_json::from_value(json).unwrap();
        assert!(old.last_open_dir.is_none());

        // 目录被删除后不能把已不存在的路径交给文件对话框。
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(cfg.last_open_dir, Some(stored));
        assert!(cfg.last_open_dir_path().is_none());
    }

    #[test]
    fn ipv6_probe_endpoint_defaults_for_old_config_and_round_trips() {
        let mut cfg = Config::default();
        assert_eq!(
            cfg.ipv6_probe_endpoint,
            markd_core_net::DEFAULT_PROBE_ENDPOINT
        );

        // 旧版 config.json 没有该字段时自动补默认值，不破坏加载。
        let mut json = serde_json::to_value(&cfg).unwrap();
        json.as_object_mut()
            .unwrap()
            .remove("ipv6_probe_endpoint");
        let old: Config = serde_json::from_value(json).unwrap();
        assert_eq!(
            old.ipv6_probe_endpoint,
            markd_core_net::DEFAULT_PROBE_ENDPOINT
        );

        // 用户自定义探测地址可正常持久化。
        cfg.ipv6_probe_endpoint = "https://[2400:3200::2]:8443/health".to_string();
        let back: Config = serde_json::from_str(&serde_json::to_string(&cfg).unwrap()).unwrap();
        assert_eq!(back.ipv6_probe_endpoint, cfg.ipv6_probe_endpoint);
    }
}
