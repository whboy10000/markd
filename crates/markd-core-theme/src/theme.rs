//! Author: aurelianus <aurelianus@126.com>

//! 主题系统：内置多套配色 + 全局字号/行高设置。

use egui::{Color32, Context, FontFamily, FontId, Visuals};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ThemeKind {
    #[default]
    // 旧主题 Github/Sepia 是浅色系，反序列化时归到 Light，避免老配置失效。
    #[serde(alias = "Github", alias = "Sepia")]
    Light,
    // 旧主题 Nord/Solarized 是深色系，归到 Dark。
    #[serde(alias = "Nord", alias = "Solarized")]
    Dark,
}

impl ThemeKind {
    pub const ALL: [ThemeKind; 2] = [ThemeKind::Light, ThemeKind::Dark];

    pub fn name(self) -> &'static str {
        match self {
            ThemeKind::Light => "浅色",
            ThemeKind::Dark => "深色",
        }
    }

    pub fn is_dark(self) -> bool {
        matches!(self, ThemeKind::Dark)
    }
}

/// 标题对齐方式（对应参考页 `left / center / right`）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum HeadingAlign {
    #[default]
    Left,
    Center,
    Right,
}

impl HeadingAlign {
    pub const ALL: [HeadingAlign; 3] = [
        HeadingAlign::Left,
        HeadingAlign::Center,
        HeadingAlign::Right,
    ];
    pub fn key(self) -> &'static str {
        match self {
            HeadingAlign::Left => "left",
            HeadingAlign::Center => "center",
            HeadingAlign::Right => "right",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            HeadingAlign::Left => "左对齐",
            HeadingAlign::Center => "居中",
            HeadingAlign::Right => "右对齐",
        }
    }
    pub fn egui_align(self) -> egui::Align {
        match self {
            HeadingAlign::Left => egui::Align::LEFT,
            HeadingAlign::Center => egui::Align::Center,
            HeadingAlign::Right => egui::Align::RIGHT,
        }
    }
}

/// 中文字体下拉的可选项。
///
/// 「思源黑体」与「Noto Sans SC」来自 `markd-core-font` 的按需下载字体库，
/// 没下载时标题会回退到后续的中文兜底链，可到「设置 → 字体库」一键下载。
pub const HEADING_CJK_FONTS: [&str; 7] = [
    "阿里巴巴普惠体",
    "苹方",
    "宋体",
    "楷体",
    "思源宋体",
    "思源黑体",
    "Noto Sans SC",
];
/// 英文字体下拉的可选项。
///
/// 「Inter」与「Fira Code」同样来自按需下载字体库。
pub const HEADING_LATIN_FONTS: [&str; 8] = [
    "阿里巴巴普惠体",
    "Georgia",
    "Times New Roman",
    "Arial",
    "Helvetica Neue",
    "等宽字体",
    "Inter",
    "Fira Code",
];

fn heading_cjk_slug(label: &str) -> &'static str {
    match label {
        "苹方" => "pf",
        "宋体" => "song",
        "楷体" => "kai",
        "思源宋体" => "shserif",
        "思源黑体" => "shs",
        "Noto Sans SC" => "nsc",
        _ => "ali",
    }
}

fn heading_latin_slug(label: &str) -> &'static str {
    match label {
        "Georgia" => "georgia",
        "Times New Roman" => "times",
        "Arial" => "arial",
        "Helvetica Neue" => "helv",
        "等宽字体" => "mono",
        "Inter" => "inter",
        "Fira Code" => "firacode",
        _ => "ali",
    }
}

/// 标题样式的字族名：`markd-h{b|r}-{cjk}-{latin}`，
/// 由 `markd-core-font` 在安装字体时预注册成「英文字体 → 中文字体 → 正文兜底链」的组合族。
pub fn heading_family_name(cjk: &str, latin: &str, bold: bool) -> String {
    format!(
        "markd-h{}-{}-{}",
        if bold { "b" } else { "r" },
        heading_cjk_slug(cjk),
        heading_latin_slug(latin)
    )
}

/// 标题默认段前距（px）。
pub const DEFAULT_HEADING_SPACE_BEFORE: f32 = 24.0;
/// 标题默认段后距（px）。
pub const DEFAULT_HEADING_SPACE_AFTER: f32 = 16.0;
pub fn default_heading_space_before() -> f32 {
    DEFAULT_HEADING_SPACE_BEFORE
}
pub fn default_heading_space_after() -> f32 {
    DEFAULT_HEADING_SPACE_AFTER
}

/// 单个标题级别的用户样式（存配置、由渲染层消费，不写进 Markdown 源文）。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HeadingStyle {
    pub size: f32,
    pub cjk: String,
    pub latin: String,
    pub bold: bool,
    pub underline: bool,
    pub align: HeadingAlign,
    pub lh: f32,
    /// 段前距 px（标题上方的垂直留白，0–96）。
    #[serde(default = "default_heading_space_before")]
    pub space_before: f32,
    /// 段后距 px（标题下方的垂直留白，0–96）。
    #[serde(default = "default_heading_space_after")]
    pub space_after: f32,
}

impl HeadingStyle {
    pub fn font_family(&self) -> egui::FontFamily {
        egui::FontFamily::Name(heading_family_name(&self.cjk, &self.latin, self.bold).into())
    }
    pub fn clamp_num(v: f32, is_size: bool) -> f32 {
        if !v.is_finite() {
            return if is_size { 16.0 } else { 1.35 };
        }
        if is_size {
            ((v * 2.0).round() / 2.0).clamp(10.0, 96.0)
        } else {
            ((v * 100.0).round() / 100.0).clamp(1.0, 3.0)
        }
    }
    /// 段前 / 段后距统一限幅：整数 px，范围 0–96。
    pub fn clamp_spacing(v: f32, fallback: f32) -> f32 {
        if !v.is_finite() {
            return fallback.round().clamp(0.0, 96.0);
        }
        v.round().clamp(0.0, 96.0)
    }
    pub fn margin_before(&self) -> f32 {
        Self::clamp_spacing(self.space_before, DEFAULT_HEADING_SPACE_BEFORE)
    }
    pub fn margin_after(&self) -> f32 {
        Self::clamp_spacing(self.space_after, DEFAULT_HEADING_SPACE_AFTER)
    }
}

