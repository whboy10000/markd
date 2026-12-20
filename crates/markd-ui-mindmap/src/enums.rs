use crate::prelude::*;

/// 分支朝向。双侧布局把根的第一级子节点按奇偶分到左右两边。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum MindDir {
    #[default]
    Right,
    Left,
    Both,
}

impl MindDir {
    pub fn label(self) -> &'static str {
        match self {
            Self::Right => "向右",
            Self::Left => "向左",
            Self::Both => "双侧",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "right" => Some(Self::Right),
            "left" => Some(Self::Left),
            "both" => Some(Self::Both),
            _ => None,
        }
    }

    pub fn token(self) -> &'static str {
        match self {
            Self::Right => "right",
            Self::Left => "left",
            Self::Both => "both",
        }
    }
}

/// 连线类型：父子节点之间连线的走线形状。
/// 只作用于逻辑图骨架，其它骨架保持各自的固定走线。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum MindConnector {
    /// 平滑曲线。
    Curve,
    /// 圆角折线（默认分支）。
    #[default]
    RoundElbow,
    /// 直角折线。
    SharpElbow,
    /// 圆角托线：主线靠近父节点处分叉。
    RoundBranch,
    /// 曲线分支。
    CurveBranch,
    /// 直线分支。
    LineBranch,
}

impl MindConnector {
    /// 连线类型选择器里的顺序，和参考图逐行一一对应。
    pub const ALL: [Self; 6] = [
        Self::Curve,
        Self::RoundElbow,
        Self::SharpElbow,
        Self::RoundBranch,
        Self::CurveBranch,
        Self::LineBranch,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Curve => "曲线",
            Self::RoundElbow => "圆角折线",
            Self::SharpElbow => "直角折线",
            Self::RoundBranch => "圆角托线",
            Self::CurveBranch => "曲线分支",
            Self::LineBranch => "直线分支",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "curve" => Self::Curve,
            "round-elbow" => Self::RoundElbow,
            "sharp-elbow" => Self::SharpElbow,
            "round-branch" => Self::RoundBranch,
            "curve-branch" => Self::CurveBranch,
            "line-branch" => Self::LineBranch,
            _ => return None,
        })
    }

    pub fn token(self) -> &'static str {
        match self {
            Self::Curve => "curve",
            Self::RoundElbow => "round-elbow",
            Self::SharpElbow => "sharp-elbow",
            Self::RoundBranch => "round-branch",
            Self::CurveBranch => "curve-branch",
            Self::LineBranch => "line-branch",
        }
    }
}

/// 节点编号样式。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum MindNumbering {
    #[default]
    None,
    Arabic,
    Roman,
    LowerAlpha,
    UpperAlpha,
    Circled,
}

impl MindNumbering {
    pub const ALL: [Self; 6] = [
        Self::None,
        Self::Arabic,
        Self::Roman,
        Self::LowerAlpha,
        Self::UpperAlpha,
        Self::Circled,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::None => "无",
            Self::Arabic => "1, 2, 3, ...",
            Self::Roman => "I, II, III, ...",
            Self::LowerAlpha => "a, b, c, ...",
            Self::UpperAlpha => "A, B, C, ...",
            Self::Circled => "①, ②",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "none" => Self::None,
            "arabic" => Self::Arabic,
            "roman" => Self::Roman,
            "lower-alpha" => Self::LowerAlpha,
            "upper-alpha" => Self::UpperAlpha,
            "circled" => Self::Circled,
            _ => return None,
        })
    }

    pub fn token(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Arabic => "arabic",
            Self::Roman => "roman",
            Self::LowerAlpha => "lower-alpha",
            Self::UpperAlpha => "upper-alpha",
            Self::Circled => "circled",
        }
    }

    /// 第 n 个（从 1 开始）的编号文本。
    pub fn format(self, n: usize) -> String {
        match self {
            Self::None => String::new(),
            Self::Arabic => n.to_string(),
            Self::Roman => roman(n),
            Self::LowerAlpha => alpha(n, false),
            Self::UpperAlpha => alpha(n, true),
            Self::Circled => circled(n),
        }
    }
}

