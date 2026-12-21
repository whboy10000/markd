//! 架构图数据层：节点用 SlotMap 管理稳定 id，边用 Vec 存 (from, to)。
//!
//! 这里不依赖任何窗口/画布状态，后续写回文档或做撤销时可以直接序列化这一层。

use egui::{Color32, Rect, Vec2, pos2, vec2};
use slotmap::{SlotMap, new_key_type};

new_key_type! {
    /// 架构图节点 id。SlotMap 保证删除节点后旧 id 不会复活指向别的节点。
    pub struct NodeId;
    /// 分组 id。分组里存节点 id 列表，折叠时整组显示成一张卡。
    pub struct GroupId;
    /// 背景框 / 便签 id。
    pub struct FrameId;
}

/// 背景框类型：区域框用于分区，便签用于短注释。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FrameKind {
    #[default]
    Region,
    Sticky,
}

impl FrameKind {
    pub fn token(self) -> &'static str {
        match self {
            Self::Region => "region",
            Self::Sticky => "sticky",
        }
    }

    pub fn from_token(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "region" => Some(Self::Region),
            "sticky" | "note" => Some(Self::Sticky),
            _ => None,
        }
    }
}

/// 可整体移动、可折叠的节点分组。
#[derive(Clone, Debug, PartialEq)]
pub struct ArchGroup {
    pub label: String,
    pub members: Vec<NodeId>,
    pub collapsed: bool,
}

/// 背景框或便签。位置尺寸都是画布世界坐标。
#[derive(Clone, Debug, PartialEq)]
pub struct ArchFrame {
    pub kind: FrameKind,
    pub rect: Rect,
    pub label: String,
}

/// 节点形状：Mermaid 四种基础卡片，加上图形库的基础形状族。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NodeShape {
    #[default]
    Rounded,
    Rect,
    Diamond,
    Ellipse,
    Triangle,
    RightTriangle,
    Pentagon,
    Hexagon,
    Octagon,
    Star,
    Cloud,
    Cylinder,
    Note,
    Text,
    Pyramid,
    Document,
    Dashed,
    Bracket,
    Envelope,
    DocumentMark,
    DocumentGear,
    HexagonLock,
    Class,
    Interface,
    Enum,
    Package,
    Actor,
    Lifeline,
    Participant,
    Message,
    Lane,
    Pool,
    Phase,
    Gate,
}

impl NodeShape {
    pub fn label(self) -> &'static str {
        match self {
            Self::Rounded => "圆角框",
            Self::Rect => "矩形",
            Self::Diamond => "菱形",
            Self::Ellipse => "椭圆",
            Self::Triangle => "三角形",
            Self::RightTriangle => "直角三角形",
            Self::Pentagon => "五边形",
            Self::Hexagon => "六边形",
            Self::Octagon => "八边形",
            Self::Star => "星形",
            Self::Cloud => "云形",
            Self::Cylinder => "柱形",
            Self::Note => "便签",
            Self::Text => "文本",
            Self::Pyramid => "金字塔",
            Self::Document => "文档",
            Self::Dashed => "虚线框",
            Self::Bracket => "括号框",
            Self::Envelope => "消息",
            Self::DocumentMark => "标记文档",
            Self::DocumentGear => "配置文档",
            Self::HexagonLock => "安全节点",
            Self::Class => "类",
            Self::Interface => "接口",
            Self::Enum => "枚举",
            Self::Package => "包",
            Self::Actor => "参与者",
            Self::Lifeline => "生命线",
            Self::Participant => "时序参与者",
            Self::Message => "消息",
            Self::Lane => "泳道",
            Self::Pool => "池",
            Self::Phase => "阶段",
            Self::Gate => "网关",
        }
    }

    pub fn all() -> [Self; 34] {
        [
            Self::Rounded,
            Self::Rect,
            Self::Diamond,
            Self::Ellipse,
            Self::Triangle,
            Self::RightTriangle,
            Self::Pentagon,
            Self::Hexagon,
            Self::Octagon,
            Self::Star,
            Self::Cloud,
            Self::Cylinder,
            Self::Note,
            Self::Text,
            Self::Pyramid,
            Self::Document,
            Self::Dashed,
            Self::Bracket,
            Self::Envelope,
            Self::DocumentMark,
            Self::DocumentGear,
            Self::HexagonLock,
            Self::Class,
            Self::Interface,
            Self::Enum,
            Self::Package,
            Self::Actor,
            Self::Lifeline,
            Self::Participant,
            Self::Message,
            Self::Lane,
            Self::Pool,
            Self::Phase,
            Self::Gate,
        ]
    }

    /// 是否是多边形（绘制与命中都按轮廓点处理）。
    pub fn is_polygon(self) -> bool {
        matches!(
            self,
            Self::Diamond
                | Self::Triangle
                | Self::RightTriangle
                | Self::Pentagon
                | Self::Hexagon
                | Self::Octagon
                | Self::Star
                | Self::Cloud
                | Self::Pyramid
                | Self::HexagonLock
        )
    }
}

// 节点锁定标记位（与 markd-ui 的 ArrangeAction::Lock 共用同一套 bit 定义）。
pub const LOCK_ALL: u32 = 1 << 0;
pub const LOCK_HEIGHT: u32 = 1 << 1;
pub const LOCK_WIDTH: u32 = 1 << 2;
pub const LOCK_ASPECT: u32 = 1 << 3;
pub const LOCK_X: u32 = 1 << 4;
pub const LOCK_Y: u32 = 1 << 5;
pub const LOCK_ROTATION: u32 = 1 << 6;
pub const LOCK_START: u32 = 1 << 7;
pub const LOCK_END: u32 = 1 << 8;
/// 「一键锁定」覆盖的全部锁定项（大小 + 位置）。
pub const LOCK_BASIC_MASK: u32 = LOCK_HEIGHT
    | LOCK_WIDTH
    | LOCK_ASPECT
    | LOCK_X
    | LOCK_Y
    | LOCK_ROTATION
    | LOCK_START
    | LOCK_END;

/// 节点注释的列表样式。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum AnnotationList {
    #[default]
    None,
    Bullet,
    Numbered,
}

impl AnnotationList {
    pub fn token(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Bullet => "bullet",
            Self::Numbered => "number",
        }
    }

    pub fn from_token(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "bullet" | "ul" => Self::Bullet,
            "number" | "numbered" | "ol" => Self::Numbered,
            _ => Self::None,
        }
    }
}

/// 节点注释：挂在节点上的富文本注释块，画布上以右上角铅笔徽标提示。
#[derive(Clone, Debug, PartialEq)]
pub struct ArchAnnotation {
    pub text: String,
    pub font_family: Option<String>,
    pub font_size: Option<f32>,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strikethrough: bool,
    pub color: Option<Color32>,
    pub align: TextAlignH,
    pub list: AnnotationList,
}

impl Default for ArchAnnotation {
    fn default() -> Self {
        Self {
            text: String::new(),
            font_family: None,
            font_size: Some(10.0),
            bold: false,
            italic: false,
            underline: false,
            strikethrough: false,
            color: None,
            align: TextAlignH::Left,
            list: AnnotationList::None,
        }
    }
}

impl Default for TextAlignH {
    fn default() -> Self {
        Self::Left
    }
}

/// 节点级样式覆盖：None 表示跟随全局主题/形状默认样式。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NodeStyleOverride {
    pub fill: Option<Color32>,
    pub stroke: Option<Color32>,
    pub stroke_width: Option<f32>,
    pub corner_radius: Option<f32>,
    pub shadow: Option<Color32>,
    pub shadow_offset: Option<Vec2>,
    pub z_order: Option<i32>,
    pub rotation: Option<f32>,
    pub flip_h: Option<bool>,
    pub flip_v: Option<bool>,
    pub lock_flags: Option<u32>,
    pub font_size: Option<f32>,
    pub font_family: Option<String>,
    pub text_color: Option<Color32>,
    pub highlight: Option<Color32>,
    pub bold: Option<bool>,
    pub italic: Option<bool>,
    pub underline: Option<bool>,
    pub strikethrough: Option<bool>,
    pub superscript: Option<bool>,
    pub subscript: Option<bool>,
    pub text_warp: Option<TextWarp>,
    pub list_style: Option<ListStyle>,
    pub text_direction: Option<TextDirection>,
    pub h_align: Option<TextAlignH>,
    pub v_align: Option<TextAlignV>,
    pub line_height: Option<f32>,
    pub letter_spacing: Option<f32>,
    /// 矢量文本：按字形轮廓描边（空心线框）绘制，而不是实心填充文字。
    pub vector_text: Option<bool>,
}

/// 节点文本的项目符号 / 编号样式。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ListStyle {
    None,
    Bullet,
    CircleBullet,
    SquareBullet,
    DecimalDot,
    DecimalParen,
    DecimalRightParen,
    UpperRomanDot,
    UpperRomanParen,
    UpperRomanRightParen,
    LowerRomanDot,
    LowerRomanParen,
    LowerRomanRightParen,
    UpperLetterDot,
    UpperLetterParen,
    UpperLetterRightParen,
    LowerLetterDot,
    LowerLetterParen,
    LowerLetterRightParen,
}