/// 参考页 `HEADING_DEFAULTS`：H1–H6 默认分学段字号（32 / 24 / 20 / 16 / 14 / 14px）
/// 与默认段前 24px、段后 16px。
pub fn default_heading_styles() -> [HeadingStyle; 6] {
    let mk = |size: f32, lh: f32| HeadingStyle {
        size,
        // 标题默认：中英文统一使用阿里巴巴普惠体；用户未安装时由字体组合族
        // 直接回退到当前平台（macOS / Windows / Linux）的系统默认字体。
        cjk: "阿里巴巴普惠体".to_string(),
        latin: "阿里巴巴普惠体".to_string(),
        bold: true,
        underline: false,
        align: HeadingAlign::Left,
        lh,
        space_before: DEFAULT_HEADING_SPACE_BEFORE,
        space_after: DEFAULT_HEADING_SPACE_AFTER,
    };
    [
        mk(32.0, 1.35),
        mk(24.0, 1.35),
        mk(20.0, 1.35),
        mk(16.0, 1.35),
        mk(14.0, 1.35),
        mk(14.0, 1.35),
    ]
}

/// 正文普通段落的用户样式（设置 → 段落；存配置、由渲染与编辑层消费）。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ParagraphStyle {
    /// 首行缩进字符数（0–10）。
    pub indent: f32,
    pub cjk: String,
    pub latin: String,
    /// 字号 px（10–36，步进 0.5）。
    pub size: f32,
    pub bold: bool,
    pub underline: bool,
    pub italic: bool,
    pub align: HeadingAlign,
    /// 行间距倍数（1–3，保留两位小数）。
    pub lh: f32,
    /// 段落间距 px（0–48，整数）。
    pub spacing: f32,
}

impl ParagraphStyle {
    pub fn font_family(&self) -> egui::FontFamily {
        egui::FontFamily::Name(heading_family_name(&self.cjk, &self.latin, self.bold).into())
    }

    pub fn clamp_size(v: f32) -> f32 {
        if !v.is_finite() {
            return default_paragraph_style().size;
        }
        ((v * 2.0).round() / 2.0).clamp(10.0, 36.0)
    }

    pub fn clamp_lh(v: f32) -> f32 {
        if !v.is_finite() {
            return default_paragraph_style().lh;
        }
        ((v * 100.0).round() / 100.0).clamp(1.0, 3.0)
    }

    pub fn clamp_spacing(v: f32) -> f32 {
        if !v.is_finite() {
            return default_paragraph_style().spacing;
        }
        v.round().clamp(0.0, 48.0)
    }

    pub fn clamp_indent(v: f32) -> f32 {
        if !v.is_finite() {
            return default_paragraph_style().indent;
        }
        v.round().clamp(0.0, 10.0)
    }
}

/// 普通正文段落默认样式。
pub fn default_paragraph_style() -> ParagraphStyle {
    ParagraphStyle {
        indent: 0.0,
        cjk: "阿里巴巴普惠体".to_string(),
        latin: "阿里巴巴普惠体".to_string(),
        size: 16.0,
        bold: false,
        underline: false,
        italic: false,
        align: HeadingAlign::Left,
        // 默认值：字号 16px、行高 1.5 倍、段距 12px。
        lh: 1.5,
        spacing: 12.0,
    }
}

impl Default for ParagraphStyle {
    fn default() -> Self {
        default_paragraph_style()
    }
}

/// 引用块外观：左侧竖线颜色 / 粗细、背景强度与四角圆角。
/// 默认值对齐参考网页 `blockquote`：3.5px 紫色竖线、18px/13px 内边距（内边距固定在渲染层）、
/// 浅色 `#f6f7ff` / 深色 `rgba(139,147,255,.08)` 背景、四角 12px 圆角。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct QuoteStyle {
    /// 左侧竖线颜色；None 跟随主题默认紫色。
    #[serde(default)]
    pub bar_color: Option<[u8; 3]>,
    /// 左侧竖线粗细（1–8px，步进 0.5）。
    #[serde(default = "default_quote_bar_width")]
    pub bar_width: f32,
    /// 背景强度百分比（0–100）。
    #[serde(default = "default_quote_bg_opacity")]
    pub bg_opacity: f32,
    /// 四角圆角（0–24px）。
    #[serde(default = "default_quote_radius")]
    pub radius: f32,
}

fn default_quote_bar_width() -> f32 {
    3.5
}
fn default_quote_bg_opacity() -> f32 {
    100.0
}
fn default_quote_radius() -> f32 {
    12.0
}

pub fn default_quote_style() -> QuoteStyle {
    QuoteStyle {
        bar_color: None,
        bar_width: default_quote_bar_width(),
        bg_opacity: default_quote_bg_opacity(),
        radius: default_quote_radius(),
    }
}

impl Default for QuoteStyle {
    fn default() -> Self {
        default_quote_style()
    }
}

impl QuoteStyle {
    pub fn clamp_width(v: f32) -> f32 {
        if !v.is_finite() {
            return default_quote_bar_width();
        }
        ((v * 2.0).round() / 2.0).clamp(1.0, 8.0)
    }
    pub fn clamp_opacity(v: f32) -> f32 {
        if !v.is_finite() {
            return default_quote_bg_opacity();
        }
        v.round().clamp(0.0, 100.0)
    }
    pub fn clamp_radius(v: f32) -> f32 {
        if !v.is_finite() {
            return default_quote_radius();
        }
        v.round().clamp(0.0, 24.0)
    }
}

/// 列表标记外观：无序符号 / 有序编号 / 任务标记的统一大小与颜色。
/// 默认 100%，颜色不自定义时跟随参考网页的分级主题色。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ListStyle {
    /// 标记大小百分比（50–200，步进 5，默认 100）。
    #[serde(default = "default_list_marker_scale")]
    pub marker_scale: f32,
    /// 标记颜色 RGB；`None` 表示跟随参考网页的分级主题色。
    #[serde(default)]
    pub marker_color: Option<[u8; 3]>,
}

