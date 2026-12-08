use crate::prelude::*;
use super::*;


/// 基础思维导图的 12 种预设样式，顺序与参考图 4×3 网格一致。
/// 前 6 种双侧展开，后 6 种固定向右展开。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum BasicStyle {
    /// 实心卡片：中心与一级实色圆角卡，子主题纯文字，平滑曲线。
    Card,
    /// 锥形分支：空心中心，中心附近粗、向外收细的锥形长线，文字压线。
    /// 参考图的默认基础导图。
    #[default]
    TaperLine,
    /// 圆角托线：实心中心，文字配粗下划线，连线从顶/底边圆角折出。
    RoundRule,
    /// 斜线托线：实心中心，文字配粗下划线，从四角走尖角斜折线。
    SharpRule,
    /// 空心线框：中心、分支、子主题全部为白底彩边空心卡。
    HollowCards,
    /// 手绘椭圆：手绘锯齿椭圆块，子主题文字压线。
    SketchEllipse,
    /// 主干分支：中心向右接竖直主干，圆角折角进入各分支卡。
    SpineRight,
    /// 长线托线：四条线从中心右侧扇形散开，长横线上方压文字。
    LongLine,
    /// 胶囊分支：胶囊分支中心，四线汇聚于右端，子主题与短线共中线。
    CapsuleRight,
    /// 向右卡片：空心矩形中心，实色分支卡，子主题与短线共中线。
    CardRight,
    /// 笔刷：中心与分支卡为横向笔刷填充，带飞白条纹。
    BrushRight,
    /// 排线：中心与分支卡为细锯齿边 + 45° 斜排线填充。
    HatchRight,
}

impl BasicStyle {
    pub const ALL: [Self; 12] = [
        Self::Card,
        Self::TaperLine,
        Self::RoundRule,
        Self::SharpRule,
        Self::HollowCards,
        Self::SketchEllipse,
        Self::SpineRight,
        Self::LongLine,
        Self::CapsuleRight,
        Self::CardRight,
        Self::BrushRight,
        Self::HatchRight,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Card => "实心卡片",
            Self::TaperLine => "锥形分支",
            Self::RoundRule => "圆角托线",
            Self::SharpRule => "斜线托线",
            Self::HollowCards => "空心线框",
            Self::SketchEllipse => "手绘椭圆",
            Self::SpineRight => "主干分支",
            Self::LongLine => "长线托线",
            Self::CapsuleRight => "胶囊分支",
            Self::CardRight => "向右卡片",
            Self::BrushRight => "笔刷",
            Self::HatchRight => "排线",
        }
    }

    pub fn token(self) -> &'static str {
        match self {
            Self::Card => "basic-card",
            Self::TaperLine => "basic-branch",
            Self::RoundRule => "basic-sharp",
            Self::SharpRule => "basic-slant",
            Self::HollowCards => "basic-hollow",
            Self::SketchEllipse => "basic-sketch",
            Self::SpineRight => "basic-spine",
            Self::LongLine => "basic-curve-right",
            Self::CapsuleRight => "basic-hollow-right",
            Self::CardRight => "basic-card-right",
            Self::BrushRight => "basic-brush",
            Self::HatchRight => "basic-hatch",
        }
    }

    /// 解析 token；旧文档里的 `basic-ellipse` 也归到手绘椭圆。
    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "basic-card" => Self::Card,
            "basic-branch" => Self::TaperLine,
            "basic-sharp" => Self::RoundRule,
            "basic-slant" => Self::SharpRule,
            "basic-hollow" => Self::HollowCards,
            "basic-sketch" | "basic-ellipse" => Self::SketchEllipse,
            "basic-spine" => Self::SpineRight,
            "basic-curve-right" => Self::LongLine,
            "basic-hollow-right" => Self::CapsuleRight,
            "basic-card-right" => Self::CardRight,
            "basic-brush" => Self::BrushRight,
            "basic-hatch" => Self::HatchRight,
            _ => return None,
        })
    }

    /// 是否左右双侧展开（前 6 种）。
    pub fn two_sided(self) -> bool {
        matches!(
            self,
            Self::Card
                | Self::TaperLine
                | Self::RoundRule
                | Self::SharpRule
                | Self::HollowCards
                | Self::SketchEllipse
        )
    }
}

/// 括号图的三种基本样式：卡片、文字、手绘。
/// 三者的排布完全一致，只有节点形态、配色和连线笔触不同。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum BracketStyle {
    /// 卡片：中心与一级分支实色卡片，子主题浅色胶囊，彩色花括号。
    #[default]
    Card,
    /// 文字：中心双下划线，分支文字 + 彩色粗下划线，子主题纯文字。
    Text,
    /// 手绘：中心圆形、分支手绘卡片，白色斜线纹理与手绘花括号。
    Sketch,
}

/// 圆形图的三种样式：扇形放射 / 圆形花瓣 / 中心气泡。
/// 三者共用同一组高饱和配色，但几何结构完全不同。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum CircleStyle {
    /// 扇形放射图：中心白圆 + 环形扇区。
    #[default]
    Fan,
    /// 圆形图：粉色外圆 + 内部蜂窝排列的圆点，无中心。
    Circle,
    /// 气泡图：中心白圆 + 环形气泡 + 放射直线。
    Bubble,
}

impl CircleStyle {
    pub const ALL: [Self; 3] = [Self::Fan, Self::Circle, Self::Bubble];

