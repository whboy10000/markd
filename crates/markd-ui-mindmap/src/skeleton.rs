use crate::prelude::*;
use super::*;


/// 基础思维导图的 9 种预设样式。
/// 前 6 种双侧展开，后 3 种固定向右展开。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum BasicStyle {
    /// 经典卡片：中心与一级实色卡片，更深层浅色卡片，平滑曲线。
    #[default]
    Card,
    /// 分支曲线：中心白底彩边卡，其余文字 + 彩条，粗圆角主干分叉。
    BranchCurve,
    /// 直角分支：中心实色卡，其余文字 + 彩条，细直角折线。
    SharpBranch,
    /// 斜角分支：中心实色卡，其余文字 + 彩条，45°斜线后转水平。
    SlantBranch,
    /// 手绘卡片：白底彩边卡，平滑曲线，右上角手绘波浪。
    SketchCard,
    /// 椭圆放射：中心实色椭圆、一级实色胶囊，直线放射。
    EllipseFan,
    /// 向右卡片：根与一级实色卡，二级文字，短曲线 + 方括号连线。
    CardRight,
    /// 向右曲线：根实色卡，其余文字 + 彩条，平滑曲线。
    CurveRight,
    /// 向右空心：根白底彩边胶囊，其余文字 + 彩条，有机曲线。
    HollowRight,
}

impl BasicStyle {
    pub const ALL: [Self; 9] = [
        Self::Card,
        Self::BranchCurve,
        Self::SharpBranch,
        Self::SlantBranch,
        Self::SketchCard,
        Self::EllipseFan,
        Self::CardRight,
        Self::CurveRight,
        Self::HollowRight,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Card => "经典卡片",
            Self::BranchCurve => "分支曲线",
            Self::SharpBranch => "直角分支",
            Self::SlantBranch => "斜角分支",
            Self::SketchCard => "手绘卡片",
            Self::EllipseFan => "椭圆放射",
            Self::CardRight => "向右卡片",
            Self::CurveRight => "向右曲线",
            Self::HollowRight => "向右空心",
        }
    }

    pub fn token(self) -> &'static str {
        match self {
            Self::Card => "basic-card",
            Self::BranchCurve => "basic-branch",
            Self::SharpBranch => "basic-sharp",
            Self::SlantBranch => "basic-slant",
            Self::SketchCard => "basic-sketch",
            Self::EllipseFan => "basic-ellipse",
            Self::CardRight => "basic-card-right",
            Self::CurveRight => "basic-curve-right",
            Self::HollowRight => "basic-hollow-right",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|b| b.token() == s)
    }

    /// 是否左右双侧展开（前 6 种）。
    pub fn two_sided(self) -> bool {
        matches!(
            self,
            Self::Card
                | Self::BranchCurve
                | Self::SharpBranch
                | Self::SlantBranch
                | Self::SketchCard
                | Self::EllipseFan
        )
    }

    /// 一级及更深节点是否只显示文字 + 彩色下划线（不画底框）。
    pub fn text_nodes(self) -> bool {
        matches!(
            self,
            Self::BranchCurve
                | Self::SharpBranch
                | Self::SlantBranch
                | Self::CurveRight
                | Self::HollowRight
        )
    }

    /// 是否在画布右上角画两笔手绘波浪。
    pub fn sketch_mark(self) -> bool {
        matches!(self, Self::SketchCard | Self::EllipseFan)
    }
}