fn default_list_marker_scale() -> f32 {
    100.0
}

pub fn default_list_style() -> ListStyle {
    ListStyle {
        marker_scale: default_list_marker_scale(),
        marker_color: None,
    }
}

impl Default for ListStyle {
    fn default() -> Self {
        default_list_style()
    }
}

impl ListStyle {
    pub fn clamp_scale(v: f32) -> f32 {
        if !v.is_finite() {
            return default_list_marker_scale();
        }
        ((v / 5.0).round() * 5.0).clamp(50.0, 200.0)
    }
}

#[derive(Clone)]
pub struct Theme {
    pub kind: ThemeKind,
    pub bg: Color32,
    pub panel: Color32,
    pub text: Color32,
    pub dim: Color32,
    pub accent: Color32,
    pub code_bg: Color32,
    /// 代码块盒子背景渐变的上端色（默认对齐网页 `--cb-surface`：浅色 #EDF1FD，深色 #0D1427）。
    /// 用户覆盖 `ThemeColor::CodeBg` 时与 `code_bg_bottom` 一起改为所选纯色。
    pub code_bg_top: Color32,
    /// 代码块盒子背景渐变的下端色（浅色 #F4F7FF，深色 #10182C）。
    pub code_bg_bottom: Color32,
    /// 代码块顶部功能栏背景：比 `code_bg` 深一档，区分「功能栏 / 显示区」。
    pub code_header: Color32,
    pub border: Color32,
    pub heading: Color32,
    /// H1–H6 用户标题样式（配置注入，渲染层消费）。
    pub heading_styles: [HeadingStyle; 6],
    /// 普通正文段落样式（配置注入；只作用于普通段落，不影响标题/引用/列表）。
    pub paragraph: ParagraphStyle,
    pub link: Color32,
    pub quote: Color32,
    /// 引用块左侧竖线颜色 / 粗细、背景色与四角圆角（配置注入，渲染层消费）。
    pub quote_bar: Color32,
    pub quote_bg: Color32,
    pub quote_bar_width: f32,
    pub quote_radius: f32,
    /// 列表标记大小倍率（由设置「列表」注入，1.0 = 默认大小）。
    pub list_marker_scale: f32,
    /// 列表标记颜色（仅在用户自定义颜色时生效；默认跟随网页分级主题色）。
    pub list_marker_color: Color32,
    /// 是否使用用户自定义的列表标记颜色；`false` 时按参考网页逐级取色。
    pub list_marker_custom: bool,
    pub table_head: Color32,
    /// 表格线（外框 + 行列分隔线）。浅色主题固定 #F3F3F3，比通用 border 更浅一档。
    pub table_line: Color32,
    pub selection: Color32,
    /// `==行内高亮==` 的底色。默认随主题，用户可在设置里覆盖。
    pub highlight: Color32,
    pub body: f32,
    pub mono: f32,
    /// 源码模式行距，字号的倍数；由配置项 `line_height` 注入。
    pub line_height: f32,
    /// Mermaid frontmatter 派生出的图表节点调色板；`None` 时用内置浅/深色调色板。
    pub diagram_colors: Option<Vec<Color32>>,
}

fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

/// 用户可自定义的主题颜色项。数据驱动的 UI 与覆盖逻辑共用此枚举，
/// 避免为 15 个颜色字段各写一遍重复代码。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ThemeColor {
    Bg,
    Panel,
    Text,
    Dim,
    Accent,
    CodeBg,
    CodeHeader,
    Border,
    Heading,
    Link,
    Quote,
    TableHead,
    TableLine,
    Selection,
    /// `==行内高亮==` 的背景色，与「选中高亮」是两个不同的东西。
    Highlight,
}

impl ThemeColor {
    pub const ALL: [ThemeColor; 15] = [
        ThemeColor::Bg,
        ThemeColor::Panel,
        ThemeColor::Text,
        ThemeColor::Dim,
        ThemeColor::Accent,
        ThemeColor::CodeBg,
        ThemeColor::CodeHeader,
        ThemeColor::Border,
        ThemeColor::Heading,
        ThemeColor::Link,
        ThemeColor::Quote,
        ThemeColor::TableHead,
        ThemeColor::TableLine,
        ThemeColor::Selection,
        ThemeColor::Highlight,
    ];

    /// 设置面板里显示的中文名。
    pub fn label(self) -> &'static str {
        match self {
            ThemeColor::Bg => "编辑区背景",
            ThemeColor::Panel => "侧栏背景",
            ThemeColor::Text => "正文文字",
            ThemeColor::Dim => "次要文字",
            ThemeColor::Accent => "强调色",
            ThemeColor::CodeBg => "代码块背景",
            ThemeColor::CodeHeader => "代码块标题栏",
            ThemeColor::Border => "边框",
            ThemeColor::Heading => "标题",
            ThemeColor::Link => "链接",
            ThemeColor::Quote => "引用",
            ThemeColor::TableHead => "表头背景",
            ThemeColor::TableLine => "表格线",
            ThemeColor::Selection => "选中高亮",
            ThemeColor::Highlight => "行内高亮",
        }
    }

    /// 从主题里读出该项颜色的 RGB。
    pub fn rgb_of(self, t: &Theme) -> [u8; 3] {
        let c = match self {
            ThemeColor::Bg => t.bg,
            ThemeColor::Panel => t.panel,
            ThemeColor::Text => t.text,
            ThemeColor::Dim => t.dim,
            ThemeColor::Accent => t.accent,
            ThemeColor::CodeBg => t.code_bg,
            ThemeColor::CodeHeader => t.code_header,
            ThemeColor::Border => t.border,
            ThemeColor::Heading => t.heading,
            ThemeColor::Link => t.link,
            ThemeColor::Quote => t.quote,
            ThemeColor::TableHead => t.table_head,
            ThemeColor::TableLine => t.table_line,
            ThemeColor::Selection => t.selection,
            ThemeColor::Highlight => t.highlight,
        };
        [c.r(), c.g(), c.b()]
    }

    /// 某个主题下该项的默认 RGB（默认配色的唯一来源仍是 `Theme::get`）。
    pub fn default_rgb(self, kind: ThemeKind) -> [u8; 3] {
        self.rgb_of(&Theme::get(kind))
    }

    /// 该项在主题里的可变引用，供覆盖写入。
    fn field_mut<'a>(self, t: &'a mut Theme) -> &'a mut Color32 {
        match self {
            ThemeColor::Bg => &mut t.bg,
            ThemeColor::Panel => &mut t.panel,
            ThemeColor::Text => &mut t.text,
            ThemeColor::Dim => &mut t.dim,
            ThemeColor::Accent => &mut t.accent,
            ThemeColor::CodeBg => &mut t.code_bg,
            ThemeColor::CodeHeader => &mut t.code_header,
            ThemeColor::Border => &mut t.border,
            ThemeColor::Heading => &mut t.heading,
            ThemeColor::Link => &mut t.link,
            ThemeColor::Quote => &mut t.quote,
            ThemeColor::TableHead => &mut t.table_head,
            ThemeColor::TableLine => &mut t.table_line,
            ThemeColor::Selection => &mut t.selection,
            ThemeColor::Highlight => &mut t.highlight,
        }
    }
}