    pub fn label(self) -> &'static str {
        match self {
            Self::Fan => "扇形放射",
            Self::Circle => "圆形",
            Self::Bubble => "气泡",
        }
    }

    pub fn token(self) -> &'static str {
        match self {
            Self::Fan => "circle-fan",
            Self::Circle => "circle",
            Self::Bubble => "circle-bubble",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "circle-fan" => Some(Self::Fan),
            "circle" => Some(Self::Circle),
            "circle-bubble" => Some(Self::Bubble),
            _ => None,
        }
    }
}

/// 矩阵图的三种样式：彩色转置 / 文字花括号 / 方框树形。
/// 三者的表格结构相同，只是行列方向、配色与细分主题的画法不同。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum MatrixStyle {
    /// 彩色转置：中心黑底，分支作列头（红/橙/绿），标签作行头，细分用花括号。
    #[default]
    Classic,
    /// 文字花括号：白底黑框，标签作列头，分支作行头，细分用红色花括号。
    Brace,
    /// 方框树形：白底黑框，标签作列头，分支作行头，细分用红色方框树形。
    Card,
}

impl MatrixStyle {
    pub const ALL: [Self; 3] = [Self::Classic, Self::Brace, Self::Card];

    pub fn label(self) -> &'static str {
        match self {
            Self::Classic => "彩色",
            Self::Brace => "花括号",
            Self::Card => "方框",
        }
    }

    pub fn token(self) -> &'static str {
        match self {
            Self::Classic => "matrix-classic",
            Self::Brace => "matrix-brace",
            Self::Card => "matrix-card",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "matrix-classic" => Some(Self::Classic),
            "matrix-brace" => Some(Self::Brace),
            "matrix-card" => Some(Self::Card),
            _ => None,
        }
    }

    /// 是否把一级分支放在列头（彩色版），否则标签放列头。
    pub fn transposed(self) -> bool {
        matches!(self, Self::Classic)
    }

    /// 细分主题是否用方框树形（否则用花括号）。
    pub fn card_subnodes(self) -> bool {
        matches!(self, Self::Card)
    }
}

impl BracketStyle {
    pub const ALL: [Self; 3] = [Self::Card, Self::Text, Self::Sketch];

    pub fn label(self) -> &'static str {
        match self {
            Self::Card => "卡片",
            Self::Text => "文字",
            Self::Sketch => "手绘",
        }
    }

    pub fn token(self) -> &'static str {
        match self {
            Self::Card => "bracket-card",
            Self::Text => "bracket-text",
            Self::Sketch => "bracket-sketch",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|b| b.token() == s)
    }

    /// 手绘样式：节点描边带抖动，并叠加白色斜线纹理。
    pub fn sketch(self) -> bool {
        matches!(self, Self::Sketch)
    }

    /// 文字样式：一级及更深节点不画底框，只画文字和下划线。
    pub fn text_nodes(self) -> bool {
        matches!(self, Self::Text)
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
    /// 树形表格：手绘黑板风，根在顶部，格子边框为手绘笔触。
    TreeTableSketch,
    /// 弧形分支：一级子节点成框，中心到子节点用弧线连接，同高时退化为直线。
    ArcFan,
    /// 基础思维导图：12 种预设样式。
    Basic(BasicStyle),
    /// 括号图：根在左，彩色花括号向右连接分支。
    Bracket(BracketStyle),
    /// 矩阵图：中心跨整行，分支与标签构成二维表格。
    Matrix(MatrixStyle),
    /// 圆形图：扇形放射 / 圆形花瓣 / 中心气泡。
    Circle(CircleStyle),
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
            "tree-table-sketch" => Some(Self::TreeTableSketch),
            "arc-fan" => Some(Self::ArcFan),
            s if s.starts_with("basic-") => BasicStyle::parse(s).map(Self::Basic),
            s if s.starts_with("bracket-") => BracketStyle::parse(s).map(Self::Bracket),
            s if s.starts_with("matrix-") => MatrixStyle::parse(s).map(Self::Matrix),
            "circle" => Some(Self::Circle(CircleStyle::Circle)),
            s if s.starts_with("circle-") => CircleStyle::parse(s).map(Self::Circle),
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
            Self::TreeTableSketch => "tree-table-sketch",
            Self::ArcFan => "arc-fan",
            Self::Basic(b) => b.token(),
            Self::Bracket(b) => b.token(),
            Self::Matrix(b) => b.token(),
            Self::Circle(b) => b.token(),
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

    /// 是否属于括号图的新版基本样式家族。
    pub fn is_bracket_style(self) -> bool {
        matches!(self, Self::Bracket(_))
    }

    /// 括号图的具体基本样式。
    pub fn bracket_style(self) -> Option<BracketStyle> {
        match self {
            Self::Bracket(b) => Some(b),
            _ => None,
        }
    }

    /// 是否属于圆形图家族。
    pub fn is_circle(self) -> bool {
        matches!(self, Self::Circle(_))
    }

    /// 圆形图的具体样式。
    pub fn circle_style(self) -> Option<CircleStyle> {
        match self {
            Self::Circle(b) => Some(b),
            _ => None,
        }
    }

    /// 是否属于矩阵图家族。
    pub fn is_matrix(self) -> bool {
        matches!(self, Self::Matrix(_))
    }

    /// 矩阵图的具体样式。
    pub fn matrix_style(self) -> Option<MatrixStyle> {
        match self {
            Self::Matrix(b) => Some(b),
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