impl ListStyle {
    pub fn label(self) -> &'static str {
        match self {
            Self::None => "无引用",
            Self::Bullet => "圆点 •",
            Self::CircleBullet => "空心圆 ○",
            Self::SquareBullet => "方块 ■",
            Self::DecimalDot => "1. 2. 3.",
            Self::DecimalParen => "(1) (2) (3)",
            Self::DecimalRightParen => "1) 2) 3)",
            Self::UpperRomanDot => "I. II. III.",
            Self::UpperRomanParen => "(I) (II) (III)",
            Self::UpperRomanRightParen => "I) II) III)",
            Self::LowerRomanDot => "i. ii. iii.",
            Self::LowerRomanParen => "(i) (ii) (iii)",
            Self::LowerRomanRightParen => "i) ii) iii)",
            Self::UpperLetterDot => "A. B. C.",
            Self::UpperLetterParen => "(A) (B) (C)",
            Self::UpperLetterRightParen => "A) B) C)",
            Self::LowerLetterDot => "a. b. c.",
            Self::LowerLetterParen => "(a) (b) (c)",
            Self::LowerLetterRightParen => "a) b) c)",
        }
    }

    pub fn marker(self, index: usize) -> String {
        match self {
            Self::None => String::new(),
            Self::Bullet => "• ".to_string(),
            Self::CircleBullet => "○ ".to_string(),
            Self::SquareBullet => "■ ".to_string(),
            Self::DecimalDot => format!("{index}. "),
            Self::DecimalParen => format!("({index}) "),
            Self::DecimalRightParen => format!("{index}) "),
            Self::UpperRomanDot => format!("{}. ", Self::roman(index, true)),
            Self::UpperRomanParen => format!("({}) ", Self::roman(index, true)),
            Self::UpperRomanRightParen => format!("{}) ", Self::roman(index, true)),
            Self::LowerRomanDot => format!("{}. ", Self::roman(index, false)),
            Self::LowerRomanParen => format!("({}) ", Self::roman(index, false)),
            Self::LowerRomanRightParen => format!("{}) ", Self::roman(index, false)),
            Self::UpperLetterDot => format!("{}. ", Self::letters(index, true)),
            Self::UpperLetterParen => format!("({}) ", Self::letters(index, true)),
            Self::UpperLetterRightParen => format!("{}) ", Self::letters(index, true)),
            Self::LowerLetterDot => format!("{}. ", Self::letters(index, false)),
            Self::LowerLetterParen => format!("({}) ", Self::letters(index, false)),
            Self::LowerLetterRightParen => format!("{}) ", Self::letters(index, false)),
        }
    }

    fn roman(index: usize, upper: bool) -> String {
        let mut value = index.max(1);
        let mut out = String::new();
        for (v, symbol) in [
            (1000, "M"),
            (900, "CM"),
            (500, "D"),
            (400, "CD"),
            (100, "C"),
            (90, "XC"),
            (50, "L"),
            (40, "XL"),
            (10, "X"),
            (9, "IX"),
            (5, "V"),
            (4, "IV"),
            (1, "I"),
        ] {
            while value >= v {
                out.push_str(symbol);
                value -= v;
            }
        }
        if upper { out } else { out.to_lowercase() }
    }

    fn letters(index: usize, upper: bool) -> String {
        let mut n = index.max(1) - 1;
        let mut chars = Vec::new();
        loop {
            chars.push((b'a' + (n % 26) as u8) as char);
            if n < 26 {
                break;
            }
            n = n / 26 - 1;
        }
        chars.reverse();
        let out: String = chars.into_iter().collect();
        if upper { out.to_uppercase() } else { out }
    }

    pub fn all() -> [Self; 19] {
        [
            Self::None,
            Self::Bullet,
            Self::CircleBullet,
            Self::SquareBullet,
            Self::DecimalDot,
            Self::DecimalParen,
            Self::DecimalRightParen,
            Self::UpperRomanDot,
            Self::UpperRomanParen,
            Self::UpperRomanRightParen,
            Self::LowerRomanDot,
            Self::LowerRomanParen,
            Self::LowerRomanRightParen,
            Self::UpperLetterDot,
            Self::UpperLetterParen,
            Self::UpperLetterRightParen,
            Self::LowerLetterDot,
            Self::LowerLetterParen,
            Self::LowerLetterRightParen,
        ]
    }
}

/// 文字沿路径排版的预设形状。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextWarp {
    None,
    ArchUp,
    ArchDown,
    TentUp,
    Line,
    CircleCw,
    CircleCcw,
    CircleTopCw,
    CircleTopCcw,
    ArcUp,
    ArcDown,
    Wave,
    QuarterUpRight,
    QuarterUpLeft,
    QuarterDownRight,
    QuarterDownLeft,
}

impl TextWarp {
    pub fn label(self) -> &'static str {
        match self {
            Self::None => "无路径",
            Self::ArchUp => "上拱形",
            Self::ArchDown => "下拱形",
            Self::TentUp => "山峰形",
            Self::Line => "直线",
            Self::CircleCw => "顺时针圆形",
            Self::CircleCcw => "逆时针圆形",
            Self::CircleTopCw => "顺时针顶弧",
            Self::CircleTopCcw => "逆时针顶弧",
            Self::ArcUp => "浅上弧",
            Self::ArcDown => "浅下弧",
            Self::Wave => "波浪形",
            Self::QuarterUpRight => "右上四分之一弧",
            Self::QuarterUpLeft => "左上四分之一弧",
            Self::QuarterDownRight => "右下四分之一弧",
            Self::QuarterDownLeft => "左下四分之一弧",
        }
    }

    pub fn all() -> [Self; 16] {
        [
            Self::None,
            Self::ArchUp,
            Self::ArchDown,
            Self::TentUp,
            Self::Line,
            Self::CircleCw,
            Self::CircleCcw,
            Self::CircleTopCw,
            Self::CircleTopCcw,
            Self::ArcUp,
            Self::ArcDown,
            Self::Wave,
            Self::QuarterUpRight,
            Self::QuarterUpLeft,
            Self::QuarterDownRight,
            Self::QuarterDownLeft,
        ]
    }
}

/// 节点文本方向。竖向两种方向只决定字符流顺序，不旋转字形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextDirection {
    Horizontal,
    VerticalLtr,
    VerticalRtl,
}