/// 用户对主题颜色的覆盖。`None` 表示未覆盖（跟随当前主题默认色），
/// `Some(rgb)` 表示用户自定义。每项独立，故「恢复默认」只需写回 None。
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ColorOverrides {
    #[serde(default)]
    pub bg: Option<[u8; 3]>,
    #[serde(default)]
    pub panel: Option<[u8; 3]>,
    #[serde(default)]
    pub text: Option<[u8; 3]>,
    #[serde(default)]
    pub dim: Option<[u8; 3]>,
    #[serde(default)]
    pub accent: Option<[u8; 3]>,
    #[serde(default)]
    pub code_bg: Option<[u8; 3]>,
    #[serde(default)]
    pub code_header: Option<[u8; 3]>,
    #[serde(default)]
    pub border: Option<[u8; 3]>,
    #[serde(default)]
    pub heading: Option<[u8; 3]>,
    #[serde(default)]
    pub link: Option<[u8; 3]>,
    #[serde(default)]
    pub quote: Option<[u8; 3]>,
    #[serde(default)]
    pub table_head: Option<[u8; 3]>,
    #[serde(default)]
    pub table_line: Option<[u8; 3]>,
    #[serde(default)]
    pub selection: Option<[u8; 3]>,
    #[serde(default)]
    pub highlight: Option<[u8; 3]>,
}

impl ColorOverrides {
    pub fn get(&self, c: ThemeColor) -> Option<[u8; 3]> {
        match c {
            ThemeColor::Bg => self.bg,
            ThemeColor::Panel => self.panel,
            ThemeColor::Text => self.text,
            ThemeColor::Dim => self.dim,
            ThemeColor::Accent => self.accent,
            ThemeColor::CodeBg => self.code_bg,
            ThemeColor::CodeHeader => self.code_header,
            ThemeColor::Border => self.border,
            ThemeColor::Heading => self.heading,
            ThemeColor::Link => self.link,
            ThemeColor::Quote => self.quote,
            ThemeColor::TableHead => self.table_head,
            ThemeColor::TableLine => self.table_line,
            ThemeColor::Selection => self.selection,
            ThemeColor::Highlight => self.highlight,
        }
    }

    pub fn set(&mut self, c: ThemeColor, value: Option<[u8; 3]>) {
        let slot = match c {
            ThemeColor::Bg => &mut self.bg,
            ThemeColor::Panel => &mut self.panel,
            ThemeColor::Text => &mut self.text,
            ThemeColor::Dim => &mut self.dim,
            ThemeColor::Accent => &mut self.accent,
            ThemeColor::CodeBg => &mut self.code_bg,
            ThemeColor::CodeHeader => &mut self.code_header,
            ThemeColor::Border => &mut self.border,
            ThemeColor::Heading => &mut self.heading,
            ThemeColor::Link => &mut self.link,
            ThemeColor::Quote => &mut self.quote,
            ThemeColor::TableHead => &mut self.table_head,
            ThemeColor::TableLine => &mut self.table_line,
            ThemeColor::Selection => &mut self.selection,
            ThemeColor::Highlight => &mut self.highlight,
        };
        *slot = value;
    }

    /// 把覆盖项盖到主题上（只动 Some 的项）。
    pub fn apply_to(&self, t: &mut Theme) {
        for c in ThemeColor::ALL {
            if let Some(rgb) = self.get(c) {
                *c.field_mut(t) = Color32::from_rgb(rgb[0], rgb[1], rgb[2]);
            }
        }
        // 用户自定义代码块背景色时按纯色覆盖整块盒子；未覆盖则保留内置网页渐变。
        if let Some(rgb) = self.code_bg {
            let c = Color32::from_rgb(rgb[0], rgb[1], rgb[2]);
            t.code_bg_top = c;
            t.code_bg_bottom = c;
        }
    }

    pub fn is_empty(&self) -> bool {
        ThemeColor::ALL.iter().all(|c| self.get(*c).is_none())
    }
}