fn roman(mut n: usize) -> String {
    if n == 0 || n > 3999 {
        return n.to_string();
    }
    let table = [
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
    ];
    let mut out = String::new();
    for (v, s) in table {
        while n >= v {
            out.push_str(s);
            n -= v;
        }
    }
    out
}

fn alpha(mut n: usize, upper: bool) -> String {
    if n == 0 {
        return String::new();
    }
    let base = if upper { b'A' } else { b'a' } as usize;
    let mut chars = Vec::new();
    while n > 0 {
        n -= 1;
        chars.push((base + n % 26) as u8 as char);
        n /= 26;
    }
    chars.into_iter().rev().collect()
}

fn circled(n: usize) -> String {
    const CIRCLED: [char; 20] = [
        '①', '②', '③', '④', '⑤', '⑥', '⑦', '⑧', '⑨', '⑩', '⑪', '⑫', '⑬', '⑭', '⑮', '⑯', '⑰', '⑱',
        '⑲', '⑳',
    ];
    if (1..=20).contains(&n) {
        CIRCLED[n - 1].to_string()
    } else {
        format!("({n})")
    }
}

/// 编号作用到第几层。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum MindNumberingDepth {
    #[default]
    One,
    Two,
    Three,
}

impl MindNumberingDepth {
    pub const ALL: [Self; 3] = [Self::One, Self::Two, Self::Three];

    pub fn label(self) -> &'static str {
        match self {
            Self::One => "编号首层",
            Self::Two => "编号前两层",
            Self::Three => "编号前三层",
        }
    }

    pub fn levels(self) -> usize {
        match self {
            Self::One => 1,
            Self::Two => 2,
            Self::Three => 3,
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "one" => Self::One,
            "two" => Self::Two,
            "three" => Self::Three,
            _ => return None,
        })
    }

    pub fn token(self) -> &'static str {
        match self {
            Self::One => "one",
            Self::Two => "two",
            Self::Three => "three",
        }
    }
}

/// 线条类型：实线 / 虚线 / 手绘。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum MindLineStyle {
    #[default]
    Solid,
    Dashed,
    Sketch,
}

impl MindLineStyle {
    pub const ALL: [Self; 3] = [Self::Solid, Self::Dashed, Self::Sketch];

    pub fn label(self) -> &'static str {
        match self {
            Self::Solid => "实线",
            Self::Dashed => "虚线",
            Self::Sketch => "手绘",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "solid" => Self::Solid,
            "dashed" => Self::Dashed,
            "sketch" => Self::Sketch,
            _ => return None,
        })
    }

    pub fn token(self) -> &'static str {
        match self {
            Self::Solid => "solid",
            Self::Dashed => "dashed",
            Self::Sketch => "sketch",
        }
    }
}

/// 分支连线的终点样式。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum MindEndpoint {
    #[default]
    None,
    /// 空心箭头。
    ArrowOpen,
    /// 实心箭头（旧文档的 arrow）。
    ArrowFilled,
    Dot,
    /// 折角箭头。
    ArrowChevron,
    Square,
    Diamond,
    /// 三连箭头。
    ChevronTriple,
    /// 双箭头。
    DoubleArrow,
    /// 左向三角。
    TriLeft,
    /// 竖线。
    Bar,
    /// 小三角。
    TriSmall,
}

