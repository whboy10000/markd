//! 架构图配色：沿用思维导图 / Mermaid 的柔和卡片风格，但随应用主题切换。
//!
//! 浅色主题用白底彩色卡片；深色主题把卡片压暗，只保留形状色相与描边亮度，
//! 避免深色画布里突然出现刺眼的浅色块。

use crate::NodeShape;
use egui::Color32;

#[derive(Clone, Debug, PartialEq)]
pub struct ArchitectureStyle {
    pub background: Color32,
    pub grid: Color32,
    pub grid_step: f32,
    pub text: Color32,
    pub line: Color32,
    pub line_width: f32,
    /// 连线底衬：把曲线从网格和交叉线里托起来。
    pub edge_halo: Color32,
    /// 超链接节点的文字颜色（浅色深蓝、深色亮蓝，保证两种主题下都清晰）。
    pub link: Color32,
    pub anchor_fill: Color32,
    pub anchor_stroke: Color32,
    pub selection: Color32,
    /// 节点下方的柔和投影；深色主题略重一点。
    pub shadow: Color32,
    pub shadow_offset: f32,
    pub corner_radius: f32,
    pub font_size: f32,
    /// 卡片文字左右内边距，换行也按这个宽度算。
    pub node_padding: f32,
    /// [圆角, 矩形, 菱形, 椭圆] 的填充与描边。
    pub shape_fill: [Color32; 4],
    pub shape_stroke: [Color32; 4],
}

/// 节点边框的默认线宽（未显式指定 `NodeStyleOverride::stroke_width` 时使用）。
pub const DEFAULT_NODE_STROKE_WIDTH: f32 = 1.5;

const TINTS: [[u8; 3]; 4] = [
    [37, 99, 235],   // 圆角：蓝
    [100, 116, 139], // 矩形：灰蓝
    [217, 119, 6],   // 菱形：琥珀
    [5, 150, 105],   // 椭圆：绿
];

impl Default for ArchitectureStyle {
    fn default() -> Self {
        let bg = Color32::from_rgb(250, 251, 253);
        let border = Color32::from_rgb(203, 213, 225);
        let text = Color32::from_rgb(30, 41, 59);
        let dim = Color32::from_rgb(100, 116, 139);
        Self::from_theme(
            bg,
            Color32::WHITE,
            text,
            dim,
            Color32::from_rgb(37, 99, 235),
            border,
            false,
        )
    }
}

impl ArchitectureStyle {
    /// 从应用主题派生画布样式。调用方不需要依赖主题 crate，只传颜色与明暗标志。
    pub fn from_theme(
        bg: Color32,
        panel: Color32,
        text: Color32,
        dim: Color32,
        accent: Color32,
        border: Color32,
        is_dark: bool,
    ) -> Self {
        let background = mix(bg, panel, if is_dark { 0.12 } else { 0.25 });
        let base = if is_dark { panel } else { Color32::WHITE };
        let tint_strength = if is_dark { 0.22 } else { 0.42 };
        let stroke_strength = if is_dark { 0.70 } else { 0.88 };
        let mut shape_fill = [Color32::WHITE; 4];
        let mut shape_stroke = [Color32::WHITE; 4];
        for (i, [r, g, b]) in TINTS.into_iter().enumerate() {
            let tint = Color32::from_rgb(r, g, b);
            shape_fill[i] = mix(base, tint, tint_strength);
            shape_stroke[i] = mix(border, tint, stroke_strength);
        }
        Self {
            background,
            grid: mix(background, border, if is_dark { 0.22 } else { 0.38 }),
            grid_step: 20.0,
            text,
            line: mix(dim, text, 0.35),
            line_width: 2.0,
            edge_halo: alpha(bg, if is_dark { 150 } else { 220 }),
            link: if is_dark {
                Color32::from_rgb(0x60, 0xA5, 0xFA)
            } else {
                Color32::from_rgb(0x25, 0x63, 0xEB)
            },
            anchor_fill: background,
            anchor_stroke: accent,
            selection: accent,
            shadow: alpha(Color32::BLACK, if is_dark { 80 } else { 26 }),
            shadow_offset: if is_dark { 3.0 } else { 2.5 },
            corner_radius: 10.0,
            font_size: 13.0,
            node_padding: 14.0,
            shape_fill,
            shape_stroke,
        }
    }

    pub fn fill(&self, shape: NodeShape) -> Color32 {
        self.shape_fill[shape.index()]
    }

    pub fn stroke(&self, shape: NodeShape) -> Color32 {
        self.shape_stroke[shape.index()]
    }
}

impl NodeShape {
    fn index(self) -> usize {
        match self {
            Self::Rounded
            | Self::Text
            | Self::Note
            | Self::Hexagon
            | Self::Octagon
            | Self::HexagonLock
            | Self::Dashed
            | Self::Bracket
            | Self::Document
            | Self::DocumentMark
            | Self::DocumentGear
            | Self::Class
            | Self::Interface
            | Self::Enum
            | Self::Package
            | Self::Participant
            | Self::Phase => 0,
            Self::Rect
            | Self::RightTriangle
            | Self::Cylinder
            | Self::Cloud
            | Self::Envelope
            | Self::Pyramid
            | Self::Actor
            | Self::Lifeline
            | Self::Message
            | Self::Lane
            | Self::Pool => 1,
            Self::Gate => 2,
            Self::Diamond | Self::Triangle | Self::Pentagon | Self::Star => 2,
            Self::Ellipse => 3,
        }
    }
}

fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    Color32::from_rgb(
        lerp(a.r(), b.r(), t),
        lerp(a.g(), b.g(), t),
        lerp(a.b(), b.b(), t),
    )
}

fn lerp(a: u8, b: u8, t: f32) -> u8 {
    (a as f32 + (b as f32 - a as f32) * t)
        .round()
        .clamp(0.0, 255.0) as u8
}

/// 按明暗系数调整颜色：`t > 0` 提亮，`t < 0` 压暗。
pub fn shade(c: Color32, t: f32) -> Color32 {
    if t >= 0.0 {
        mix(c, Color32::WHITE, t)
    } else {
        mix(c, Color32::BLACK, -t)
    }
}

fn alpha(c: Color32, a: u8) -> Color32 {
    Color32::from_rgba_premultiplied(c.r(), c.g(), c.b(), a)
}