impl Theme {
    pub fn get(kind: ThemeKind) -> Self {
        let (
            bg,
            panel,
            text,
            dim,
            accent,
            code_bg,
            code_header,
            border,
            heading,
            link,
            quote,
            table_head,
            selection,
            highlight,
        ) = match kind {
            // 浅色编辑区 #FFFFFF、侧栏 #F3F3F3、选区 #ADD6FF；
            // 链接改为品牌靛蓝 #4F46E5（与引用竖线 #6366F1、紫色光标同一体系，
            // 比默认 VS Code 蓝更贴合整体，白底对比度约 6:1）。
            // 代码/Front Matter 盒子共用：编辑区 #FBFCFF（用户指定统一底色），功能区 #F2F2F4（比编辑区深一档）
            ThemeKind::Light => (
                rgb(255, 255, 255),
                rgb(243, 243, 243),
                rgb(0, 0, 0),
                rgb(139, 139, 139),
                rgb(0, 106, 177),
                rgb(251, 252, 255),
                rgb(242, 242, 244),
                rgb(229, 229, 229),
                rgb(0, 0, 0),
                rgb(79, 70, 229),
                rgb(106, 115, 125),
                // 表格标题行 #F7F7F7：比数据行（#FFFFFF）略深，铺满整个标题行
                rgb(247, 247, 247),
                rgb(173, 214, 255),
                rgb(255, 235, 130),
            ),
            // 深色编辑区 #1E1E1E、侧栏 #252526、选区 #264F78；
            // 链接改为浅靛蓝 #A5B4FC（与深色紫色光标 #A78BFA 呼应，暗底对比度约 9:1）。
            ThemeKind::Dark => (
                rgb(30, 30, 30),
                rgb(37, 37, 38),
                rgb(212, 212, 212),
                rgb(133, 133, 133),
                rgb(55, 148, 255),
                rgb(45, 45, 45),
                rgb(38, 38, 38),
                rgb(69, 69, 69),
                rgb(255, 255, 255),
                rgb(165, 180, 252),
                rgb(156, 163, 175),
                rgb(51, 51, 51),
                rgb(38, 79, 120),
                rgb(92, 74, 18),
            ),
        };
        // 参考网页 `pre.md-code` 的外壳渐变 `--cb-surface`：
        // 浅色 linear-gradient(180deg,#edf1fd 0%,#f4f7ff 100%)；
        // 深色 linear-gradient(180deg,#0d1427 0%,#10182c 100%)。
        let (code_bg_top, code_bg_bottom) = match kind {
            ThemeKind::Light => (
                Color32::from_rgb(237, 241, 253),
                Color32::from_rgb(244, 247, 255),
            ),
            ThemeKind::Dark => (Color32::from_rgb(13, 20, 39), Color32::from_rgb(16, 24, 44)),
        };
        Self {
            kind,
            bg,
            panel,
            text,
            dim,
            accent,
            code_bg,
            code_bg_top,
            code_bg_bottom,
            code_header,
            border,
            heading,
            link,
            quote,
            quote_bar: match kind {
                ThemeKind::Light => rgb(99, 102, 241),
                ThemeKind::Dark => rgb(139, 147, 255),
            },
            quote_bg: match kind {
                ThemeKind::Light => rgb(246, 247, 255),
                ThemeKind::Dark => Color32::from_rgba_unmultiplied(139, 147, 255, 20),
            },
            quote_bar_width: default_quote_bar_width(),
            quote_radius: default_quote_radius(),
            list_marker_scale: 1.0,
            list_marker_color: match kind {
                ThemeKind::Light => rgb(99, 102, 241),
                ThemeKind::Dark => rgb(139, 147, 255),
            },
            list_marker_custom: false,
            table_head,
            selection,
            highlight,
            heading_styles: default_heading_styles(),
            paragraph: default_paragraph_style(),
            body: 16.0,
            // 代码字体与正文同字号（运行时还会按 config.font_size 覆盖两者）。
            mono: 16.0,
            line_height: 1.4,
            table_line: if kind == ThemeKind::Light {
                // 表格线统一用 #F3F3F3（与侧栏同色），比通用 border 更浅
                rgb(243, 243, 243)
            } else {
                border
            },
            diagram_colors: None,
        }
    }

    /// 按主题默认配色 + 用户覆盖构造主题。默认配色仍唯一来源于 `get()`，
    /// 这里只在其上盖一层用户自定义颜色。
    pub fn get_with_overrides(kind: ThemeKind, overrides: &ColorOverrides) -> Self {
        let mut theme = Self::get(kind);
        overrides.apply_to(&mut theme);
        theme
    }

    /// 把「引用」页的用户样式注入主题：默认竖线颜色随主题是紫色，
    /// 用户自定义后覆盖；背景强度按百分比缩放默认背景的透明度。
    pub fn apply_quote_style(&mut self, style: &QuoteStyle) {
        self.quote_bar = style
            .bar_color
            .map(|c| Color32::from_rgb(c[0], c[1], c[2]))
            .unwrap_or(match self.kind {
                ThemeKind::Light => rgb(99, 102, 241),
                ThemeKind::Dark => rgb(139, 147, 255),
            });
        self.quote_bar_width = QuoteStyle::clamp_width(style.bar_width);
        self.quote_radius = QuoteStyle::clamp_radius(style.radius);
        let (r, g, b, a) = match self.kind {
            ThemeKind::Light => (246, 247, 255, 255),
            ThemeKind::Dark => (139, 147, 255, 20),
        };
        let opacity = QuoteStyle::clamp_opacity(style.bg_opacity) / 100.0;
        self.quote_bg =
            Color32::from_rgba_unmultiplied(r, g, b, (a as f32 * opacity).round() as u8);
    }

    /// 把「列表」页的用户样式注入主题：未选色时跟随参考网页的分级主题色。
    pub fn apply_list_style(&mut self, style: &ListStyle) {
        self.list_marker_scale = ListStyle::clamp_scale(style.marker_scale) / 100.0;
        match style.marker_color {
            Some(c) => {
                self.list_marker_color = Color32::from_rgb(c[0], c[1], c[2]);
                self.list_marker_custom = true;
            }
            None => {
                self.list_marker_color = self.brand_purple();
                self.list_marker_custom = false;
            }
        }
    }

    /// 产品紫色主题主色（浅色 #6366f1 / 深色 #8b93ff）：界面整体强调色偏紫，
    /// 但 `accent` 允许用户自定义或沿用 VS Code 蓝；书签、目录等品牌化 UI
    /// 始终使用这套紫色，不随蓝色 accent 跑偏。
    pub fn brand_purple(&self) -> Color32 {
        match self.kind {
            ThemeKind::Light => rgb(99, 102, 241),
            ThemeKind::Dark => rgb(139, 147, 255),
        }
    }