impl MindEndpoint {
    pub const ALL: [Self; 12] = [
        Self::None,
        Self::ArrowOpen,
        Self::ArrowFilled,
        Self::Dot,
        Self::ArrowChevron,
        Self::Square,
        Self::Diamond,
        Self::ChevronTriple,
        Self::DoubleArrow,
        Self::TriLeft,
        Self::Bar,
        Self::TriSmall,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::None => "无",
            Self::ArrowOpen => "空心箭头",
            Self::ArrowFilled => "实心箭头",
            Self::Dot => "圆点",
            Self::ArrowChevron => "折角箭头",
            Self::Square => "方块",
            Self::Diamond => "菱形",
            Self::ChevronTriple => "三连箭头",
            Self::DoubleArrow => "双箭头",
            Self::TriLeft => "左三角",
            Self::Bar => "竖线",
            Self::TriSmall => "小三角",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "none" => Self::None,
            "arrow-open" => Self::ArrowOpen,
            // 旧文档只有 arrow，统一落到实心箭头。
            "arrow" | "arrow-filled" => Self::ArrowFilled,
            "dot" => Self::Dot,
            "arrow-chevron" => Self::ArrowChevron,
            "square" => Self::Square,
            "diamond" => Self::Diamond,
            "chevron-triple" => Self::ChevronTriple,
            "double-arrow" => Self::DoubleArrow,
            "tri-left" => Self::TriLeft,
            "bar" => Self::Bar,
            "tri-small" => Self::TriSmall,
            _ => return None,
        })
    }

    pub fn token(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::ArrowOpen => "arrow-open",
            Self::ArrowFilled => "arrow",
            Self::Dot => "dot",
            Self::ArrowChevron => "arrow-chevron",
            Self::Square => "square",
            Self::Diamond => "diamond",
            Self::ChevronTriple => "chevron-triple",
            Self::DoubleArrow => "double-arrow",
            Self::TriLeft => "tri-left",
            Self::Bar => "bar",
            Self::TriSmall => "tri-small",
        }
    }
}

/// 边框类型：实线 / 虚线 / 点线 / 手绘实线 / 手绘虚线。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum MindBorderStyle {
    #[default]
    Solid,
    Dashed,
    Dotted,
    SolidSketch,
    DashedSketch,
}

impl MindBorderStyle {
    pub const ALL: [Self; 5] = [
        Self::Solid,
        Self::Dashed,
        Self::Dotted,
        Self::SolidSketch,
        Self::DashedSketch,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Solid => "实线",
            Self::Dashed => "虚线",
            Self::Dotted => "点线",
            Self::SolidSketch => "实线手绘",
            Self::DashedSketch => "虚线手绘",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "solid" => Self::Solid,
            "dashed" => Self::Dashed,
            "dotted" => Self::Dotted,
            "solid-sketch" => Self::SolidSketch,
            "dashed-sketch" => Self::DashedSketch,
            _ => return None,
        })
    }

    pub fn token(self) -> &'static str {
        match self {
            Self::Solid => "solid",
            Self::Dashed => "dashed",
            Self::Dotted => "dotted",
            Self::SolidSketch => "solid-sketch",
            Self::DashedSketch => "dashed-sketch",
        }
    }

    /// 是否属于虚线/点线一类的非实线边框。
    pub fn is_broken(self) -> bool {
        matches!(self, Self::Dashed | Self::Dotted | Self::DashedSketch)
    }
}

/// 图片节点默认显示区（逻辑像素，未乘 zoom）。
pub const MIND_NODE_IMAGE_W: f32 = 180.0;
pub const MIND_NODE_IMAGE_H: f32 = 130.0;

/// 单个节点的样式覆盖：在节点样式里点选预设后只作用在选中的节点上。
/// `image` 是节点内嵌图片来源：本地 `data:image/...;base64,...` 或图床 `http(s)://`。
#[derive(Clone, Debug, PartialEq)]
pub struct MindNodeStyle {
    pub fill: Color32,
    pub border: Option<Color32>,
    pub border_width: f32,
    pub text_color: Option<Color32>,
    pub dashed: bool,
    pub image: Option<String>,
}

/// 两个节点之间的关联线：虚线曲线箭头，可带说明文字。
/// `from` / `to` 是节点在解析树里的下标，与 `@note` / `@frame` 一致。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MindRelation {
    pub from: usize,
    pub to: usize,
    pub label: String,
}