impl TextDirection {
    pub fn label(self) -> &'static str {
        match self {
            Self::Horizontal => "横向文本",
            Self::VerticalLtr => "竖向文本（左→右）",
            Self::VerticalRtl => "竖向文本（右→左）",
        }
    }

    pub fn all() -> [Self; 3] {
        [Self::Horizontal, Self::VerticalLtr, Self::VerticalRtl]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextAlignH {
    Left,
    Center,
    Right,
}

impl TextAlignH {
    pub fn label(self) -> &'static str {
        match self {
            Self::Left => "左对齐",
            Self::Center => "水平居中",
            Self::Right => "右对齐",
        }
    }

    pub fn all() -> [Self; 3] {
        [Self::Left, Self::Center, Self::Right]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextAlignV {
    Top,
    Center,
    Bottom,
}

impl TextAlignV {
    pub fn label(self) -> &'static str {
        match self {
            Self::Top => "顶端对齐",
            Self::Center => "垂直居中",
            Self::Bottom => "底端对齐",
        }
    }

    pub fn all() -> [Self; 3] {
        [Self::Top, Self::Center, Self::Bottom]
    }
}

impl NodeStyleOverride {
    pub fn is_empty(&self) -> bool {
        self.fill.is_none()
            && self.stroke.is_none()
            && self.stroke_width.is_none()
            && self.corner_radius.is_none()
            && self.shadow.is_none()
            && self.shadow_offset.is_none()
            && self.z_order.is_none()
            && self.rotation.is_none()
            && self.flip_h.is_none()
            && self.flip_v.is_none()
            && self.lock_flags.is_none()
            && self.font_size.is_none()
            && self.font_family.is_none()
            && self.text_color.is_none()
            && self.highlight.is_none()
            && self.bold.is_none()
            && self.italic.is_none()
            && self.underline.is_none()
            && self.strikethrough.is_none()
            && self.superscript.is_none()
            && self.subscript.is_none()
            && self.text_warp.is_none()
            && self.list_style.is_none()
            && self.text_direction.is_none()
            && self.h_align.is_none()
            && self.v_align.is_none()
            && self.line_height.is_none()
            && self.letter_spacing.is_none()
            && self.vector_text.is_none()
    }

    pub fn text_style_is_empty(&self) -> bool {
        self.font_size.is_none()
            && self.font_family.is_none()
            && self.text_color.is_none()
            && self.highlight.is_none()
            && self.bold.is_none()
            && self.italic.is_none()
            && self.underline.is_none()
            && self.strikethrough.is_none()
            && self.superscript.is_none()
            && self.subscript.is_none()
            && self.text_warp.is_none()
            && self.list_style.is_none()
            && self.text_direction.is_none()
            && self.h_align.is_none()
            && self.v_align.is_none()
            && self.line_height.is_none()
            && self.letter_spacing.is_none()
    }

    pub fn clear_text_style(&mut self) {
        self.font_size = None;
        self.font_family = None;
        self.text_color = None;
        self.highlight = None;
        self.bold = None;
        self.italic = None;
        self.underline = None;
        self.strikethrough = None;
        self.superscript = None;
        self.subscript = None;
        self.text_warp = None;
        self.list_style = None;
        self.text_direction = None;
        self.h_align = None;
        self.v_align = None;
        self.line_height = None;
        self.letter_spacing = None;
    }
}

/// 图片数据：图片来源。两种：
/// - 本地图片（异步转 SVG 后内嵌）：`data:image/svg+xml;base64,...` / `data:image/webp;base64,...`
/// - 网络图片（本地文件上传到图床后的 URL）：`https://cdn.example.com/a.png`
/// 挂在 ArchNode 上，图片下方文字复用 node.text。
#[derive(Clone, Debug, PartialEq)]
pub struct ArchImage {
    pub url: String,
}

impl ArchImage {
    pub fn new(url: impl Into<String>) -> Self {
        Self { url: url.into() }
    }

    /// 是否是可加载的网络图片地址（图床 URL）。
    pub fn is_remote_url(&self) -> bool {
        self.url.starts_with("http://") || self.url.starts_with("https://")
    }

    /// 是否是内嵌的 data URI（本地转 SVG/WebP）。
    pub fn is_data_uri(&self) -> bool {
        self.url.starts_with("data:image/")
    }
}

/// 表格数据：行列数与逐格文字（行优先，长度恒为 rows*cols）。
/// 挂在 ArchNode 上，让表格复用节点的拖拽/缩放/选中/删除机制。
#[derive(Clone, Debug, PartialEq)]
pub struct ArchTable {
    pub rows: usize,
    pub cols: usize,
    pub cells: Vec<String>,
}

impl ArchTable {
    pub fn new(rows: usize, cols: usize) -> Self {
        let rows = rows.clamp(1, 40);
        let cols = cols.clamp(1, 40);
        Self {
            rows,
            cols,
            cells: vec![String::new(); rows * cols],
        }
    }

    /// 读某格文字；越界返回空串，避免绘制/编辑时越界 panic。
    pub fn cell(&self, row: usize, col: usize) -> &str {
        if row < self.rows && col < self.cols {
            self.cells
                .get(row * self.cols + col)
                .map(String::as_str)
                .unwrap_or("")
        } else {
            ""
        }
    }

    pub fn set_cell(&mut self, row: usize, col: usize, text: String) {
        if row < self.rows
            && col < self.cols
            && let Some(slot) = self.cells.get_mut(row * self.cols + col)
        {
            *slot = text;
        }
    }
}

/// 规范化外部链接：去掉首尾空白；没有写协议头的（如 `example.com/page`）
/// 自动补 `https://`，这样用户只敲域名也能直接跳转。
pub fn normalize_link_url(raw: &str) -> String {
    let text = raw.trim();
    if text.is_empty() {
        return String::new();
    }
    let lower = text.to_ascii_lowercase();
    if lower.starts_with("http://")
        || lower.starts_with("https://")
        || lower.starts_with("mailto:")
        || lower.contains("://")
    {
        text.to_string()
    } else {
        format!("https://{text}")
    }
}

/// 一个架构图节点。位置是节点左上角，坐标是画布世界坐标（会经过缩放/平移）。
#[derive(Clone, Debug, PartialEq)]
pub struct ArchNode {
    pub pos: Vec2,
    pub size: Vec2,
    pub shape: NodeShape,
    pub text: String,
    /// 样式面板写入的覆盖值；不写就走形状默认色。
    pub style: NodeStyleOverride,
    /// 代码块节点：画布内直接编辑，带语言条与行号/换行设置。
    pub is_code_block: bool,
    pub code_language: String,
    pub code_show_line_numbers: bool,
    pub code_word_wrap: bool,
    /// 文本节点尺寸策略：true=根据文字自动调整文本框大小，false=固定尺寸不自动调整。
    /// 仅影响普通文本节点的编辑提交与换行绘制；代码块走 code_word_wrap。
    pub text_auto_size: bool,
    /// 文本节点自动换行：true=按文本框宽度折行，false=不换行（可横向溢出）。
    pub text_wrap: bool,
    /// 基本图形形状：Some 时按参数化 glyph 绘制，None 时走 shape 默认绘制。
    pub glyph: Option<crate::ShapeGlyph>,
    /// BPMN 图标名（对应 markd-ui-icons 图集里的名字）。
    /// Some 时在节点框内叠加预光栅化的图标；mermaid 导出时退化为普通带 label 节点。
    pub bpmn: Option<String>,
    /// 数据可视化图表名（对应 markd-ui-icons::dataviz 里的 token）。
    /// Some 时在节点内绘制多色图表 SVG；mermaid 导出退化为普通节点。
    pub dataviz: Option<String>,
    /// 表格数据：Some 时节点按表格网格绘制，双击单元格进入编辑。
    pub table: Option<ArchTable>,
    /// 图片数据：Some 时节点按图片绘制（内嵌 Base64，单文件分发）。
    pub image: Option<ArchImage>,
    /// 外部链接地址：Some 时节点按超链接绘制，单击会交给系统浏览器打开。
    pub link: Option<String>,
    /// 原生图表数据：Some 时节点按图表绘制，双击打开图表编辑弹窗。
    pub chart: Option<crate::ArchChart>,
    /// 原生矢量地图：Some 时节点按地图轮廓绘制，双击可重新选择地图。
    pub map: Option<crate::ArchMap>,
    /// LaTeX 公式源码：Some 时节点按原生公式渲染，双击打开公式编辑弹窗。
    pub formula: Option<String>,
    /// 节点评论：Some 时在节点右上角显示评论气泡徽标。
    pub comment: Option<String>,
    /// 节点注释：Some 时在节点右上角显示铅笔注释徽标。
    pub annotation: Option<ArchAnnotation>,
}

impl ArchNode {
    pub fn new(pos: Vec2, text: impl Into<String>, shape: NodeShape) -> Self {
        Self {
            pos,
            size: Vec2::new(168.0, 64.0),
            shape,
            text: text.into(),
            style: NodeStyleOverride::default(),
            is_code_block: false,
            code_language: "Plain Text".to_string(),
            code_show_line_numbers: false,
            code_word_wrap: false,
            text_auto_size: true,
            text_wrap: true,
            glyph: None,
            bpmn: None,
            dataviz: None,
            table: None,
            image: None,
            link: None,
            chart: None,
            map: None,
            formula: None,
            comment: None,
            annotation: None,
        }
    }

    pub fn rect(&self) -> Rect {
        Rect::from_min_size(pos2(self.pos.x, self.pos.y), self.size)
    }

    pub fn center(&self) -> Vec2 {
        self.pos + self.size * 0.5
    }

    /// 公式源码：优先取 `formula` 字段；兼容旧文档里直接写成 `$$...$$` 的文本节点。
    pub fn formula_source(&self) -> Option<&str> {
        if let Some(source) = self.formula.as_deref() {
            let trimmed = source.trim();
            if !trimmed.is_empty() {
                return Some(trimmed);
            }
        }
        let trimmed = self.text.trim();
        if trimmed.len() > 4 && trimmed.starts_with("$$") && trimmed.ends_with("$$") {
            let inner = trimmed[2..trimmed.len() - 2].trim();
            if !inner.is_empty() {
                return Some(inner);
            }
        }
        None
    }

    pub fn is_formula(&self) -> bool {
        self.formula_source().is_some()
    }

    /// 写入公式源码并按公式尺寸居中调整节点大小。
    pub fn set_formula(&mut self, source: &str) {
        let source = crate::clean_latex_source(source);
        let font_size = self.style.font_size.unwrap_or(crate::FORMULA_FONT_SIZE);
        let (w, h) = crate::formula_node_size(&source, font_size);
        let center = self.center();
        self.size = vec2(w, h);
        self.pos = center - self.size * 0.5;
        self.formula = Some(source);
        self.text.clear();
    }

    /// 根据当前文字把文本框调整到贴合内容的尺寸（"根据文字自动调整文本框大小"）。
    /// `base_font` 是主题默认字号；节点可用 style.font_size 覆盖。
    /// 返回调整后的尺寸，便于测试与调用方判断。
    pub fn fit_size_to_text(&mut self, base_font: f32) -> Vec2 {
        let font = self.style.font_size.unwrap_or(base_font).clamp(8.0, 72.0);
        let cols = self
            .text
            .lines()
            .map(|line| line.chars().count())
            .max()
            .unwrap_or(1)
            .max(1) as f32;
        let rows = self.text.lines().count().max(1) as f32;
        self.size = egui::vec2(
            (cols * font * 0.95 + 24.0).clamp(60.0, 480.0),
            (rows * font * 1.5 + 16.0).clamp(32.0, 320.0),
        );
        self.size
    }

    /// 命中检测按真实形状算：菱形/椭圆不会让四个角也能点中。
    pub fn contains(&self, world: Vec2) -> bool {
        // 旋转节点：先把查询点逆旋转回节点的未旋转坐标系，再做形状命中，
        // 使点击命中与画布上旋转后的外观一致。
        let world = if let Some(rot) = self.style.rotation {
            if rot.abs() > 1e-6 {
                let c = self.center();
                let r = egui::emath::Rot2::from_angle(-rot);
                c + r * (world - c)
            } else {
                world
            }
        } else {
            world
        };
        let half = self.size * 0.5;
        if half.x <= 0.0 || half.y <= 0.0 {
            return false;
        }
        let dx = (world.x - self.center().x).abs();
        let dy = (world.y - self.center().y).abs();
        if let Some(glyph) = self.glyph {
            if crate::glyph_is_polygon(glyph) {
                let pts = crate::glyph_polygon(glyph, self.rect());
                if !pts.is_empty() {
                    return crate::point_in_polygon(pos2(world.x, world.y), &pts);
                }
            }
            if matches!(
                glyph,
                crate::ShapeGlyph::Ellipse { .. }
                    | crate::ShapeGlyph::Flower { .. }
                    | crate::ShapeGlyph::ErAttribute
                    | crate::ShapeGlyph::ErMultiValuedAttr
                    | crate::ShapeGlyph::ErDerivedAttr
                    | crate::ShapeGlyph::ErCompositeAttr
            ) {
                return (dx / half.x).powi(2) + (dy / half.y).powi(2) <= 1.0;
            }
            return dx <= half.x && dy <= half.y;
        }
        match self.shape {
            NodeShape::Rect
            | NodeShape::Rounded
            | NodeShape::Cylinder
            | NodeShape::Note
            | NodeShape::Text
            | NodeShape::Document
            | NodeShape::Dashed
            | NodeShape::Bracket
            | NodeShape::Envelope
            | NodeShape::DocumentMark
            | NodeShape::DocumentGear
            | NodeShape::Class
            | NodeShape::Interface
            | NodeShape::Enum
            | NodeShape::Package
            | NodeShape::Actor
            | NodeShape::Lifeline
            | NodeShape::Participant
            | NodeShape::Message
            | NodeShape::Lane
            | NodeShape::Pool
            | NodeShape::Phase
            | NodeShape::Gate => dx <= half.x && dy <= half.y,
            NodeShape::Ellipse => (dx / half.x).powi(2) + (dy / half.y).powi(2) <= 1.0,
            shape if shape.is_polygon() => crate::point_in_polygon(
                pos2(world.x, world.y),
                &crate::shape_polygon(shape, self.rect()),
            ),
            _ => false,
        }
    }
}

/// 连线走线方式。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EdgeStyle {
    /// 二次贝塞尔曲线（默认）。
    #[default]
    Bezier,
    Straight,
    /// 正交折线：只走水平/垂直段。
    Orthogonal,
}

impl EdgeStyle {
    pub fn label(self) -> &'static str {
        match self {
            Self::Bezier => "贝塞尔",
            Self::Straight => "直线",
            Self::Orthogonal => "正交折线",
        }
    }

    pub fn all() -> [Self; 3] {
        [Self::Bezier, Self::Straight, Self::Orthogonal]
    }

    pub fn from_token(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "bezier" | "curve" => Some(Self::Bezier),
            "straight" | "line" => Some(Self::Straight),
            "ortho" | "orthogonal" => Some(Self::Orthogonal),
            _ => None,
        }
    }

    pub fn token(self) -> &'static str {
        match self {
            Self::Bezier => "bezier",
            Self::Straight => "straight",
            Self::Orthogonal => "ortho",
        }
    }
}

/// 箭头朝向。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ArrowEnd {
    None,
    #[default]
    End,
    Start,
    Both,
}

impl ArrowEnd {
    pub fn label(self) -> &'static str {
        match self {
            Self::None => "无箭头",
            Self::End => "终点箭头",
            Self::Start => "起点箭头",
            Self::Both => "双向箭头",
        }
    }

    pub fn all() -> [Self; 4] {
        [Self::End, Self::Start, Self::Both, Self::None]
    }

    pub fn token(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::End => "end",
            Self::Start => "start",
            Self::Both => "both",
        }
    }

    pub fn from_token(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "none" => Some(Self::None),
            "end" => Some(Self::End),
            "start" => Some(Self::Start),
            "both" => Some(Self::Both),
            _ => None,
        }
    }
}

/// 多选对齐方式。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AlignMode {
    Left,
    CenterX,
    Right,
    Top,
    CenterY,
    Bottom,
}