    /// 产品紫色主题第二色（浅色 #8b5cf6 / 深色 #a78bfa），用于紫色系渐变。
    pub fn brand_purple2(&self) -> Color32 {
        match self.kind {
            ThemeKind::Light => rgb(139, 92, 246),
            ThemeKind::Dark => rgb(167, 139, 250),
        }
    }

    /// 书签专用紫色主色（与工具栏/弹窗/目录一致的品牌紫）。
    pub fn bookmark_color(&self) -> Color32 {
        self.brand_purple()
    }

    /// 书签紫色渐变的第二色。
    pub fn bookmark_color2(&self) -> Color32 {
        self.brand_purple2()
    }

    /// 加粗文字的强调色：中文加粗只靠字重不够醒目，
    /// 每个主题单独配一个暖色，和链接蓝、标题黑拉开距离。
    pub fn bold_color(&self) -> Color32 {
        match self.kind {
            ThemeKind::Light => rgb(180, 83, 9),
            ThemeKind::Dark => rgb(255, 198, 109),
        }
    }

    /// 行内代码背景：浅色用极浅灰蓝（方案 B），深色用低透明度天蓝叠加
    /// （方案 C：rgba(125,211,252,0.12)，叠在正文底色上更柔和）。
    pub fn inline_code_bg(&self) -> Color32 {
        match self.kind {
            ThemeKind::Light => rgb(239, 241, 245),
            ThemeKind::Dark => Color32::from_rgba_unmultiplied(125, 211, 252, 31),
        }
    }

    /// 行内代码文字色：浅色用品红点缀、深色用亮天蓝，和正文拉开层次，
    /// 不至于淹没在大段文字里。
    pub fn inline_code_fg(&self) -> Color32 {
        match self.kind {
            ThemeKind::Light => rgb(214, 51, 108),
            ThemeKind::Dark => rgb(125, 211, 252),
        }
    }

    /// 行内代码描边：浅色方案 B 带一圈很淡的冷灰边，深色方案 C 不描边。
    pub fn inline_code_border(&self) -> Option<Color32> {
        match self.kind {
            ThemeKind::Light => Some(rgb(226, 230, 238)),
            ThemeKind::Dark => None,
        }
    }

    pub fn heading_style(&self, level: u8) -> &HeadingStyle {
        &self.heading_styles[(level.clamp(1, 6) - 1) as usize]
    }

    pub fn heading_size(&self, level: u8) -> f32 {
        self.heading_style(level).size
    }

    /// 标题文字色：H1–H5 用主题标题色，H6 默认偏灰（与次要灰混合 50%），
    /// 浅色/深色主题都保持可读且与正文形成层级。
    pub fn heading_text_color(&self, level: u8) -> Color32 {
        if level.clamp(1, 6) != 6 {
            return self.heading;
        }
        let mix = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * 0.5).round() as u8;
        Color32::from_rgba_unmultiplied(
            mix(self.heading.r(), self.dim.r()),
            mix(self.heading.g(), self.dim.g()),
            mix(self.heading.b(), self.dim.b()),
            mix(self.heading.a(), self.dim.a()),
        )
    }

    /// 光标所在行的整行底色：主题强调色的低透明度版本（约 5%），
    /// 浅色主题下接近 VS Code 的 editor.lineHighlightBackground，不遮挡文字。
    /// 浓度刻意压得很淡：这条带子铺在正文下面，颜色一深就像一条糊在纸面上的色带。
    pub fn line_highlight(&self) -> Color32 {
        Color32::from_rgba_unmultiplied(self.accent.r(), self.accent.g(), self.accent.b(), 14)
    }

    /// 行内高亮（`==文字==`）的底色：默认浅色暖黄、深色低饱和琥珀，
    /// 用户可在「设置 → 外观 → 行内高亮」里覆盖。渲染态与编辑态共用这一处。
    pub fn highlight_bg(&self) -> Color32 {
        self.highlight
    }

    /// 激活态空段落（Block::Blank）的占位高度：与普通正文段落的一行行高一致。
    /// 只用于正在编辑的空行，普通渲染态的空行仍用紧凑的 `BLANK_ROW_HEIGHT`，
    /// 避免整篇文档的段落间距被撑大；这样回车新建空行/落字时行高不再突变。
    pub fn blank_edit_height(&self) -> f32 {
        (self.paragraph.size * self.paragraph.lh).max(1.0)
    }

    /// 高亮底色上的文字色。底色亮时沿用正文色，底色暗时切成近白——
    /// 否则用户把高亮调成深蓝/深灰之后，黑字会糊在底色里看不清。
    pub fn highlight_fg(&self) -> Color32 {
        if self.highlight.intensity() < 0.5 {
            rgb(250, 250, 250)
        } else {
            self.text
        }
    }

    pub fn fmt(&self, size: f32) -> egui::text::TextFormat {
        egui::text::TextFormat {
            font_id: FontId::new(size, FontFamily::Proportional),
            color: self.text,
            ..Default::default()
        }
    }

    pub fn mono_fmt(&self) -> egui::text::TextFormat {
        egui::text::TextFormat {
            font_id: FontId::new(self.mono, FontFamily::Monospace),
            color: self.text,
            ..Default::default()
        }
    }

    /// 代码块字号：对齐参考网页 `--cb-fs: 13px`（默认正文 16pt 时正好 13px）。
    /// 跟随设置里的正文字号按比例缩放，设置页「字体大小（正文）」承诺代码同步缩放。
    pub fn code_font_size(&self) -> f32 {
        self.mono * (13.0 / 16.0)
    }

    /// 代码块行高：对齐参考网页 `--cb-lh: 22px`（默认正文 16pt 时正好 22px）。
    pub fn code_line_height(&self) -> f32 {
        self.mono * (22.0 / 16.0)
    }

    /// 代码块专用文字格式：字号 13px、行高 22px（随正文字号等比缩放）。
    /// 不能直接用 `mono_fmt`——它给源码模式 / 行内代码用，和正文同字号。
    pub fn code_fmt(&self) -> egui::text::TextFormat {
        egui::text::TextFormat {
            font_id: FontId::new(self.code_font_size(), FontFamily::Monospace),
            color: self.text,
            line_height: Some(self.code_line_height()),
            ..Default::default()
        }
    }

    pub fn bold_fmt(&self, size: f32, color: Color32) -> egui::text::TextFormat {
        egui::text::TextFormat {
            // 用专门注册的 markd-bold 字族（真粗体字重），与编辑态 inline_job 一致。
            // 不能用 Proportional + wght variation：中文字体多为静态字重，不生效，
            // 表现就是「加粗时是粗的、鼠标离开后变细」。
            font_id: FontId::new(size, FontFamily::Name("markd-bold".into())),
            color,
            ..Default::default()
        }
    }

    pub fn apply(&self, ctx: &Context) {
        let mut visuals = if self.kind.is_dark() {
            Visuals::dark()
        } else {
            Visuals::light()
        };
        visuals.override_text_color = Some(self.text);
        visuals.panel_fill = self.panel;
        visuals.window_fill = self.bg;
        visuals.extreme_bg_color = self.code_bg;
        visuals.hyperlink_color = self.link;
        visuals.selection.bg_fill = self.selection;
        visuals.widgets.noninteractive.bg_fill = self.bg;
        visuals.widgets.inactive.bg_fill = self.code_bg;
        visuals.widgets.hovered.bg_fill = self.border;
        visuals.widgets.active.bg_fill = self.selection;
        ctx.set_visuals(visuals);
    }
}

