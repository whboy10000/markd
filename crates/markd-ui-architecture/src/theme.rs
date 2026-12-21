//! 架构图内置主题样式：每组主题统一规定画布底色、网格、文字、连线与四种形状的填充/描边。

use crate::{ArchitectureStyle, NodeShape};
use egui::Color32;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ArchTheme {
    pub id: &'static str,
    pub name: &'static str,
    /// 分类：商务风 / 工程风 / 时尚风 / 简约风。
    pub category: &'static str,
    pub dark: bool,
    pub background: Color32,
    pub grid: Color32,
    pub text: Color32,
    pub line: Color32,
    pub link: Color32,
    pub accent: Color32,
    /// [圆角, 矩形, 菱形, 椭圆] 的填充色。
    pub shape_fill: [Color32; 4],
    /// [圆角, 矩形, 菱形, 椭圆] 的描边色。
    pub shape_stroke: [Color32; 4],
}

const fn c(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

impl ArchTheme {
    pub fn fill(&self, shape: NodeShape) -> Color32 {
        // 与 ArchitectureStyle 一致的四类形状映射。
        match shape {
            NodeShape::Ellipse => self.shape_fill[3],
            NodeShape::Diamond
            | NodeShape::Triangle
            | NodeShape::Pentagon
            | NodeShape::Star
            | NodeShape::Gate => self.shape_fill[2],
            NodeShape::Rect
            | NodeShape::RightTriangle
            | NodeShape::Cylinder
            | NodeShape::Cloud
            | NodeShape::Envelope
            | NodeShape::Pyramid
            | NodeShape::Actor
            | NodeShape::Lifeline
            | NodeShape::Message
            | NodeShape::Lane
            | NodeShape::Pool => self.shape_fill[1],
            _ => self.shape_fill[0],
        }
    }

    pub fn stroke(&self, shape: NodeShape) -> Color32 {
        match shape {
            NodeShape::Ellipse => self.shape_stroke[3],
            NodeShape::Diamond
            | NodeShape::Triangle
            | NodeShape::Pentagon
            | NodeShape::Star
            | NodeShape::Gate => self.shape_stroke[2],
            NodeShape::Rect
            | NodeShape::RightTriangle
            | NodeShape::Cylinder
            | NodeShape::Cloud
            | NodeShape::Envelope
            | NodeShape::Pyramid
            | NodeShape::Actor
            | NodeShape::Lifeline
            | NodeShape::Message
            | NodeShape::Lane
            | NodeShape::Pool => self.shape_stroke[1],
            _ => self.shape_stroke[0],
        }
    }
}

impl ArchitectureStyle {
    /// 用内置主题覆盖当前应用主题派生出的画布配色与形状调色板。
    pub fn apply_theme(&mut self, theme: &ArchTheme) {
        self.background = theme.background;
        self.grid = theme.grid;
        self.text = theme.text;
        self.line = theme.line;
        self.link = theme.link;
        self.anchor_fill = theme.background;
        self.anchor_stroke = theme.accent;
        self.selection = theme.accent;
        self.shadow = Color32::from_rgba_unmultiplied(0, 0, 0, if theme.dark { 90 } else { 26 });
        self.edge_halo = theme
            .background
            .gamma_multiply(if theme.dark { 0.60 } else { 0.86 });
        self.shape_fill = theme.shape_fill;
        self.shape_stroke = theme.shape_stroke;
    }
}

static THEMES: &[ArchTheme] = &[
    // ---- 商务风 ----
    ArchTheme {
        id: "biz-blue",
        name: "商务蓝",
        category: "商务风",
        dark: false,
        background: c(250, 251, 253),
        grid: c(232, 236, 242),
        text: c(30, 41, 59),
        line: c(100, 116, 139),
        link: c(37, 99, 235),
        accent: c(37, 99, 235),
        shape_fill: [
            c(219, 234, 254),
            c(239, 246, 255),
            c(224, 231, 255),
            c(191, 219, 254),
        ],
        shape_stroke: [
            c(37, 99, 235),
            c(59, 130, 246),
            c(79, 70, 229),
            c(2, 132, 199),
        ],
    },
    ArchTheme {
        id: "biz-gray",
        name: "商务灰",
        category: "商务风",
        dark: false,
        background: c(249, 250, 251),
        grid: c(233, 236, 239),
        text: c(31, 41, 55),
        line: c(107, 114, 128),
        link: c(55, 65, 81),
        accent: c(75, 85, 99),
        shape_fill: [
            c(229, 231, 235),
            c(243, 244, 246),
            c(209, 213, 219),
            c(226, 232, 240),
        ],
        shape_stroke: [
            c(75, 85, 99),
            c(107, 114, 128),
            c(55, 65, 81),
            c(100, 116, 139),
        ],
    },
    ArchTheme {
        id: "biz-green",
        name: "翡翠绿",
        category: "商务风",
        dark: false,
        background: c(247, 252, 249),
        grid: c(224, 238, 230),
        text: c(20, 60, 46),
        line: c(74, 126, 104),
        link: c(5, 150, 105),
        accent: c(16, 185, 129),
        shape_fill: [
            c(209, 250, 229),
            c(236, 253, 245),
            c(167, 243, 208),
            c(204, 251, 241),
        ],
        shape_stroke: [
            c(5, 150, 105),
            c(16, 185, 129),
            c(13, 148, 136),
            c(20, 184, 166),
        ],
    },
    ArchTheme {
        id: "biz-teal",
        name: "深海青",
        category: "商务风",
        dark: false,
        background: c(247, 250, 252),
        grid: c(226, 236, 242),
        text: c(22, 50, 64),
        line: c(80, 120, 138),
        link: c(14, 116, 144),
        accent: c(6, 148, 162),
        shape_fill: [
            c(207, 250, 254),
            c(224, 242, 254),
            c(186, 230, 253),
            c(178, 236, 242),
        ],
        shape_stroke: [
            c(6, 148, 162),
            c(2, 132, 199),
            c(14, 116, 144),
            c(8, 145, 178),
        ],
    },
    ArchTheme {
        id: "biz-amber",
        name: "琥珀橙",
        category: "商务风",
        dark: false,
        background: c(255, 251, 245),
        grid: c(244, 232, 214),
        text: c(76, 44, 18),
        line: c(161, 116, 70),
        link: c(217, 119, 6),
        accent: c(245, 158, 11),
        shape_fill: [
            c(254, 243, 199),
            c(255, 237, 213),
            c(253, 230, 138),
            c(254, 215, 170),
        ],
        shape_stroke: [
            c(217, 119, 6),
            c(234, 179, 8),
            c(180, 83, 9),
            c(194, 65, 12),
        ],
    },
    ArchTheme {
        id: "biz-indigo",
        name: "靛蓝",
        category: "商务风",
        dark: false,
        background: c(248, 249, 255),
        grid: c(228, 231, 248),
        text: c(30, 27, 75),
        line: c(99, 102, 152),
        link: c(79, 70, 229),
        accent: c(99, 102, 241),
        shape_fill: [
            c(224, 231, 255),
            c(238, 242, 255),
            c(230, 222, 255),
            c(219, 234, 254),
        ],
        shape_stroke: [
            c(79, 70, 229),
            c(99, 102, 241),
            c(124, 58, 237),
            c(67, 56, 202),
        ],
    },
    // ---- 工程风 ----
    ArchTheme {
        id: "eng-cyan",
        name: "工程青",
        category: "工程风",
        dark: false,
        background: c(246, 251, 253),
        grid: c(220, 237, 244),
        text: c(15, 52, 68),
        line: c(62, 122, 144),
        link: c(2, 132, 199),
        accent: c(6, 182, 212),
        shape_fill: [
            c(186, 230, 253),
            c(224, 242, 254),
            c(165, 243, 252),
            c(178, 236, 242),
        ],
        shape_stroke: [
            c(2, 132, 199),
            c(6, 148, 162),
            c(8, 145, 178),
            c(14, 116, 144),
        ],
    },
    ArchTheme {
        id: "eng-graphite",
        name: "石墨蓝",
        category: "工程风",
        dark: false,
        background: c(247, 248, 250),
        grid: c(229, 231, 238),
        text: c(31, 41, 55),
        line: c(90, 102, 122),
        link: c(59, 130, 246),
        accent: c(59, 130, 246),
        shape_fill: [
            c(226, 232, 240),
            c(237, 242, 247),
            c(214, 222, 235),
            c(221, 228, 240),
        ],
        shape_stroke: [
            c(71, 85, 105),
            c(59, 130, 246),
            c(100, 116, 139),
            c(47, 95, 168),
        ],
    },
    ArchTheme {
        id: "eng-azure",
        name: "天青",
        category: "工程风",
        dark: false,
        background: c(246, 250, 255),
        grid: c(221, 235, 248),
        text: c(20, 46, 74),
        line: c(72, 112, 150),
        link: c(37, 99, 235),
        accent: c(56, 152, 255),
        shape_fill: [
            c(219, 234, 254),
            c(214, 241, 255),
            c(191, 219, 254),
            c(207, 232, 255),
        ],
        shape_stroke: [
            c(56, 152, 255),
            c(2, 132, 199),
            c(37, 99, 235),
            c(59, 130, 246),
        ],
    },
    ArchTheme {
        id: "eng-steel",
        name: "钢灰蓝",
        category: "工程风",
        dark: false,
        background: c(245, 247, 250),
        grid: c(223, 229, 238),
        text: c(26, 38, 54),
        line: c(74, 96, 122),
        link: c(42, 112, 180),
        accent: c(52, 124, 200),
        shape_fill: [
            c(219, 228, 240),
            c(229, 236, 245),
            c(203, 216, 232),
            c(214, 226, 240),
        ],
        shape_stroke: [
            c(52, 124, 200),
            c(74, 96, 122),
            c(42, 112, 180),
            c(92, 118, 148),
        ],
    },
    ArchTheme {
        id: "eng-ice",
        name: "冰蓝",
        category: "工程风",
        dark: false,
        background: c(245, 251, 255),
        grid: c(218, 238, 250),
        text: c(18, 58, 84),
        line: c(64, 130, 164),
        link: c(14, 165, 233),
        accent: c(56, 189, 248),
        shape_fill: [
            c(224, 242, 254),
            c(207, 250, 254),
            c(186, 230, 253),
            c(214, 244, 255),
        ],
        shape_stroke: [
            c(56, 189, 248),
            c(14, 165, 233),
            c(2, 132, 199),
            c(6, 182, 212),
        ],
    },
    // ---- 时尚风 ----
    ArchTheme {
        id: "fashion-violet",
        name: "紫罗兰",
        category: "时尚风",
        dark: false,
        background: c(252, 249, 255),
        grid: c(237, 228, 248),
        text: c(58, 26, 88),
        line: c(136, 100, 178),
        link: c(124, 58, 237),
        accent: c(168, 85, 247),
        shape_fill: [
            c(233, 213, 255),
            c(243, 232, 255),
            c(221, 214, 254),
            c(245, 208, 254),
        ],
        shape_stroke: [
            c(147, 51, 234),
            c(168, 85, 247),
            c(124, 58, 237),
            c(192, 38, 211),
        ],
    },
    ArchTheme {
        id: "fashion-pink",
        name: "蔷薇粉",
        category: "时尚风",
        dark: false,
        background: c(255, 249, 251),
        grid: c(249, 228, 235),
        text: c(88, 28, 48),
        line: c(178, 110, 134),
        link: c(219, 39, 119),
        accent: c(236, 72, 153),
        shape_fill: [
            c(252, 231, 243),
            c(255, 228, 230),
            c(250, 213, 232),
            c(255, 218, 226),
        ],
        shape_stroke: [
            c(219, 39, 119),
            c(244, 63, 94),
            c(236, 72, 153),
            c(225, 29, 72),
        ],
    },
    ArchTheme {
        id: "fashion-mint",
        name: "薄荷绿",
        category: "时尚风",
        dark: false,
        background: c(248, 254, 250),
        grid: c(224, 244, 232),
        text: c(22, 68, 48),
        line: c(98, 156, 126),
        link: c(16, 185, 129),
        accent: c(52, 211, 153),
        shape_fill: [
            c(209, 250, 229),
            c(220, 252, 231),
            c(187, 247, 208),
            c(220, 252, 246),
        ],
        shape_stroke: [
            c(16, 185, 129),
            c(34, 197, 94),
            c(5, 150, 105),
            c(20, 184, 166),
        ],
    },
    ArchTheme {
        id: "fashion-coral",
        name: "珊瑚红",
        category: "时尚风",
        dark: false,
        background: c(255, 250, 249),
        grid: c(249, 231, 226),
        text: c(82, 30, 24),
        line: c(174, 106, 94),
        link: c(239, 68, 68),
        accent: c(251, 113, 133),
        shape_fill: [
            c(254, 226, 226),
            c(255, 237, 213),
            c(254, 215, 215),
            c(255, 228, 230),
        ],
        shape_stroke: [
            c(239, 68, 68),
            c(249, 115, 22),
            c(220, 38, 38),
            c(244, 63, 94),
        ],
    },
    ArchTheme {
        id: "fashion-lemon",
        name: "柠檬黄",
        category: "时尚风",
        dark: false,
        background: c(255, 253, 245),
        grid: c(247, 242, 214),
        text: c(74, 58, 12),
        line: c(156, 132, 54),
        link: c(202, 138, 4),
        accent: c(250, 204, 21),
        shape_fill: [
            c(254, 249, 195),
            c(255, 251, 235),
            c(253, 240, 138),
            c(255, 245, 200),
        ],
        shape_stroke: [
            c(202, 138, 4),
            c(234, 179, 8),
            c(161, 98, 7),
            c(217, 119, 6),
        ],
    },
    ArchTheme {
        id: "fashion-lilac",
        name: "丁香紫",
        category: "时尚风",
        dark: false,
        background: c(251, 250, 255),
        grid: c(233, 230, 248),
        text: c(52, 34, 88),
        line: c(126, 110, 172),
        link: c(139, 92, 246),
        accent: c(167, 139, 250),
        shape_fill: [
            c(237, 233, 254),
            c(245, 243, 255),
            c(224, 231, 255),
            c(243, 232, 255),
        ],
        shape_stroke: [
            c(139, 92, 246),
            c(167, 139, 250),
            c(99, 102, 241),
            c(192, 132, 252),
        ],
    },
    // ---- 简约风 ----
    ArchTheme {
        id: "minimal-white",
        name: "极简白",
        category: "简约风",
        dark: false,
        background: c(252, 252, 252),
        grid: c(235, 235, 235),
        text: c(24, 24, 27),
        line: c(82, 82, 91),
        link: c(24, 24, 27),
        accent: c(63, 63, 70),
        shape_fill: [
            c(244, 244, 245),
            c(250, 250, 250),
            c(228, 228, 231),
            c(244, 244, 245),
        ],
        shape_stroke: [
            c(24, 24, 27),
            c(82, 82, 91),
            c(63, 63, 70),
            c(113, 113, 122),
        ],
    },
    ArchTheme {
        id: "minimal-ink",
        name: "墨黑",
        category: "简约风",
        dark: true,
        background: c(24, 24, 27),
        grid: c(42, 42, 48),
        text: c(244, 244, 245),
        line: c(161, 161, 170),
        link: c(56, 189, 248),
        accent: c(244, 244, 245),
        shape_fill: [c(54, 54, 62), c(39, 39, 45), c(68, 68, 78), c(48, 48, 56)],
        shape_stroke: [
            c(244, 244, 245),
            c(161, 161, 170),
            c(212, 212, 216),
            c(228, 228, 231),
        ],
    },
    ArchTheme {
        id: "minimal-navy",
        name: "藏青",
        category: "简约风",
        dark: false,
        background: c(247, 249, 252),
        grid: c(226, 233, 242),
        text: c(23, 37, 64),
        line: c(72, 92, 128),
        link: c(30, 64, 120),
        accent: c(45, 86, 150),
        shape_fill: [
            c(219, 228, 242),
            c(232, 238, 248),
            c(204, 218, 238),
            c(224, 232, 244),
        ],
        shape_stroke: [
            c(30, 64, 120),
            c(72, 92, 128),
            c(45, 86, 150),
            c(58, 104, 166),
        ],
    },
    ArchTheme {
        id: "minimal-sand",
        name: "暖沙",
        category: "简约风",
        dark: false,
        background: c(252, 249, 244),
        grid: c(240, 233, 221),
        text: c(60, 46, 32),
        line: c(142, 118, 92),
        link: c(161, 98, 7),
        accent: c(180, 118, 44),
        shape_fill: [
            c(240, 230, 214),
            c(247, 240, 230),
            c(232, 219, 200),
            c(243, 233, 220),
        ],
        shape_stroke: [
            c(161, 98, 7),
            c(142, 118, 92),
            c(180, 118, 44),
            c(124, 92, 58),
        ],
    },
    ArchTheme {
        id: "minimal-forest",
        name: "森林",
        category: "简约风",
        dark: false,
        background: c(247, 251, 247),
        grid: c(225, 238, 225),
        text: c(26, 56, 34),
        line: c(82, 116, 88),
        link: c(22, 101, 52),
        accent: c(34, 130, 68),
        shape_fill: [
            c(220, 240, 222),
            c(235, 247, 236),
            c(202, 230, 206),
            c(224, 242, 228),
        ],
        shape_stroke: [
            c(22, 101, 52),
            c(34, 130, 68),
            c(74, 124, 78),
            c(46, 112, 60),
        ],
    },
    ArchTheme {
        id: "minimal-rose",
        name: "素玫瑰",
        category: "简约风",
        dark: false,
        background: c(252, 249, 250),
        grid: c(241, 229, 233),
        text: c(62, 40, 46),
        line: c(142, 112, 120),
        link: c(159, 18, 57),
        accent: c(190, 80, 110),
        shape_fill: [
            c(245, 229, 234),
            c(249, 239, 242),
            c(238, 216, 224),
            c(247, 232, 236),
        ],
        shape_stroke: [
            c(159, 18, 57),
            c(142, 112, 120),
            c(190, 80, 110),
            c(174, 90, 118),
        ],
    },
    // ---- 暗色系（归入相应分类） ----
    ArchTheme {
        id: "dark-night-blue",
        name: "暗夜蓝",
        category: "工程风",
        dark: true,
        background: c(15, 23, 42),
        grid: c(30, 41, 66),
        text: c(226, 232, 240),
        line: c(125, 150, 190),
        link: c(96, 165, 250),
        accent: c(59, 130, 246),
        shape_fill: [c(30, 58, 110), c(24, 46, 88), c(35, 68, 128), c(22, 52, 96)],
        shape_stroke: [
            c(96, 165, 250),
            c(59, 130, 246),
            c(129, 140, 248),
            c(56, 189, 248),
        ],
    },
    ArchTheme {
        id: "dark-violet",
        name: "暗夜紫",
        category: "时尚风",
        dark: true,
        background: c(26, 20, 46),
        grid: c(46, 36, 78),
        text: c(237, 233, 254),
        line: c(158, 136, 208),
        link: c(192, 132, 252),
        accent: c(168, 85, 247),
        shape_fill: [
            c(70, 42, 120),
            c(52, 34, 92),
            c(86, 52, 142),
            c(58, 38, 106),
        ],
        shape_stroke: [
            c(192, 132, 252),
            c(168, 85, 247),
            c(139, 92, 246),
            c(217, 70, 239),
        ],
    },
    ArchTheme {
        id: "dark-cyan",
        name: "暗夜青",
        category: "工程风",
        dark: true,
        background: c(10, 26, 36),
        grid: c(22, 44, 58),
        text: c(224, 242, 254),
        line: c(112, 162, 184),
        link: c(34, 211, 238),
        accent: c(6, 182, 212),
        shape_fill: [c(20, 62, 82), c(16, 50, 68), c(26, 78, 100), c(18, 58, 78)],
        shape_stroke: [
            c(34, 211, 238),
            c(6, 182, 212),
            c(56, 189, 248),
            c(45, 212, 191),
        ],
    },
    ArchTheme {
        id: "dark-rose",
        name: "暗夜粉",
        category: "时尚风",
        dark: true,
        background: c(34, 18, 30),
        grid: c(60, 32, 52),
        text: c(252, 231, 243),
        line: c(190, 136, 164),
        link: c(244, 114, 182),
        accent: c(236, 72, 153),
        shape_fill: [c(92, 34, 66), c(72, 28, 54), c(112, 40, 78), c(80, 30, 60)],
        shape_stroke: [
            c(244, 114, 182),
            c(236, 72, 153),
            c(232, 121, 249),
            c(251, 113, 133),
        ],
    },
    ArchTheme {
        id: "dark-neon",
        name: "荧光绿",
        category: "时尚风",
        dark: true,
        background: c(12, 24, 18),
        grid: c(26, 46, 36),
        text: c(236, 252, 203),
        line: c(132, 182, 132),
        link: c(163, 230, 53),
        accent: c(132, 204, 22),
        shape_fill: [c(36, 72, 42), c(28, 56, 34), c(46, 88, 50), c(32, 64, 40)],
        shape_stroke: [
            c(163, 230, 53),
            c(132, 204, 22),
            c(74, 222, 128),
            c(45, 212, 191),
        ],
    },
];

/// 全部内置主题。
pub fn arch_themes() -> &'static [ArchTheme] {
    THEMES
}

/// 按 id 查找内置主题。
pub fn arch_theme_by_id(id: &str) -> Option<&'static ArchTheme> {
    THEMES.iter().find(|t| t.id == id)
}