/// 多选等距分布方式（始终沿一条轴计算，首尾节点保持不动）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DistributeMode {
    /// 对象之间的间隙相等。
    Gap,
    /// 起始边（水平方向为左边、垂直方向为上边）等距。
    Start,
    /// 中心线等距。
    Center,
    /// 结束边（水平方向为右边、垂直方向为下边）等距。
    End,
}

/// 一条有向边。from/to 都是 SlotMap key；节点删除时相关边会被清掉。
///
/// `waypoints` 是用户中途加的拐点（画布世界坐标），样式与标签也直接挂在边上，
/// 这样复制/撤销/写回文档都只处理一份数据。
/// 两条连线交叉时，由哪一条线做跳线（在交点处绕开另一条线）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum JumpLogic {
    /// 不跳线：两条线直接交叉。
    None,
    /// 只有水平走向的线做跳线。
    Horizontal,
    /// 只有垂直走向的线做跳线。
    Vertical,
    /// 后添加的线绕开先添加的线。
    Later,
    /// 先添加的线绕开后添加的线（默认）。
    Earlier,
}

impl Default for JumpLogic {
    fn default() -> Self {
        Self::Earlier
    }
}

impl JumpLogic {
    pub const ALL: [JumpLogic; 5] = [
        JumpLogic::None,
        JumpLogic::Horizontal,
        JumpLogic::Vertical,
        JumpLogic::Later,
        JumpLogic::Earlier,
    ];

    pub fn label(self) -> &'static str {
        match self {
            JumpLogic::None => "无",
            JumpLogic::Horizontal => "显示在水平线条上",
            JumpLogic::Vertical => "显示在垂直线条上",
            JumpLogic::Later => "显示在后添加的线条上",
            JumpLogic::Earlier => "显示在先添加的线条上",
        }
    }

    pub fn token(self) -> &'static str {
        match self {
            JumpLogic::None => "none",
            JumpLogic::Horizontal => "horizontal",
            JumpLogic::Vertical => "vertical",
            JumpLogic::Later => "later",
            JumpLogic::Earlier => "earlier",
        }
    }

    pub fn from_token(token: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|v| v.token() == token)
    }
}

/// 跳线在交点处的画法。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum JumpStyle {
    /// 圆弧跨过交点（默认）。
    Arc,
    /// 在交点处留一小段间隙。
    Gap,
    /// 方形绕过交点。
    Square,
    /// 两条线都在交点处断开（两面）。
    TwoSide,
    /// 两条线都断开，并在交点加一个小圆环（三面）。
    ThreeSide,
    /// 交点处画一个实心黑点。
    Dot,
}

impl Default for JumpStyle {
    fn default() -> Self {
        Self::Gap
    }
}

impl JumpStyle {
    pub const ALL: [JumpStyle; 6] = [
        JumpStyle::Arc,
        JumpStyle::Gap,
        JumpStyle::Square,
        JumpStyle::TwoSide,
        JumpStyle::ThreeSide,
        JumpStyle::Dot,
    ];

    pub fn label(self) -> &'static str {
        match self {
            JumpStyle::Arc => "弧线",
            JumpStyle::Gap => "间隙",
            JumpStyle::Square => "正方形",
            JumpStyle::TwoSide => "两面",
            JumpStyle::ThreeSide => "三面",
            JumpStyle::Dot => "黑点",
        }
    }

    pub fn token(self) -> &'static str {
        match self {
            JumpStyle::Arc => "arc",
            JumpStyle::Gap => "gap",
            JumpStyle::Square => "square",
            JumpStyle::TwoSide => "twoside",
            JumpStyle::ThreeSide => "threeside",
            JumpStyle::Dot => "dot",
        }
    }

    pub fn from_token(token: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|v| v.token() == token)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ArchEdge {
    pub from: NodeId,
    pub to: NodeId,
    pub style: EdgeStyle,
    pub arrow: ArrowEnd,
    pub label: String,
    pub waypoints: Vec<Vec2>,
    /// 自动绕开路径上的其它节点；老文档默认视为开启。
    pub avoid_obstacles: bool,
}

impl ArchEdge {
    pub fn new(from: NodeId, to: NodeId) -> Self {
        Self {
            from,
            to,
            style: EdgeStyle::Bezier,
            arrow: ArrowEnd::End,
            label: String::new(),
            waypoints: Vec::new(),
            avoid_obstacles: true,
        }
    }
}

/// 平滑 S 形曲线：曲线连接线工具下鼠标一拉即成（起点→上凸→下凹→终点，末端带箭头）。
/// 用三次贝塞尔表示：`p0` 起点、`p1`/`p2` 两个控制点、`p3` 终点，均为世界坐标。
#[derive(Clone, Debug, PartialEq)]
pub struct ArchCurve {
    pub p0: Vec2,
    pub p1: Vec2,
    pub p2: Vec2,
    pub p3: Vec2,
    /// 曲线上附着的文字（双击曲线编辑），绘制在曲线中点上方。
    pub text: String,
}

impl ArchCurve {
    /// 按起终点生成 S 形控制点。方向随起终点走向自适应：
    /// 横向为主时控制点上下错开形成 S；竖向为主时左右错开。
    pub fn from_drag(start: Vec2, end: Vec2) -> Self {
        let dx = end.x - start.x;
        let dy = end.y - start.y;
        let span = dx.abs().max(dy.abs()).max(20.0);
        let bend = (span * 0.35).clamp(24.0, 160.0);
        let (p1, p2) = if dx.abs() >= dy.abs() {
            // 横向：S 形沿 y 方向起伏。
            (
                vec2(start.x + dx * 0.33, start.y - bend),
                vec2(start.x + dx * 0.67, end.y + bend),
            )
        } else {
            // 竖向：S 形沿 x 方向起伏。
            (
                vec2(start.x - bend, start.y + dy * 0.33),
                vec2(end.x + bend, start.y + dy * 0.67),
            )
        };
        Self {
            p0: start,
            p1,
            p2,
            p3: end,
            text: String::new(),
        }
    }

    /// 按参数 t 采样三次贝塞尔上的点。
    pub fn at(&self, t: f32) -> Vec2 {
        let u = 1.0 - t;
        let a = u * u * u;
        let b = 3.0 * u * u * t;
        let c = 3.0 * u * t * t;
        let d = t * t * t;
        self.p0 * a + self.p1 * b + self.p2 * c + self.p3 * d
    }

    /// 采样成折线，供绘制与命中检测共用。
    pub fn sample(&self, steps: usize) -> Vec<Vec2> {
        (0..=steps)
            .map(|i| self.at(i as f32 / steps as f32))
            .collect()
    }
}

/// 无箭头直线：形状工具"线条工具"下鼠标一拉即成，两端可拖动、双击编辑文字。
#[derive(Clone, Debug, PartialEq)]
pub struct ArchLine {
    pub start: Vec2,
    pub end: Vec2,
    pub text: String,
}

impl ArchLine {
    pub fn new(start: Vec2, end: Vec2) -> Self {
        Self {
            start,
            end,
            text: String::new(),
        }
    }

    /// 采样成折线（只有首末两点），供绘制与命中共用。
    pub fn sample(&self) -> Vec<Vec2> {
        vec![self.start, self.end]
    }

    pub fn midpoint(&self) -> Vec2 {
        (self.start + self.end) * 0.5
    }
}

/// 拱形贝塞尔曲线：形状工具"贝塞尔曲线工具"下鼠标一拉即成（单峰拱形，末端带箭头）。
/// 与 ArchCurve 的 S 形不同：两个控制点都在起终点连线的同一侧，形成单峰。
#[derive(Clone, Debug, PartialEq)]
pub struct ArchBezier {
    pub p0: Vec2,
    pub p1: Vec2,
    pub p2: Vec2,
    pub p3: Vec2,
    pub text: String,
}

impl ArchBezier {
    /// 按起终点生成拱形控制点：控制点在起终点连线的上方（屏幕 y 减小方向）。
    pub fn from_drag(start: Vec2, end: Vec2) -> Self {
        let dx = end.x - start.x;
        let dy = end.y - start.y;
        let span = dx.abs().max(dy.abs()).max(20.0);
        let rise = (span * 0.42).clamp(24.0, 180.0);
        let (p1, p2) = if dx.abs() >= dy.abs() {
            // 横向：控制点上移形成拱形。
            (
                vec2(start.x + dx * 0.3, start.y - rise),
                vec2(start.x + dx * 0.7, end.y - rise),
            )
        } else {
            // 竖向：控制点右移形成拱形。
            (
                vec2(start.x + rise, start.y + dy * 0.3),
                vec2(end.x + rise, start.y + dy * 0.7),
            )
        };
        Self {
            p0: start,
            p1,
            p2,
            p3: end,
            text: String::new(),
        }
    }

    /// 按参数 t 采样三次贝塞尔上的点。
    pub fn at(&self, t: f32) -> Vec2 {
        let u = 1.0 - t;
        let a = u * u * u;
        let b = 3.0 * u * u * t;
        let c = 3.0 * u * t * t;
        let d = t * t * t;
        self.p0 * a + self.p1 * b + self.p2 * c + self.p3 * d
    }

    pub fn sample(&self, steps: usize) -> Vec<Vec2> {
        (0..=steps)
            .map(|i| self.at(i as f32 / steps as f32))
            .collect()
    }
}

/// 手绘草图：自由连接线工具下按指针轨迹逐点记录，不吸附节点、不纠正方向。
#[derive(Clone, Debug, PartialEq, Default)]
pub struct ArchSketch {
    /// 世界坐标下的轨迹点，按绘制顺序排列。
    pub points: Vec<Vec2>,
    /// 手绘线上附着的文字（双击编辑），绘制在轨迹中点上方。
    pub text: String,
}

impl ArchSketch {
    pub fn new() -> Self {
        Self {
            points: Vec::new(),
            text: String::new(),
        }
    }

    /// 轨迹中点（按点序列的累计长度取中点），用于文字定位。
    pub fn midpoint(&self) -> Vec2 {
        if self.points.is_empty() {
            return Vec2::ZERO;
        }
        if self.points.len() == 1 {
            return self.points[0];
        }
        let total: f32 = self.points.windows(2).map(|w| (w[1] - w[0]).length()).sum();
        let mut acc = 0.0;
        for w in self.points.windows(2) {
            let seg = (w[1] - w[0]).length();
            if acc + seg >= total * 0.5 {
                let t = if seg > 0.0 {
                    (total * 0.5 - acc) / seg
                } else {
                    0.0
                };
                return w[0] + (w[1] - w[0]) * t;
            }
            acc += seg;
        }
        *self.points.last().unwrap()
    }
}