/// 骨架：决定整张导图的排布方式，「方向」只在逻辑图里生效。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum MindSkeleton {
    /// 基础逻辑图：中心主题向左右 / 单侧展开。
    #[default]
    Logic,
    /// 逻辑图：直线连接版本。
    LogicLine,
    /// 组织结构图：根在顶部，逐层向下展开。
    OrgDown,
    /// 组织结构图：根在底部，逐层向上展开。
    OrgUp,
    /// 组织结构图：根在左侧，逐层向右展开。
    OrgRight,
    /// 组织结构图：根在右侧，逐层向左展开。
    OrgLeft,
    /// 组织结构图：圆角主干。
    OrgRound,
    /// 组织结构图：双列（隐藏中心主题，一级分支并排作顶栏）。
    OrgDouble,
    /// 组织结构图：左对齐列表。
    OrgAlign,
    /// 组织结构图：分组。
    OrgGroup,
    /// 树形图：向右展开，折线连接。
    TreeRight,
    /// 树形图：向左展开。
    TreeLeft,
    /// 树形图：根在顶部向下展开。
    TreeDown,
    /// 树形图：根在底部向上展开。
    TreeUp,
    /// 树形图：双向展开。
    TreeBoth,
    /// 树形图：直线扇形。
    TreeFan,
    /// 鱼骨图：根在左，主刺向右。
    FishboneRight,
    /// 鱼骨图：根在右，主刺向左。
    FishboneLeft,
    /// 鱼骨图：多刺，子主题沿主刺分布。
    FishboneRib,
    /// 鱼骨图：鱼形轮廓（头 + 尾），根在左。
    FishboneFish,
    /// 鱼骨图：鱼形轮廓 + 多刺。
    FishboneFishRib,
    /// 鱼骨图：手绘尾部箭头。
    FishboneSketch,
    /// 时间轴：空心描边节点。
    TimelineDown,
    /// 时间轴：极简文字（无节点底框）。
    TimelineUp,
    /// 时间轴：经典卡片（实色节点）。
    TimelineRight,
    /// 时间轴：手绘（卡片 + 手绘符号）。
    TimelineLeft,
    /// 时间轴：圆形节点。
    TimelineCenter,
    /// 其他：中心放射。
    Radial,
    /// 其他：网络图。
    Network,
    /// 其他：星形。
    Star,
    /// 其他：中心思维导图。
    CenterMap,
    /// 括号图：根在左，括号向右。
    BracketRight,
    /// 括号图：根在右，括号向左。
    BracketLeft,
    /// 树形表格：根在顶部，逐行展开。
    TreeTableDown,
    /// 树形表格：根在左侧，逐行向右。
    TreeTableRight,
    /// 弧形分支：一级子节点成框，中心到子节点用弧线连接，同高时退化为直线。
    ArcFan,
    /// 基础思维导图：9 种预设样式。
    Basic(BasicStyle),
}