/// 构造 `rect` 内圆角竖向线性渐变的填充 Shape（上端 `top` → 下端 `bottom`）。
/// 用三角扇网格按 y 插值颜色，避免逐条矩形拼接在圆角处露缝；边框由调用方另画。
pub fn rounded_vertical_gradient_shape(
    rect: egui::Rect,
    corner_radius: f32,
    top: Color32,
    bottom: Color32,
) -> egui::Shape {
    if top == bottom {
        return egui::Shape::rect_filled(rect, corner_radius, top);
    }
    let r = corner_radius
        .max(0.0)
        .min(rect.width() * 0.5)
        .min(rect.height() * 0.5);
    let mix = |y: f32| -> Color32 {
        let t = ((y - rect.top()) / rect.height().max(1e-3)).clamp(0.0, 1.0);
        let lerp = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t).round() as u8;
        Color32::from_rgb(
            lerp(top.r(), bottom.r()),
            lerp(top.g(), bottom.g()),
            lerp(top.b(), bottom.b()),
        )
    };
    let mut mesh = egui::epaint::Mesh::default();
    mesh.colored_vertex(rect.center(), mix(rect.center().y));
    let segs = 8usize;
    let push_arc = |mesh: &mut egui::epaint::Mesh, cx: f32, cy: f32, a0: f32, a1: f32| {
        for i in 0..=segs {
            let a = a0 + (a1 - a0) * (i as f32 / segs as f32);
            let p = egui::pos2(cx + r * a.cos(), cy + r * a.sin());
            mesh.colored_vertex(p, mix(p.y));
        }
    };
    use std::f32::consts::{FRAC_PI_2, PI};
    // 顺时针：左上 → 右上 → 右下 → 左下（屏幕坐标 y 向下）。
    push_arc(
        &mut mesh,
        rect.left() + r,
        rect.top() + r,
        PI,
        PI + FRAC_PI_2,
    );
    push_arc(&mut mesh, rect.right() - r, rect.top() + r, -FRAC_PI_2, 0.0);
    push_arc(
        &mut mesh,
        rect.right() - r,
        rect.bottom() - r,
        0.0,
        FRAC_PI_2,
    );
    push_arc(&mut mesh, rect.left() + r, rect.bottom() - r, FRAC_PI_2, PI);
    let n = mesh.vertices.len() as u32;
    for i in 1..n {
        let j = if i + 1 < n { i + 1 } else { 1 };
        mesh.add_triangle(0, i, j);
    }
    egui::Shape::mesh(mesh)
}

/// 在 `rect` 内直接绘制圆角竖向线性渐变。
pub fn paint_rounded_vertical_gradient(
    painter: &egui::Painter,
    rect: egui::Rect,
    corner_radius: f32,
    top: Color32,
    bottom: Color32,
) {
    if rect.width() <= 0.0 || rect.height() <= 0.0 {
        return;
    }
    painter.add(rounded_vertical_gradient_shape(
        rect,
        corner_radius,
        top,
        bottom,
    ));
}

#[cfg(test)]
mod override_tests {
    use super::*;

    fn colors_eq(a: &Theme, b: &Theme) -> bool {
        ThemeColor::ALL.iter().all(|c| c.rgb_of(a) == c.rgb_of(b))
    }

    #[test]
    fn overrides_only_touch_selected_fields() {
        for kind in ThemeKind::ALL {
            let base = Theme::get(kind);
            let mut o = ColorOverrides::default();
            o.set(ThemeColor::Heading, Some([1, 2, 3]));
            o.set(ThemeColor::Bg, Some([10, 20, 30]));
            let themed = Theme::get_with_overrides(kind, &o);
            assert_eq!(themed.heading, Color32::from_rgb(1, 2, 3));
            assert_eq!(themed.bg, Color32::from_rgb(10, 20, 30));
            // 其余颜色必须与默认主题一致。
            let mut base_rest = base.clone();
            base_rest.heading = themed.heading;
            base_rest.bg = themed.bg;
            assert!(
                colors_eq(&themed, &base_rest),
                "未覆盖的颜色不应被改动 ({:?})",
                kind
            );
            // 字号不受影响。
            assert_eq!(themed.body, base.body);
            assert_eq!(themed.mono, base.mono);
        }
    }

    #[test]
    fn clearing_override_restores_default() {
        let mut o = ColorOverrides::default();
        assert!(o.is_empty());
        o.set(ThemeColor::Link, Some([9, 9, 9]));
        assert!(!o.is_empty());
        let changed = Theme::get_with_overrides(ThemeKind::Light, &o);
        assert_eq!(changed.link, Color32::from_rgb(9, 9, 9));
        o.set(ThemeColor::Link, None);
        assert!(o.is_empty());
        let restored = Theme::get_with_overrides(ThemeKind::Light, &o);
        assert_eq!(restored.link, Theme::get(ThemeKind::Light).link);
    }