/// 画布上自由绘制的箭头：不依附节点，起终点可拉伸，中点可折成正交路径。
#[derive(Clone, Debug, PartialEq)]
pub struct ArchFreeArrow {
    pub start: Vec2,
    pub end: Vec2,
    /// Some(y) 表示横向箭头的折线所在水平线；None 表示直线。
    pub bend_y: Option<f32>,
    /// Some(x) 表示竖向箭头的折线所在竖直线；None 表示直线。
    /// 与 bend_y 对称：箭头按 |dx|>=|dy| 判定走向，只启用对应的一个。
    pub bend_x: Option<f32>,
    /// 折线两侧的退让距离（横向用 x 方向、竖向用 y 方向）。
    pub inset: f32,
    /// 箭头上附着的文字（双击编辑），绘制在箭头中点上方。
    pub text: String,
}

impl ArchFreeArrow {
    pub fn new(start: Vec2, end: Vec2) -> Self {
        Self {
            start,
            end,
            bend_y: None,
            bend_x: None,
            inset: 36.0,
            text: String::new(),
        }
    }

    /// 箭头走向：横向(|dx|>=|dy|) 用 bend_y 折叠，竖向用 bend_x 折叠。
    /// 与 geometry::edge_sides 的判定口径一致。
    pub fn is_horizontal(&self) -> bool {
        let dx = (self.end.x - self.start.x).abs();
        let dy = (self.end.y - self.start.y).abs();
        dx >= dy
    }

    /// start→end 直线在「折线中段中点」x 处的 y。
    /// 拖动菱形控制点时用它作为「吸附成直线」的参照高度。
    pub fn straight_y_at_bend(&self) -> f32 {
        let dx = self.end.x - self.start.x;
        if dx.abs() < 1e-3 {
            // 竖直箭头：起终点 y 的中点作为直线参照。
            return (self.start.y + self.end.y) * 0.5;
        }
        let span = dx.abs();
        let inset = self.inset.clamp(8.0, (span * 0.45).max(8.0));
        let left_x = self.start.x + inset;
        let right_x = self.end.x - inset;
        let bend_x = (left_x + right_x) * 0.5;
        let t = ((bend_x - self.start.x) / dx).clamp(0.0, 1.0);
        self.start.y + (self.end.y - self.start.y) * t
    }

    /// 拖动起/终点时，若移动端的 y 与参照端接近（未偏离水平线太远），吸附成水平对齐。
    /// 返回吸附后的 y；偏离大则原样返回，允许拖成斜线。
    pub fn snap_horizontal_y(moving: f32, reference: f32, snap_dist: f32) -> f32 {
        if (moving - reference).abs() <= snap_dist {
            reference
        } else {
            moving
        }
    }

    /// 拖动起/终点时，若移动端的 x 与参照端接近（未偏离竖直线太远），吸附成竖直对齐。
    pub fn snap_vertical_x(moving: f32, reference: f32, snap_dist: f32) -> f32 {
        if (moving - reference).abs() <= snap_dist {
            reference
        } else {
            moving
        }
    }

    /// 端点拖动吸附 + 对齐参考线，一次算出两样东西，避免交互层拆两处口径。
    /// `moving` 是未吸附的候选端点，`reference` 是另一端（吸附目标所在的线），
    /// `horizontal` 为箭头走向，`snap_dist` 是世界坐标容差，`pad` 是参考线沿主轴两端的延伸。
    /// 返回 (吸附后端点, 命中时的一条参考线；未命中为 None)。
    pub fn snap_endpoint_with_guide(
        moving: Vec2,
        reference: Vec2,
        horizontal: bool,
        snap_dist: f32,
        pad: f32,
    ) -> (Vec2, Option<crate::AlignGuide>) {
        if horizontal {
            let y = Self::snap_horizontal_y(moving.y, reference.y, snap_dist);
            let guide = (y == reference.y).then(|| crate::AlignGuide {
                vertical: false,
                value: reference.y,
                from: moving.x.min(reference.x) - pad,
                to: moving.x.max(reference.x) + pad,
            });
            (vec2(moving.x, y), guide)
        } else {
            let x = Self::snap_vertical_x(moving.x, reference.x, snap_dist);
            let guide = (x == reference.x).then(|| crate::AlignGuide {
                vertical: true,
                value: reference.x,
                from: moving.y.min(reference.y) - pad,
                to: moving.y.max(reference.y) + pad,
            });
            (vec2(x, moving.y), guide)
        }
    }

    /// start→end 直线在「折线中段中点」y 处的 x（竖向箭头吸附参照）。
    pub fn straight_x_at_bend(&self) -> f32 {
        let dy = self.end.y - self.start.y;
        if dy.abs() < 1e-3 {
            return (self.start.x + self.end.x) * 0.5;
        }
        let span = dy.abs();
        let inset = self.inset.clamp(8.0, (span * 0.45).max(8.0));
        let top_y = self.start.y + inset;
        let bot_y = self.end.y - inset;
        let bend_y = (top_y + bot_y) * 0.5;
        let t = ((bend_y - self.start.y) / dy).clamp(0.0, 1.0);
        self.start.x + (self.end.x - self.start.x) * t
    }

    /// 拖动菱形控制点后的 bend_y：距直线参照小于 snap_dist 时吸附为 None（真直线），
    /// 否则保持折线。这样既能拖成折线，也能贴回一条直线，不会无限缩小却永远不构成直线。
    pub fn bent_y_from_drag(&self, proposed: f32, snap_dist: f32) -> Option<f32> {
        if (proposed - self.straight_y_at_bend()).abs() <= snap_dist {
            None
        } else {
            Some(proposed)
        }
    }

    /// 竖向箭头：拖动菱形后的 bend_x，距直线参照小于 snap_dist 吸附为 None。
    pub fn bent_x_from_drag(&self, proposed: f32, snap_dist: f32) -> Option<f32> {
        if (proposed - self.straight_x_at_bend()).abs() <= snap_dist {
            None
        } else {
            Some(proposed)
        }
    }

    /// 箭头实际经过的折线点；直线时只有起终点。
    pub fn points(&self) -> Vec<Vec2> {
        if self.is_horizontal() {
            let Some(bend_y) = self.bend_y else {
                return vec![self.start, self.end];
            };
            let span = (self.end.x - self.start.x).abs();
            let inset = self.inset.clamp(8.0, (span * 0.45).max(8.0));
            let left_x = self.start.x + inset;
            let right_x = self.end.x - inset;
            if right_x <= left_x {
                return vec![
                    self.start,
                    vec2((self.start.x + self.end.x) * 0.5, bend_y),
                    self.end,
                ];
            }
            vec![
                self.start,
                vec2(left_x, self.start.y),
                vec2(left_x, bend_y),
                vec2(right_x, bend_y),
                vec2(right_x, self.end.y),
                self.end,
            ]
        } else {
            let Some(bend_x) = self.bend_x else {
                return vec![self.start, self.end];
            };
            let span = (self.end.y - self.start.y).abs();
            let inset = self.inset.clamp(8.0, (span * 0.45).max(8.0));
            let top_y = self.start.y + inset;
            let bot_y = self.end.y - inset;
            if bot_y <= top_y {
                return vec![
                    self.start,
                    vec2(bend_x, (self.start.y + self.end.y) * 0.5),
                    self.end,
                ];
            }
            vec![
                self.start,
                vec2(self.start.x, top_y),
                vec2(bend_x, top_y),
                vec2(bend_x, bot_y),
                vec2(self.end.x, bot_y),
                self.end,
            ]
        }
    }
}

/// 自动布局方式。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LayoutMode {
    Tree,
    Force,
}

/// 层级调整动作：置顶/置底/上移一层/下移一层。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ZOrderMove {
    Front,
    Back,
    Forward,
    Backward,
}

/// 架构图文档模型。只放数据，不放选中、拖拽、视口等交互状态。
#[derive(Clone, Debug)]
pub struct ArchitectureGraph {
    nodes: SlotMap<NodeId, ArchNode>,
    edges: Vec<ArchEdge>,
    groups: SlotMap<GroupId, ArchGroup>,
    frames: SlotMap<FrameId, ArchFrame>,
    free_arrows: Vec<ArchFreeArrow>,
    sketches: Vec<ArchSketch>,
    curves: Vec<ArchCurve>,
    lines: Vec<ArchLine>,
    beziers: Vec<ArchBezier>,
    /// 选中的内置主题 id；None 表示跟随应用主题。
    theme: Option<String>,
    jump_logic: JumpLogic,
    jump_style: JumpStyle,
}

impl Default for ArchitectureGraph {
    fn default() -> Self {
        Self {
            nodes: SlotMap::default(),
            edges: Vec::new(),
            groups: SlotMap::default(),
            frames: SlotMap::default(),
            free_arrows: Vec::new(),
            sketches: Vec::new(),
            curves: Vec::new(),
            lines: Vec::new(),
            beziers: Vec::new(),
            theme: None,
            jump_logic: JumpLogic::default(),
            jump_style: JumpStyle::default(),
        }
    }
}

impl ArchitectureGraph {
    pub fn new() -> Self {
        Self::default()
    }

    /// 按选中的节点/连线构造只含所选内容的子图，供「导出所选图形」使用。
    pub fn selection_subgraph(
        &self,
        nodes: &[NodeId],
        edge: Option<&ArchEdge>,
    ) -> ArchitectureGraph {
        let mut keep: std::collections::HashSet<NodeId> = nodes
            .iter()
            .copied()
            .filter(|id| self.node(*id).is_some())
            .collect();
        if let Some(e) = edge
            && self.node(e.from).is_some()
            && self.node(e.to).is_some()
        {
            keep.insert(e.from);
            keep.insert(e.to);
        }
        if keep.is_empty() {
            return ArchitectureGraph::new();
        }
        let mut sub = self.clone();
        let drop_ids: Vec<NodeId> = sub
            .nodes()
            .map(|(id, _)| id)
            .filter(|id| !keep.contains(id))
            .collect();
        for id in drop_ids {
            sub.remove_node(id);
        }
        // 分组只保留仍包含所选节点的，装饰性图元（背景框/手绘/自由线等）不带入选区导出。
        let bad_groups: Vec<GroupId> = sub
            .groups()
            .filter(|(_, g)| !g.members.iter().any(|m| keep.contains(m)))
            .map(|(id, _)| id)
            .collect();
        for id in bad_groups {
            sub.groups.remove(id);
        }
        sub.frames = Default::default();
        sub.free_arrows.clear();
        sub.sketches.clear();
        sub.curves.clear();
        sub.lines.clear();
        sub.beziers.clear();
        if let Some(e) = edge
            && keep.contains(&e.from)
            && keep.contains(&e.to)
        {
            if !sub.edges.iter().any(|x| x.from == e.from && x.to == e.to) {
                sub.connect(e.from, e.to);
            }
            if let Some(me) = sub
                .edges
                .iter_mut()
                .find(|x| x.from == e.from && x.to == e.to)
            {
                *me = e.clone();
            }
        }
        sub
    }

