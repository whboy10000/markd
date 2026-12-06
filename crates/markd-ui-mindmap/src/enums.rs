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
    /// 平滑曲线（默认，兼容旧文档）。
    #[default]
    Curve,
    /// 圆角折线。
    RoundElbow,
    /// 直角折线。
    SharpElbow,
    /// 圆角分支：主线靠近父节点处分叉。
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
            Self::RoundBranch => "圆角分支",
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

/// 分支连线的终点样式。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum MindEndpoint {
    #[default]
    None,
    Dot,
    Arrow,
}

impl MindEndpoint {
    pub const ALL: [Self; 3] = [Self::None, Self::Dot, Self::Arrow];

    pub fn label(self) -> &'static str {
        match self {
            Self::None => "无",
            Self::Dot => "圆点",
            Self::Arrow => "箭头",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "none" => Self::None,
            "dot" => Self::Dot,
            "arrow" => Self::Arrow,
            _ => return None,
        })
    }

    pub fn token(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Dot => "dot",
            Self::Arrow => "arrow",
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

/// 单个节点的样式覆盖：在节点样式里点选预设后只作用在选中的节点上。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MindNodeStyle {
    pub fill: Color32,
    pub border: Option<Color32>,
    pub border_width: f32,
    pub text_color: Option<Color32>,
    pub dashed: bool,
}

/// 两个节点之间的关联线：虚线曲线箭头，可带说明文字。
/// `from` / `to` 是节点在解析树里的下标，与 `@note` / `@frame` 一致。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MindRelation {
    pub from: usize,
    pub to: usize,
    pub label: String,
}