impl MindSkeleton {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "logic" => Some(Self::Logic),
            "logic-line" => Some(Self::LogicLine),
            "org" => Some(Self::OrgDown),
            "org-up" => Some(Self::OrgUp),
            "org-right" => Some(Self::OrgRight),
            "org-left" => Some(Self::OrgLeft),
            "org-round" => Some(Self::OrgRound),
            "org-double" => Some(Self::OrgDouble),
            "org-align" => Some(Self::OrgAlign),
            "org-group" => Some(Self::OrgGroup),
            "tree" => Some(Self::TreeRight),
            "tree-left" => Some(Self::TreeLeft),
            "tree-down" => Some(Self::TreeDown),
            "tree-up" => Some(Self::TreeUp),
            "tree-both" => Some(Self::TreeBoth),
            "tree-fan" => Some(Self::TreeFan),
            "fishbone" => Some(Self::FishboneRight),
            "fishbone-left" => Some(Self::FishboneLeft),
            "fishbone-rib" => Some(Self::FishboneRib),
            "fishbone-fish" => Some(Self::FishboneFish),
            "fishbone-fish-rib" => Some(Self::FishboneFishRib),
            "fishbone-sketch" => Some(Self::FishboneSketch),
            "timeline" => Some(Self::TimelineDown),
            "timeline-up" => Some(Self::TimelineUp),
            "timeline-right" => Some(Self::TimelineRight),
            "timeline-left" => Some(Self::TimelineLeft),
            "timeline-center" => Some(Self::TimelineCenter),
            "radial" => Some(Self::Radial),
            "network" => Some(Self::Network),
            "star" => Some(Self::Star),
            "center-map" => Some(Self::CenterMap),
            "bracket" => Some(Self::BracketRight),
            "bracket-left" => Some(Self::BracketLeft),
            "tree-table" => Some(Self::TreeTableDown),
            "tree-table-right" => Some(Self::TreeTableRight),
            "arc-fan" => Some(Self::ArcFan),
            s if s.starts_with("basic-") => BasicStyle::parse(s).map(Self::Basic),
            _ => None,
        }
    }

    pub fn token(self) -> &'static str {
        match self {
            Self::Logic => "logic",
            Self::LogicLine => "logic-line",
            Self::OrgDown => "org",
            Self::OrgUp => "org-up",
            Self::OrgRight => "org-right",
            Self::OrgLeft => "org-left",
            Self::OrgRound => "org-round",
            Self::OrgDouble => "org-double",
            Self::OrgAlign => "org-align",
            Self::OrgGroup => "org-group",
            Self::TreeRight => "tree",
            Self::TreeLeft => "tree-left",
            Self::TreeDown => "tree-down",
            Self::TreeUp => "tree-up",
            Self::TreeBoth => "tree-both",
            Self::TreeFan => "tree-fan",
            Self::FishboneRight => "fishbone",
            Self::FishboneLeft => "fishbone-left",
            Self::FishboneRib => "fishbone-rib",
            Self::FishboneFish => "fishbone-fish",
            Self::FishboneFishRib => "fishbone-fish-rib",
            Self::FishboneSketch => "fishbone-sketch",
            Self::TimelineDown => "timeline",
            Self::TimelineUp => "timeline-up",
            Self::TimelineRight => "timeline-right",
            Self::TimelineLeft => "timeline-left",
            Self::TimelineCenter => "timeline-center",
            Self::Radial => "radial",
            Self::Network => "network",
            Self::Star => "star",
            Self::CenterMap => "center-map",
            Self::BracketRight => "bracket",
            Self::BracketLeft => "bracket-left",
            Self::TreeTableDown => "tree-table",
            Self::TreeTableRight => "tree-table-right",
            Self::ArcFan => "arc-fan",
            Self::Basic(b) => b.token(),
        }
    }

    /// 层级轴是否竖直（组织结构 / 树形向下 / 树形表格）。
    pub fn vertical(self) -> bool {
        matches!(
            self,
            Self::OrgDown
                | Self::OrgUp
                | Self::OrgRound
                | Self::OrgDouble
                | Self::OrgAlign
                | Self::OrgGroup
                | Self::TreeDown
                | Self::TreeUp
                | Self::TreeTableDown
        )
    }

    /// 竖直布局里是否从根向上生长。
    pub fn upward(self) -> bool {
        matches!(self, Self::OrgUp | Self::TreeUp)
    }

    /// 水平布局里是否固定向左展开（忽略 style.dir）。
    pub fn fixed_left(self) -> bool {
        matches!(
            self,
            Self::OrgLeft | Self::TreeLeft | Self::FishboneLeft | Self::BracketLeft
        )
    }

    /// 是否属于时间轴家族（全部横向排布）。
    pub fn is_timeline(self) -> bool {
        matches!(
            self,
            Self::TimelineDown
                | Self::TimelineUp
                | Self::TimelineRight
                | Self::TimelineLeft
                | Self::TimelineCenter
        )
    }

    /// 时间轴：圆形节点样式。
    pub fn timeline_circle(self) -> bool {
        matches!(self, Self::TimelineCenter)
    }

    /// 时间轴：空心描边节点样式。
    pub fn timeline_outline(self) -> bool {
        matches!(self, Self::TimelineDown)
    }

    /// 时间轴：极简文字样式。
    pub fn timeline_text(self) -> bool {
        matches!(self, Self::TimelineUp)
    }

    /// 时间轴：手绘样式。
    pub fn timeline_sketch(self) -> bool {
        matches!(self, Self::TimelineLeft)
    }

    /// 是否属于鱼骨图家族。
    pub fn is_fishbone(self) -> bool {
        matches!(
            self,
            Self::FishboneRight
                | Self::FishboneLeft
                | Self::FishboneRib
                | Self::FishboneFish
                | Self::FishboneFishRib
                | Self::FishboneSketch
        )
    }

    /// 鱼形轮廓（头 + 尾）。
    pub fn fishbone_fish(self) -> bool {
        matches!(self, Self::FishboneFish | Self::FishboneFishRib)
    }

    /// 多刺：主刺上额外画短刺。
    pub fn fishbone_rib(self) -> bool {
        matches!(self, Self::FishboneRib | Self::FishboneFishRib)
    }

    /// 手绘尾部。
    pub fn fishbone_sketch(self) -> bool {
        matches!(self, Self::FishboneSketch)
    }

    /// 是否中心放射 / 网络 / 星形布局。
    pub fn radial(self) -> bool {
        matches!(self, Self::Radial | Self::Network | Self::Star)
    }

    /// 是否属于基础思维导图家族。
    pub fn is_basic(self) -> bool {
        matches!(self, Self::Basic(_))
    }

    /// 基础思维导图的具体样式。
    pub fn basic_style(self) -> Option<BasicStyle> {
        match self {
            Self::Basic(b) => Some(b),
            _ => None,
        }
    }

    /// 是否左右双侧展开。
    pub fn both_sides(self, dir: MindDir) -> bool {
        matches!(
            self,
            Self::TreeBoth | Self::CenterMap
        ) || matches!(
            self,
            Self::Basic(b) if b.two_sided()
        ) || (matches!(
            self,
            Self::Logic | Self::LogicLine | Self::ArcFan
        ) && dir == MindDir::Both)
    }
}