    /// 跳线逻辑（哪一条线在交点处绕开）。
    pub fn jump_logic(&self) -> JumpLogic {
        self.jump_logic
    }

    pub fn set_jump_logic(&mut self, logic: JumpLogic) {
        self.jump_logic = logic;
    }

    /// 跳线在交点处的画法。
    pub fn jump_style(&self) -> JumpStyle {
        self.jump_style
    }

    pub fn set_jump_style(&mut self, style: JumpStyle) {
        self.jump_style = style;
    }

    /// 当前选中的内置主题 id（None=跟随应用主题）。
    pub fn theme_id(&self) -> Option<&str> {
        self.theme.as_deref()
    }

    /// 设置内置主题 id；传 None 恢复跟随应用主题。
    pub fn set_theme_id(&mut self, id: Option<&str>) {
        self.theme = id.map(str::to_string);
    }

    /// 开箱给一张 Mermaid 风格的小示例图，用户能立刻拖节点、拉连线。
    pub fn sample() -> Self {
        let mut g = Self::new();
        let client = g.add_node(Vec2::new(60.0, 170.0), "客户端", NodeShape::Rounded);
        let gateway = g.add_node(Vec2::new(310.0, 170.0), "API 网关", NodeShape::Rect);
        let auth = g.add_node(Vec2::new(560.0, 60.0), "鉴权服务", NodeShape::Diamond);
        let service = g.add_node(Vec2::new(560.0, 280.0), "业务服务", NodeShape::Rounded);
        let db = g.add_node(Vec2::new(820.0, 280.0), "数据库", NodeShape::Ellipse);
        g.connect(client, gateway);
        g.connect(gateway, auth);
        g.connect(gateway, service);
        g.connect(service, db);
        g
    }

    pub fn add_node(&mut self, pos: Vec2, text: impl Into<String>, shape: NodeShape) -> NodeId {
        self.nodes.insert(ArchNode::new(pos, text, shape))
    }

    pub fn add_node_with_size(
        &mut self,
        pos: Vec2,
        size: Vec2,
        text: impl Into<String>,
        shape: NodeShape,
    ) -> NodeId {
        let mut node = ArchNode::new(pos, text, shape);
        node.size = size;
        self.nodes.insert(node)
    }

    /// 插入表格节点：初始尺寸随行列数增长，单元格都为空。
    pub fn add_table(&mut self, pos: Vec2, rows: usize, cols: usize) -> NodeId {
        let table = ArchTable::new(rows, cols);
        let mut node = ArchNode::new(pos, "", NodeShape::Rect);
        node.size = vec2(
            (cols as f32 * 130.0).clamp(180.0, 900.0),
            (rows as f32 * 44.0).clamp(120.0, 700.0),
        );
        node.table = Some(table);
        self.nodes.insert(node)
    }

    /// 插入图片节点：`aspect` 为高/宽比（下载后可得，初始给默认值即可），
    /// 底部预留 26px 放可编辑文字。图片是图床网络 URL。
    pub fn add_image(&mut self, pos: Vec2, url: impl Into<String>, aspect: f32) -> NodeId {
        let mut node = ArchNode::new(pos, "", NodeShape::Rect);
        let w = 260.0_f32;
        let h = (w * aspect).clamp(60.0, 520.0) + 26.0;
        node.size = vec2(w, h);
        node.image = Some(ArchImage::new(url));
        self.nodes.insert(node)
    }

    /// 插入图表节点：默认 380×260 的圆角卡片，挂在节点上复用拖拽/缩放/选中/删除。
    pub fn add_chart(&mut self, pos: Vec2, chart: crate::ArchChart) -> NodeId {
        let mut node = ArchNode::new(pos, "", NodeShape::Rounded);
        node.size = vec2(380.0, 260.0);
        node.chart = Some(chart);
        self.nodes.insert(node)
    }

    /// 按画布实际绘制顺序（z_order 升序，稳定保留同层先后）返回全部节点 id。
    pub fn ordered_node_ids(&self) -> Vec<NodeId> {
        let mut order: Vec<(NodeId, i32)> = self
            .nodes()
            .map(|(id, node)| (id, node.style.z_order.unwrap_or(0)))
            .collect();
        order.sort_by_key(|(_, z)| *z);
        order.into_iter().map(|(id, _)| id).collect()
    }

    /// 选中节点还能否向上/向下调整层级：返回 `(还能上移/置顶, 还能下移/置底)`。
    pub fn z_order_availability(&self, selected: &[NodeId]) -> (bool, bool) {
        if selected.is_empty() {
            return (false, false);
        }
        let order = self.ordered_node_ids();
        let len = order.len();
        let mut min_pos = usize::MAX;
        let mut max_pos = 0usize;
        let mut any = false;
        for (pos, id) in order.iter().enumerate() {
            if selected.contains(id) {
                any = true;
                min_pos = min_pos.min(pos);
                max_pos = max_pos.max(pos);
            }
        }
        if !any {
            return (false, false);
        }
        (max_pos < len.saturating_sub(1), min_pos > 0)
    }

    /// 调整选中节点的绘制层级（置于顶层/底层、上移/下移一层）。
    /// 操作后把全部节点重新编号为连续的 z_order，保证与画布绘制顺序一致。
    /// 返回 false 表示没有发生任何变化（例如已经处于最顶层/最底层）。
    pub fn apply_z_order(&mut self, selected: &[NodeId], mv: ZOrderMove) -> bool {
        if selected.is_empty() {
            return false;
        }
        let original = self.ordered_node_ids();
        let mut order = original.clone();
        let is_selected = |id: &NodeId| selected.contains(id);
        match mv {
            ZOrderMove::Front => {
                let (sel, mut rest): (Vec<NodeId>, Vec<NodeId>) =
                    order.into_iter().partition(|id| is_selected(id));
                rest.extend(sel);
                order = rest;
            }
            ZOrderMove::Back => {
                let (mut sel, rest): (Vec<NodeId>, Vec<NodeId>) =
                    order.into_iter().partition(|id| is_selected(id));
                sel.extend(rest);
                order = sel;
            }
            ZOrderMove::Forward => {
                for i in (0..order.len().saturating_sub(1)).rev() {
                    if is_selected(&order[i]) && !is_selected(&order[i + 1]) {
                        order.swap(i, i + 1);
                    }
                }
            }
            ZOrderMove::Backward => {
                for i in 1..order.len() {
                    if is_selected(&order[i]) && !is_selected(&order[i - 1]) {
                        order.swap(i, i - 1);
                    }
                }
            }
        }
        if order == original {
            return false;
        }
        for (index, id) in order.iter().enumerate() {
            if let Some(node) = self.nodes.get_mut(*id) {
                node.style.z_order = Some(index as i32);
            }
        }
        true
    }

    /// 插入公式节点：按公式排版尺寸定节点大小，源码存 `formula` 字段。
    pub fn add_formula(&mut self, pos: Vec2, source: impl Into<String>) -> NodeId {
        let source = crate::clean_latex_source(&source.into());
        let mut node = ArchNode::new(pos, "", NodeShape::Rounded);
        node.style.font_size = Some(crate::FORMULA_FONT_SIZE);
        node.formula = Some(source);
        let (w, h) = crate::formula_node_size(
            node.formula.as_deref().unwrap_or(""),
            crate::FORMULA_FONT_SIZE,
        );
        node.size = vec2(w, h);
        self.nodes.insert(node)
    }

    /// 插入地图节点：按轮廓宽高比确定初始尺寸，无卡片底色/外框。
    pub fn add_map(&mut self, pos: Vec2, map_id: impl Into<String>) -> NodeId {
        let map_id = map_id.into();
        let (w, h) = crate::map_node_size(&map_id);
        let mut node = ArchNode::new(pos, "", NodeShape::Rect);
        node.size = vec2(w, h);
        node.map = Some(crate::ArchMap::new(map_id));
        self.nodes.insert(node)
    }

    pub fn remove_node(&mut self, id: NodeId) -> bool {
        if self.nodes.remove(id).is_none() {
            return false;
        }
        self.edges.retain(|e| e.from != id && e.to != id);
        true
    }

    pub fn node(&self, id: NodeId) -> Option<&ArchNode> {
        self.nodes.get(id)
    }

    pub fn node_mut(&mut self, id: NodeId) -> Option<&mut ArchNode> {
        self.nodes.get_mut(id)
    }

    pub fn nodes(&self) -> impl Iterator<Item = (NodeId, &ArchNode)> {
        self.nodes.iter()
    }

    pub fn edges(&self) -> &[ArchEdge] {
        &self.edges
    }

    pub fn free_arrows(&self) -> &[ArchFreeArrow] {
        &self.free_arrows
    }

    pub fn sketches(&self) -> &[ArchSketch] {
        &self.sketches
    }

    pub fn curves(&self) -> &[ArchCurve] {
        &self.curves
    }

    pub fn add_curve(&mut self, curve: ArchCurve) -> usize {
        self.curves.push(curve);
        self.curves.len() - 1
    }

    pub fn curve_mut(&mut self, index: usize) -> Option<&mut ArchCurve> {
        self.curves.get_mut(index)
    }

    pub fn remove_curve(&mut self, index: usize) -> bool {
        if index < self.curves.len() {
            self.curves.remove(index);
            true
        } else {
            false
        }
    }

    // ---- 无箭头直线 ----
    pub fn lines(&self) -> &[ArchLine] {
        &self.lines
    }

    pub fn add_line(&mut self, line: ArchLine) -> usize {
        self.lines.push(line);
        self.lines.len() - 1
    }

    pub fn line_mut(&mut self, index: usize) -> Option<&mut ArchLine> {
        self.lines.get_mut(index)
    }

    pub fn remove_line(&mut self, index: usize) -> bool {
        if index < self.lines.len() {
            self.lines.remove(index);
            true
        } else {
            false
        }
    }

    // ---- 拱形贝塞尔曲线 ----
    pub fn beziers(&self) -> &[ArchBezier] {
        &self.beziers
    }