    /// 行内高亮是用户可调的第 15 项：覆盖只改高亮底色，文字色按底色明暗自适应。
    #[test]
    fn highlight_override_changes_bg_and_adapts_fg() {
        for kind in ThemeKind::ALL {
            let mut o = ColorOverrides::default();
            o.set(ThemeColor::Highlight, Some([20, 40, 90]));
            let themed = Theme::get_with_overrides(kind, &o);
            assert_eq!(themed.highlight_bg(), Color32::from_rgb(20, 40, 90));
            assert_eq!(
                themed.highlight_fg(),
                Color32::from_rgb(250, 250, 250),
                "深底色上必须用近白文字，实际 {:?}",
                themed.highlight_fg()
            );
            // 覆盖项能读回、能被清掉。
            assert_eq!(o.get(ThemeColor::Highlight), Some([20, 40, 90]));
            o.set(ThemeColor::Highlight, None);
            assert_eq!(
                Theme::get_with_overrides(kind, &o).highlight_bg(),
                Theme::get(kind).highlight_bg()
            );
        }
        // 浅底色沿用正文色，不会被强行染白。
        let mut o = ColorOverrides::default();
        o.set(ThemeColor::Highlight, Some([250, 240, 10]));
        let themed = Theme::get_with_overrides(ThemeKind::Light, &o);
        assert_eq!(themed.highlight_fg(), themed.text);
        assert_eq!(
            Theme::get(ThemeKind::Light).highlight_bg(),
            Color32::from_rgb(255, 235, 130)
        );
        assert_eq!(
            Theme::get(ThemeKind::Dark).highlight_bg(),
            Color32::from_rgb(92, 74, 18)
        );
    }

    #[test]
    fn paragraph_defaults_are_compact_and_drive_line_height() {
        let p = default_paragraph_style();
        assert!(
            (p.size - 16.0).abs() < 0.001,
            "正文默认字号应为 16px，实际 {}",
            p.size
        );
        assert!(
            (p.lh - 1.5).abs() < 0.001,
            "正文默认行高应为 1.5，实际 {}",
            p.lh
        );
        assert!(
            (p.spacing - 12.0).abs() < 0.001,
            "正文默认段距应为 12px，实际 {}",
            p.spacing
        );
        let theme = Theme::get(ThemeKind::Light);
        assert!(
            (theme.blank_edit_height() - p.size * p.lh).abs() < 0.01,
            "空行编辑高度应跟随收紧后的段落行高"
        );
    }

    /// 一至六级标题默认中英文都用普惠体，字号按 32 / 24 / 20 / 16 / 14 / 14px，
    /// 段前 24px、段后 16px；H6 默认偏灰。
    #[test]
    fn heading_defaults_use_puhuiti_for_cjk_and_latin() {
        let expected_sizes = [32.0, 24.0, 20.0, 16.0, 14.0, 14.0];
        for (i, st) in default_heading_styles().iter().enumerate() {
            assert_eq!(st.cjk, "阿里巴巴普惠体", "H{} 默认中文字体", i + 1);
            assert_eq!(st.latin, "阿里巴巴普惠体", "H{} 默认英文字体", i + 1);
            assert!(
                (st.size - expected_sizes[i]).abs() < 0.001,
                "H{} 默认字号应为 {}px，实际 {}",
                i + 1,
                expected_sizes[i],
                st.size
            );
            assert!(
                (st.space_before - 24.0).abs() < 0.001,
                "H{} 默认段前距应为 24px",
                i + 1
            );
            assert!(
                (st.space_after - 16.0).abs() < 0.001,
                "H{} 默认段后距应为 16px",
                i + 1
            );
            assert_eq!(
                heading_family_name(&st.cjk, &st.latin, st.bold),
                "markd-hb-ali-ali",
                "H{} 默认字族名",
                i + 1
            );
        }
        for kind in ThemeKind::ALL {
            let theme = Theme::get(kind);
            for level in 1..=5 {
                assert_eq!(
                    theme.heading_text_color(level),
                    theme.heading,
                    "H{level} 应使用主题标题色"
                );
            }
            assert_ne!(
                theme.heading_text_color(6),
                theme.heading,
                "H6 默认应偏灰，与 H1–H5 区分"
            );
        }
    }

    #[test]
    fn defaults_follow_kind() {
        assert_ne!(
            ThemeColor::Heading.default_rgb(ThemeKind::Light),
            ThemeColor::Heading.default_rgb(ThemeKind::Dark)
        );
        assert_eq!(
            ThemeColor::Bg.default_rgb(ThemeKind::Light),
            [255, 255, 255]
        );
    }

    /// 「列表」默认标记大小 100%、跟随网页主题色，并可注入并在越界时收敛到 50–200%。
    #[test]
    fn list_style_defaults_to_theme_colors_and_applies_clamped_scale() {
        let style = default_list_style();
        assert_eq!(style.marker_scale, 100.0);
        assert_eq!(style.marker_color, None);
        for kind in ThemeKind::ALL {
            let theme = Theme::get(kind);
            assert_eq!(theme.list_marker_color, theme.brand_purple());
            assert!(!theme.list_marker_custom);
            assert!((theme.list_marker_scale - 1.0).abs() < 0.001);
        }
        let mut theme = Theme::get(ThemeKind::Light);
        theme.apply_list_style(&ListStyle {
            marker_scale: 999.0,
            marker_color: Some([12, 34, 56]),
        });
        assert_eq!(theme.list_marker_scale, 2.0);
        assert_eq!(theme.list_marker_color, Color32::from_rgb(12, 34, 56));
        assert!(theme.list_marker_custom);
        theme.apply_list_style(&ListStyle {
            marker_scale: 1.0,
            marker_color: None,
        });
        assert_eq!(theme.list_marker_scale, 0.5);
        assert!(!theme.list_marker_custom);
        assert_eq!(theme.list_marker_color, theme.brand_purple());
        assert_eq!(ListStyle::clamp_scale(f32::NAN), 100.0);
    }
}