    pub fn add_bezier(&mut self, bezier: ArchBezier) -> usize {
        self.beziers.push(bezier);
        self.beziers.len() - 1
    }

    pub fn bezier_mut(&mut self, index: usize) -> Option<&mut ArchBezier> {
        self.beziers.get_mut(index)
    }

    pub fn remove_bezier(&mut self, index: usize) -> bool {
        if index < self.beziers.len() {
            self.beziers.remove(index);
            true
        } else {
            false
        }
    }

    pub fn add_sketch(&mut self, sketch: ArchSketch) -> usize {
        self.sketches.push(sketch);
        self.sketches.len() - 1
    }

    pub fn sketch_mut(&mut self, index: usize) -> Option<&mut ArchSketch> {
        self.sketches.get_mut(index)
    }

    pub fn add_free_arrow(&mut self, arrow: ArchFreeArrow) -> usize {
        self.free_arrows.push(arrow);
        self.free_arrows.len() - 1
    }

    pub fn free_arrow_mut(&mut self, index: usize) -> Option<&mut ArchFreeArrow> {
        self.free_arrows.get_mut(index)
    }

    pub fn remove_free_arrow(&mut self, index: usize) -> bool {
        if index < self.free_arrows.len() {
            self.free_arrows.remove(index);
            true
        } else {
            false
        }
    }

    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }

    pub fn edge_count(&self) -> usize {
        self.edges.len()
    }

    /// 建边：不允许自环、重复边或指向不存在节点的边。
    pub fn connect(&mut self, from: NodeId, to: NodeId) -> bool {
        if from == to || !self.nodes.contains_key(from) || !self.nodes.contains_key(to) {
            return false;
        }
        if self.edges.iter().any(|e| e.from == from && e.to == to) {
            return false;
        }
        self.edges.push(ArchEdge::new(from, to));
        true
    }

    pub fn edge_mut(&mut self, from: NodeId, to: NodeId) -> Option<&mut ArchEdge> {
        self.edges.iter_mut().find(|e| e.from == from && e.to == to)
    }

    pub fn set_edge_style(&mut self, from: NodeId, to: NodeId, style: EdgeStyle) -> bool {
        let Some(edge) = self.edge_mut(from, to) else {
            return false;
        };
        edge.style = style;
        true
    }

    pub fn set_edge_arrow(&mut self, from: NodeId, to: NodeId, arrow: ArrowEnd) -> bool {
        let Some(edge) = self.edge_mut(from, to) else {
            return false;
        };
        edge.arrow = arrow;
        true
    }

    pub fn set_edge_label(&mut self, from: NodeId, to: NodeId, label: impl Into<String>) -> bool {
        let Some(edge) = self.edge_mut(from, to) else {
            return false;
        };
        edge.label = label.into();
        true
    }

    pub fn set_edge_avoid_obstacles(&mut self, from: NodeId, to: NodeId, avoid: bool) -> bool {
        let Some(edge) = self.edge_mut(from, to) else {
            return false;
        };
        edge.avoid_obstacles = avoid;
        true
    }

    pub fn add_waypoint(&mut self, from: NodeId, to: NodeId, pos: Vec2) -> bool {
        let Some(edge) = self.edge_mut(from, to) else {
            return false;
        };
        edge.waypoints.push(pos);
        true
    }

    pub fn clear_waypoints(&mut self, from: NodeId, to: NodeId) -> bool {
        let Some(edge) = self.edge_mut(from, to) else {
            return false;
        };
        edge.waypoints.clear();
        true
    }

    pub fn remove_edge(&mut self, from: NodeId, to: NodeId) -> bool {
        let before = self.edges.len();
        self.edges.retain(|e| !(e.from == from && e.to == to));
        self.edges.len() != before
    }

    /// 多选对齐。少于两个节点时不做任何事。
    pub fn align_nodes(&mut self, ids: &[NodeId], mode: AlignMode) -> bool {
        if ids.len() < 2 {
            return false;
        }
        let positions: Vec<(NodeId, Vec2, Vec2)> = ids
            .iter()
            .filter_map(|id| self.node(*id).map(|n| (*id, n.pos, n.size)))
            .collect();
        if positions.len() < 2 {
            return false;
        }
        let (min_x, max_x) = positions
            .iter()
            .fold((f32::MAX, f32::MIN), |(a, b), (_, p, s)| {
                (a.min(p.x), b.max(p.x + s.x))
            });
        let (min_y, max_y) = positions
            .iter()
            .fold((f32::MAX, f32::MIN), |(a, b), (_, p, s)| {
                (a.min(p.y), b.max(p.y + s.y))
            });
        let center_x = (min_x + max_x) * 0.5;
        let center_y = (min_y + max_y) * 0.5;
        for (id, _, size) in positions {
            if let Some(node) = self.node_mut(id) {
                match mode {
                    AlignMode::Left => node.pos.x = min_x,
                    AlignMode::CenterX => node.pos.x = center_x - size.x * 0.5,
                    AlignMode::Right => node.pos.x = max_x - size.x,
                    AlignMode::Top => node.pos.y = min_y,
                    AlignMode::CenterY => node.pos.y = center_y - size.y * 0.5,
                    AlignMode::Bottom => node.pos.y = max_y - size.y,
                }
            }
        }
        true
    }

    /// 多选等距分布：horizontal=true 按 X 排，否则按 Y 排。
    /// 兼容旧调用：按起始边等距分布（固定首尾节点的起点）。
    pub fn distribute_nodes(&mut self, ids: &[NodeId], horizontal: bool) -> bool {
        self.distribute_nodes_with(ids, horizontal, DistributeMode::Start)
    }

    /// 多选等距分布：按指定基准（间隙/起始边/中心/结束边）沿轴重排，首尾节点保持不动。
    pub fn distribute_nodes_with(
        &mut self,
        ids: &[NodeId],
        horizontal: bool,
        mode: DistributeMode,
    ) -> bool {
        if ids.len() < 3 {
            return false;
        }
        let mut nodes: Vec<(NodeId, Vec2, Vec2)> = ids
            .iter()
            .filter_map(|id| self.node(*id).map(|n| (*id, n.pos, n.size)))
            .collect();
        nodes.sort_by(|a, b| {
            let ca = if horizontal {
                a.1.x + a.2.x * 0.5
            } else {
                a.1.y + a.2.y * 0.5
            };
            let cb = if horizontal {
                b.1.x + b.2.x * 0.5
            } else {
                b.1.y + b.2.y * 0.5
            };
            ca.partial_cmp(&cb)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| {
                    let oa = if horizontal { a.1.y } else { a.1.x };
                    let ob = if horizontal { b.1.y } else { b.1.x };
                    oa.partial_cmp(&ob).unwrap_or(std::cmp::Ordering::Equal)
                })
        });
        if nodes.len() < 3 {
            return false;
        }
        let axis = |p: Vec2, s: Vec2| if horizontal { (p.x, s.x) } else { (p.y, s.y) };
        let set_axis = |node: &mut ArchNode, v: f32| {
            if horizontal {
                node.pos.x = v;
            } else {
                node.pos.y = v;
            }
        };
        let (first_pos, first_size) = axis(nodes[0].1, nodes[0].2);
        let (last_pos, last_size) = axis(nodes[nodes.len() - 1].1, nodes[nodes.len() - 1].2);
        let n = nodes.len();
        let denom = (n - 1) as f32;
        let start = first_pos;
        let start_end = first_pos + first_size;
        let last_end = last_pos + last_size;

        // 先把每个节点的目标位置算好，再统一写入，避免借用冲突。
        let mut targets: Vec<(NodeId, f32)> = Vec::with_capacity(n);
        match mode {
            DistributeMode::Gap => {
                let total_sizes: f32 = nodes.iter().map(|(_, _, s)| axis(Vec2::ZERO, *s).1).sum();
                let gap = ((last_end - start - total_sizes) / denom).max(0.0);
                let mut cursor = start + first_size + gap;
                targets.push((nodes[0].0, start));
                for &(id, _, s) in nodes.iter().take(n - 1).skip(1) {
                    targets.push((id, cursor));
                    cursor += axis(Vec2::ZERO, s).1 + gap;
                }
                targets.push((nodes[n - 1].0, last_pos));
            }
            DistributeMode::Start => {
                // 首尾不动，只重排中间节点的起始边。
                for &(id, _, _) in nodes.iter().take(n - 1).skip(1) {
                    let idx = targets.len() + 1;
                    targets.push((id, start + (last_pos - start) * idx as f32 / denom));
                }
            }
            DistributeMode::Center => {
                let c0 = first_pos + first_size * 0.5;
                let c1 = last_pos + last_size * 0.5;
                for &(id, _, s) in nodes.iter().take(n - 1).skip(1) {
                    let idx = targets.len() + 1;
                    let c = c0 + (c1 - c0) * idx as f32 / denom;
                    let sz = axis(Vec2::ZERO, s).1;
                    targets.push((id, c - sz * 0.5));
                }
            }
            DistributeMode::End => {
                for &(id, _, s) in nodes.iter().take(n - 1).skip(1) {
                    let idx = targets.len() + 1;
                    let end = start_end + (last_end - start_end) * idx as f32 / denom;
                    let sz = axis(Vec2::ZERO, s).1;
                    targets.push((id, end - sz));
                }
            }
        }
        for (id, v) in targets {
            if let Some(node) = self.node_mut(id) {
                set_axis(node, v);
            }
        }
        true
    }

    // ---- 分组 ----

    pub fn groups(&self) -> impl Iterator<Item = (GroupId, &ArchGroup)> {
        self.groups.iter()
    }

    pub fn frames(&self) -> impl Iterator<Item = (FrameId, &ArchFrame)> {
        self.frames.iter()
    }

    pub fn group(&self, id: GroupId) -> Option<&ArchGroup> {
        self.groups.get(id)
    }

    pub fn group_mut(&mut self, id: GroupId) -> Option<&mut ArchGroup> {
        self.groups.get_mut(id)
    }

    /// 建组：自动丢掉无效/重复成员。两个节点以上才有意义，但仍允许单节点组。
    pub fn add_group(&mut self, label: impl Into<String>, members: &[NodeId]) -> GroupId {
        let mut unique = Vec::new();
        for id in members {
            if self.nodes.contains_key(*id) && !unique.contains(id) {
                unique.push(*id);
            }
        }
        self.groups.insert(ArchGroup {
            label: label.into(),
            members: unique,
            collapsed: false,
        })
    }

    pub fn remove_group(&mut self, id: GroupId) -> bool {
        self.groups.remove(id).is_some()
    }

    pub fn toggle_group(&mut self, id: GroupId) -> bool {
        let Some(group) = self.group_mut(id) else {
            return false;
        };
        group.collapsed = !group.collapsed;
        true
    }

    pub fn move_group(&mut self, id: GroupId, delta: Vec2) -> bool {
        let Some(group) = self.group(id) else {
            return false;
        };
        let members = group.members.clone();
        for node_id in members {
            if let Some(node) = self.node_mut(node_id) {
                node.pos += delta;
            }
        }
        true
    }

    pub fn group_bounds(&self, id: GroupId) -> Option<Rect> {
        let group = self.group(id)?;
        let mut it = group
            .members
            .iter()
            .filter_map(|id| self.node(*id))
            .map(|n| n.rect());
        let mut out = it.next()?;
        for r in it {
            out = out.union(r);
        }
        Some(out.expand(18.0))
    }

    /// 折叠组里的节点不需要单独画。
    pub fn is_node_hidden(&self, id: NodeId) -> bool {
        self.groups
            .values()
            .any(|g| g.collapsed && g.members.contains(&id))
    }

    pub fn group_at(&self, world: Vec2) -> Option<GroupId> {
        let world_pos = pos2(world.x, world.y);
        // 折叠组优先命中；展开组只把标签区交给组，节点仍由节点 hit 处理。
        let mut hit = None;
        for (id, group) in self.groups.iter() {
            let Some(bounds) = self.group_bounds(id) else {
                continue;
            };
            let region = if group.collapsed {
                bounds
            } else {
                Rect::from_min_size(bounds.min, vec2(bounds.width().max(120.0), 26.0))
            };
            if region.contains(world_pos) {
                hit = Some(id);
            }
        }
        hit
    }

    // ---- 背景框 / 便签 ----

    pub fn add_frame(&mut self, kind: FrameKind, rect: Rect, label: impl Into<String>) -> FrameId {
        self.frames.insert(ArchFrame {
            kind,
            rect,
            label: label.into(),
        })
    }

    pub fn frame(&self, id: FrameId) -> Option<&ArchFrame> {
        self.frames.get(id)
    }

    pub fn frame_mut(&mut self, id: FrameId) -> Option<&mut ArchFrame> {
        self.frames.get_mut(id)
    }

    pub fn remove_frame(&mut self, id: FrameId) -> bool {
        self.frames.remove(id).is_some()
    }

    /// 点背景框顶部标签条才算命中，避免抢画布空白拖拽。
    pub fn frame_at_header(&self, world: Vec2) -> Option<FrameId> {
        let mut hit = None;
        let world_pos = pos2(world.x, world.y);
        for (id, frame) in self.frames.iter() {
            let header = Rect::from_min_size(frame.rect.min, vec2(frame.rect.width(), 24.0));
            if header.contains(world_pos) {
                hit = Some(id);
            }
        }
        hit
    }

    // ---- 自动布局 ----

    /// 一键整理：树形按层次铺开；力导向用确定性迭代，结果可复现。
    pub fn auto_layout(&mut self, ids: &[NodeId], mode: LayoutMode) -> bool {
        let selected: Vec<NodeId> = if ids.is_empty() {
            self.nodes.keys().collect()
        } else {
            ids.iter()
                .copied()
                .filter(|id| self.nodes.contains_key(*id))
                .collect()
        };
        if selected.len() < 2 {
            return false;
        }
        match mode {
            LayoutMode::Tree => self.tree_layout(&selected),
            LayoutMode::Force => self.force_layout(&selected),
        }
        true
    }

    fn tree_layout(&mut self, ids: &[NodeId]) {
        let set: std::collections::HashSet<NodeId> = ids.iter().copied().collect();
        let mut indegree: std::collections::HashMap<NodeId, usize> =
            ids.iter().map(|id| (*id, 0)).collect();
        let mut outgoing: std::collections::HashMap<NodeId, Vec<NodeId>> =
            ids.iter().map(|id| (*id, Vec::new())).collect();
        for edge in &self.edges {
            if set.contains(&edge.from) && set.contains(&edge.to) {
                *indegree.entry(edge.to).or_insert(0) += 1;
                outgoing
                    .entry(edge.from)
                    .or_insert_with(Vec::new)
                    .push(edge.to);
            }
        }
        let mut roots: Vec<NodeId> = ids
            .iter()
            .copied()
            .filter(|id| indegree.get(id).copied().unwrap_or(0) == 0)
            .collect();
        if roots.is_empty() {
            roots.push(ids[0]);
        }
        let origin = self
            .node(ids[0])
            .map(|n| n.pos)
            .unwrap_or_else(|| Vec2::new(80.0, 80.0));
        let mut level_counts: std::collections::HashMap<usize, usize> =
            std::collections::HashMap::new();
        let mut visited = std::collections::HashSet::new();
        let mut queue: Vec<(NodeId, usize)> = roots.into_iter().map(|id| (id, 0)).collect();
        while let Some((id, level)) = queue.pop() {
            if !visited.insert(id) {
                continue;
            }
            let row = level_counts.entry(level).or_insert(0);
            let y = origin.y + *row as f32 * 100.0;
            *row += 1;
            if let Some(node) = self.node_mut(id) {
                node.pos = origin + vec2(level as f32 * 240.0, y - origin.y);
            }
            if let Some(next) = outgoing.get(&id) {
                for child in next {
                    if !visited.contains(child) {
                        queue.push((*child, level + 1));
                    }
                }
            }
        }
    }

    fn force_layout(&mut self, ids: &[NodeId]) {
        let mut pos: std::collections::HashMap<NodeId, Vec2> = ids
            .iter()
            .filter_map(|id| self.node(*id).map(|n| (*id, n.center())))
            .collect();
        for _ in 0..120 {
            let mut delta: std::collections::HashMap<NodeId, Vec2> =
                ids.iter().map(|id| (*id, Vec2::ZERO)).collect();
            for (i, a) in ids.iter().enumerate() {
                for b in ids.iter().skip(i + 1) {
                    let (Some(pa), Some(pb)) = (pos.get(a), pos.get(b)) else {
                        continue;
                    };
                    let diff = *pa - *pb;
                    let dist = diff.length().max(20.0);
                    let push = diff.normalized() * (18000.0 / (dist * dist));
                    *delta.entry(*a).or_default() += push;
                    *delta.entry(*b).or_default() -= push;
                }
            }
            for edge in &self.edges {
                if let (Some(pa), Some(pb)) = (pos.get(&edge.from), pos.get(&edge.to)) {
                    let diff = *pb - *pa;
                    let dist = diff.length().max(1.0);
                    let pull = diff.normalized() * ((dist - 220.0) * 0.02);
                    *delta.entry(edge.from).or_default() += pull;
                    *delta.entry(edge.to).or_default() -= pull;
                }
            }
            for (id, d) in delta {
                if let Some(p) = pos.get_mut(&id) {
                    let step = if d.length() > 12.0 {
                        d.normalized() * 12.0
                    } else {
                        d
                    };
                    *p += step;
                }
            }
        }
        if let Some(origin) = pos.values().next().copied() {
            let min = pos
                .values()
                .fold(origin, |acc, p| vec2(acc.x.min(p.x), acc.y.min(p.y)));
            for id in ids {
                if let (Some(p), Some(node)) = (pos.get(id), self.node_mut(*id)) {
                    let target = *p - min + vec2(80.0, 80.0);
                    node.pos = target - node.size * 0.5;
                }
            }
        }
    }

    /// 世界坐标命中节点；后插入的节点在上层，所以倒序遍历。
    pub fn hit_node(&self, world: Vec2) -> Option<NodeId> {
        // 不依赖 Iter 是否 DoubleEnded：顺序扫一遍，后命中的覆盖先命中的。
        let mut hit = None;
        for (id, node) in self.nodes.iter() {
            if node.contains(world) {
                hit = Some(id);
            }
        }
        hit
    }

    /// 命中自由箭头线段；容差是世界坐标距离。
    pub fn hit_free_arrow(&self, world: Vec2, tolerance: f32) -> Option<usize> {
        for (index, arrow) in self.free_arrows.iter().enumerate().rev() {
            let points = arrow.points();
            for pair in points.windows(2) {
                if distance_to_segment(world, pair[0], pair[1]) <= tolerance {
                    return Some(index);
                }
            }
        }
        None
    }

    /// 命中手绘草图的任一段，返回草图下标（后画的优先）。
    pub fn hit_sketch(&self, world: Vec2, tolerance: f32) -> Option<usize> {
        for (index, sketch) in self.sketches.iter().enumerate().rev() {
            for pair in sketch.points.windows(2) {
                if distance_to_segment(world, pair[0], pair[1]) <= tolerance {
                    return Some(index);
                }
            }
        }
        None
    }

    pub fn remove_sketch(&mut self, index: usize) -> bool {
        if index < self.sketches.len() {
            self.sketches.remove(index);
            true
        } else {
            false
        }
    }

    /// 命中平滑曲线的任一段，返回曲线下标（后画的优先）。
    pub fn hit_curve(&self, world: Vec2, tolerance: f32) -> Option<usize> {
        for (index, curve) in self.curves.iter().enumerate().rev() {
            let pts = curve.sample(24);
            for pair in pts.windows(2) {
                if distance_to_segment(world, pair[0], pair[1]) <= tolerance {
                    return Some(index);
                }
            }
        }
        None
    }

    /// 命中无箭头直线（后画的优先）。
    pub fn hit_line(&self, world: Vec2, tolerance: f32) -> Option<usize> {
        for (index, line) in self.lines.iter().enumerate().rev() {
            if distance_to_segment(world, line.start, line.end) <= tolerance {
                return Some(index);
            }
        }
        None
    }

    /// 命中拱形贝塞尔曲线（后画的优先）。
    pub fn hit_bezier(&self, world: Vec2, tolerance: f32) -> Option<usize> {
        for (index, bezier) in self.beziers.iter().enumerate().rev() {
            let pts = bezier.sample(24);
            for pair in pts.windows(2) {
                if distance_to_segment(world, pair[0], pair[1]) <= tolerance {
                    return Some(index);
                }
            }
        }
        None
    }
}

fn distance_to_segment(point: Vec2, a: Vec2, b: Vec2) -> f32 {
    let ab = b - a;
    let len2 = ab.length_sq();
    if len2 < 1e-6 {
        return (point - a).length();
    }
    let t = ((point - a).dot(ab) / len2).clamp(0.0, 1.0);
    (point - (a + ab * t)).length()
}
