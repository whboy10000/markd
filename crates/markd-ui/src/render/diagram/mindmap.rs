//! 原生思维导图（```mindmap 围栏）。
//!
//! 正文是缩进大纲，样式指令写成 `@style` / `@pos` / `@watermark` 行，
//! 不再依赖 Mermaid 语法；旧文档里的 `%% markd-*` 仍可读取。
//!
//! 性能上的两个关键点：
//! 1. 布局只在源码/字体/主题变化时重算，且以「子树指纹」为单位缓存——改一个
//!    节点只重算它所在的分支，其它分支直接拿上一次的相对布局；
//! 2. 绘制直接走 `egui::Painter`，并按当前视口裁剪节点与连线。没有 Label/Button
//!    这些即时模式 Widget，也没有持续 `request_repaint`：静止时这一块不产生
//!    额外帧。

use super::*;
use egui::text::{LayoutJob, TextFormat};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;

/// 分支朝向。双侧布局把根的第一级子节点按奇偶分到左右两边。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub(crate) enum MindDir {
    #[default]
    Right,
    Left,
    Both,
}

impl MindDir {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Right => "向右",
            Self::Left => "向左",
            Self::Both => "双侧",
        }
    }

    fn parse(s: &str) -> Option<Self> {
        match s {
            "right" => Some(Self::Right),
            "left" => Some(Self::Left),
            "both" => Some(Self::Both),
            _ => None,
        }
    }

    fn token(self) -> &'static str {
        match self {
            Self::Right => "right",
            Self::Left => "left",
            Self::Both => "both",
        }
    }
}

/// 骨架：决定整张导图的排布方式，「方向」只在逻辑图里生效。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub(crate) enum MindSkeleton {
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
    /// 时间轴：从上往下。
    TimelineDown,
    /// 时间轴：从下往上。
    TimelineUp,
    /// 时间轴：向右。
    TimelineRight,
    /// 时间轴：向左。
    TimelineLeft,
    /// 时间轴：从中心向两侧。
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
}

impl MindSkeleton {
    fn parse(s: &str) -> Option<Self> {
        match s {
            "logic" => Some(Self::Logic),
            "logic-line" => Some(Self::LogicLine),
            "org" => Some(Self::OrgDown),
            "org-up" => Some(Self::OrgUp),
            "org-right" => Some(Self::OrgRight),
            "org-left" => Some(Self::OrgLeft),
            "tree" => Some(Self::TreeRight),
            "tree-left" => Some(Self::TreeLeft),
            "tree-down" => Some(Self::TreeDown),
            "tree-up" => Some(Self::TreeUp),
            "tree-both" => Some(Self::TreeBoth),
            "tree-fan" => Some(Self::TreeFan),
            "fishbone" => Some(Self::FishboneRight),
            "fishbone-left" => Some(Self::FishboneLeft),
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
            _ => None,
        }
    }

    fn token(self) -> &'static str {
        match self {
            Self::Logic => "logic",
            Self::LogicLine => "logic-line",
            Self::OrgDown => "org",
            Self::OrgUp => "org-up",
            Self::OrgRight => "org-right",
            Self::OrgLeft => "org-left",
            Self::TreeRight => "tree",
            Self::TreeLeft => "tree-left",
            Self::TreeDown => "tree-down",
            Self::TreeUp => "tree-up",
            Self::TreeBoth => "tree-both",
            Self::TreeFan => "tree-fan",
            Self::FishboneRight => "fishbone",
            Self::FishboneLeft => "fishbone-left",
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
        }
    }

    /// 层级轴是否竖直（组织结构 / 树形向下 / 时间轴 / 树形表格）。
    pub(crate) fn vertical(self) -> bool {
        matches!(
            self,
            Self::OrgDown
                | Self::OrgUp
                | Self::TreeDown
                | Self::TreeUp
                | Self::TimelineDown
                | Self::TimelineUp
                | Self::TreeTableDown
        )
    }

    /// 竖直布局里是否从根向上生长。
    pub(crate) fn upward(self) -> bool {
        matches!(self, Self::OrgUp | Self::TreeUp | Self::TimelineUp)
    }

    /// 水平布局里是否固定向左展开（忽略 style.dir）。
    pub(crate) fn fixed_left(self) -> bool {
        matches!(
            self,
            Self::OrgLeft
                | Self::TreeLeft
                | Self::FishboneLeft
                | Self::TimelineLeft
                | Self::BracketLeft
        )
    }

    /// 是否中心放射 / 网络 / 星形布局。
    pub(crate) fn radial(self) -> bool {
        matches!(self, Self::Radial | Self::Network | Self::Star)
    }

    /// 是否左右双侧展开。
    fn both_sides(self, dir: MindDir) -> bool {
        matches!(
            self,
            Self::TreeBoth | Self::TimelineCenter | Self::CenterMap
        ) || (matches!(self, Self::Logic | Self::LogicLine) && dir == MindDir::Both)
    }
}

/// 节点形状：覆盖参考图里的整组形状（基础框、双层框、线、几何图形、箭头、括号等）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub(crate) enum MindShape {
    /// 圆角矩形（默认，兼容旧的 `round`）。
    #[default]
    Round,
    /// 直角矩形（兼容旧的 `square`）。
    Square,
    Capsule,
    DoubleRect,
    DoubleRound,
    DoubleCapsule,
    Ellipse,
    Line,
    DoubleLine,
    Stack,
    Oval,
    Diamond,
    Parallelogram,
    Hexagon,
    Circle,
    Wave,
    ArcRect,
    Fold,
    Flag,
    Cloud,
    Gem,
    Drop,
    Heart,
    Tag,
    ArrowLeft,
    ArrowRight,
    Shield,
    Star,
    AngleBrackets,
    Braces,
    Quotes,
    Guillemets,
    Parens,
    SquareBrackets,
    CornerBrackets,
}

/// 形状的绘制类别：闭合轮廓 / 线条 / 括号 / 堆叠文档。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ShapeKind {
    Closed,
    Lines,
    Brackets,
    Stack,
}

impl MindShape {
    /// 形状选择器里的顺序，和参考图逐行一一对应。
    pub(crate) const ALL: [Self; 35] = [
        Self::Square,
        Self::Round,
        Self::Capsule,
        Self::DoubleRect,
        Self::DoubleRound,
        Self::DoubleCapsule,
        Self::Ellipse,
        Self::Line,
        Self::DoubleLine,
        Self::Stack,
        Self::Oval,
        Self::Diamond,
        Self::Parallelogram,
        Self::Hexagon,
        Self::Circle,
        Self::Wave,
        Self::ArcRect,
        Self::Fold,
        Self::Flag,
        Self::Cloud,
        Self::Gem,
        Self::Drop,
        Self::Heart,
        Self::Tag,
        Self::ArrowLeft,
        Self::ArrowRight,
        Self::Shield,
        Self::Star,
        Self::AngleBrackets,
        Self::Braces,
        Self::Quotes,
        Self::Guillemets,
        Self::Parens,
        Self::SquareBrackets,
        Self::CornerBrackets,
    ];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Round => "圆角矩形",
            Self::Square => "矩形",
            Self::Capsule => "胶囊",
            Self::DoubleRect => "双层矩形",
            Self::DoubleRound => "双层圆角",
            Self::DoubleCapsule => "双层胶囊",
            Self::Ellipse => "椭圆",
            Self::Line => "直线",
            Self::DoubleLine => "双线",
            Self::Stack => "文档",
            Self::Oval => "椭圆（宽）",
            Self::Diamond => "菱形",
            Self::Parallelogram => "平行四边形",
            Self::Hexagon => "六边形",
            Self::Circle => "圆形",
            Self::Wave => "弧形边",
            Self::ArcRect => "弧形矩形",
            Self::Fold => "折角",
            Self::Flag => "旗帜",
            Self::Cloud => "云朵",
            Self::Gem => "钻石",
            Self::Drop => "水滴",
            Self::Heart => "心形",
            Self::Tag => "标签",
            Self::ArrowLeft => "左箭头",
            Self::ArrowRight => "右箭头",
            Self::Shield => "盾牌",
            Self::Star => "星形",
            Self::AngleBrackets => "尖括号",
            Self::Braces => "大括号",
            Self::Quotes => "双引号",
            Self::Guillemets => "书名号",
            Self::Parens => "圆括号",
            Self::SquareBrackets => "方括号",
            Self::CornerBrackets => "直角括号",
        }
    }

    fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "round" => Self::Round,
            "square" => Self::Square,
            "capsule" => Self::Capsule,
            "double-rect" => Self::DoubleRect,
            "double-round" => Self::DoubleRound,
            "double-capsule" => Self::DoubleCapsule,
            "ellipse" => Self::Ellipse,
            "line" => Self::Line,
            "double-line" => Self::DoubleLine,
            "stack" => Self::Stack,
            "oval" => Self::Oval,
            "diamond" => Self::Diamond,
            "parallelogram" => Self::Parallelogram,
            "hexagon" => Self::Hexagon,
            "circle" => Self::Circle,
            "wave" => Self::Wave,
            "arc-rect" => Self::ArcRect,
            "fold" => Self::Fold,
            "flag" => Self::Flag,
            "cloud" => Self::Cloud,
            "gem" => Self::Gem,
            "drop" => Self::Drop,
            "heart" => Self::Heart,
            "tag" => Self::Tag,
            "arrow-left" => Self::ArrowLeft,
            "arrow-right" => Self::ArrowRight,
            "shield" => Self::Shield,
            "star" => Self::Star,
            "angle-brackets" => Self::AngleBrackets,
            "braces" => Self::Braces,
            "quotes" => Self::Quotes,
            "guillemets" => Self::Guillemets,
            "parens" => Self::Parens,
            "square-brackets" => Self::SquareBrackets,
            "corner-brackets" => Self::CornerBrackets,
            _ => return None,
        })
    }

    fn token(self) -> &'static str {
        match self {
            Self::Round => "round",
            Self::Square => "square",
            Self::Capsule => "capsule",
            Self::DoubleRect => "double-rect",
            Self::DoubleRound => "double-round",
            Self::DoubleCapsule => "double-capsule",
            Self::Ellipse => "ellipse",
            Self::Line => "line",
            Self::DoubleLine => "double-line",
            Self::Stack => "stack",
            Self::Oval => "oval",
            Self::Diamond => "diamond",
            Self::Parallelogram => "parallelogram",
            Self::Hexagon => "hexagon",
            Self::Circle => "circle",
            Self::Wave => "wave",
            Self::ArcRect => "arc-rect",
            Self::Fold => "fold",
            Self::Flag => "flag",
            Self::Cloud => "cloud",
            Self::Gem => "gem",
            Self::Drop => "drop",
            Self::Heart => "heart",
            Self::Tag => "tag",
            Self::ArrowLeft => "arrow-left",
            Self::ArrowRight => "arrow-right",
            Self::Shield => "shield",
            Self::Star => "star",
            Self::AngleBrackets => "angle-brackets",
            Self::Braces => "braces",
            Self::Quotes => "quotes",
            Self::Guillemets => "guillemets",
            Self::Parens => "parens",
            Self::SquareBrackets => "square-brackets",
            Self::CornerBrackets => "corner-brackets",
        }
    }

    fn kind(self) -> ShapeKind {
        match self {
            Self::Line | Self::DoubleLine => ShapeKind::Lines,
            Self::Stack => ShapeKind::Stack,
            Self::AngleBrackets
            | Self::Braces
            | Self::Quotes
            | Self::Guillemets
            | Self::Parens
            | Self::SquareBrackets
            | Self::CornerBrackets => ShapeKind::Brackets,
            _ => ShapeKind::Closed,
        }
    }

    fn is_double(self) -> bool {
        matches!(
            self,
            Self::DoubleRect | Self::DoubleRound | Self::DoubleCapsule
        )
    }

    /// 轮廓是否凸多边形。凹形状不能用带质心的扇形路径直接填充，
    /// 否则抗锯齿会在质心到首尾点的连线上「擦」出一个白色三角。
    fn is_convex(self) -> bool {
        !matches!(
            self,
            Self::Star
                | Self::Heart
                | Self::Cloud
                | Self::Flag
                | Self::Wave
                | Self::ArrowLeft
                | Self::ArrowRight
        )
    }

    /// 非矩形形状要给文字留更多余量，避免文字顶到斜边或弧线上。
    fn size_scale(self) -> (f32, f32) {
        match self {
            Self::Diamond
            | Self::Parallelogram
            | Self::Hexagon
            | Self::Tag
            | Self::ArrowLeft
            | Self::ArrowRight
            | Self::Gem
            | Self::Fold
            | Self::Shield => (1.32, 1.12),
            Self::Star => (1.45, 1.18),
            Self::Ellipse
            | Self::Oval
            | Self::Circle
            | Self::Cloud
            | Self::Heart
            | Self::Drop
            | Self::Wave
            | Self::ArcRect
            | Self::Flag => (1.22, 1.10),
            _ => (1.0, 1.0),
        }
    }

    /// 括号类形状文字两侧要画分隔符，多留一点水平空间。
    fn bracket_extra(self) -> f32 {
        if self.kind() == ShapeKind::Brackets {
            26.0
        } else {
            0.0
        }
    }

    /// 括号类形状：返回左右两侧要画的分隔符。
    fn brackets(self) -> Option<(&'static str, &'static str)> {
        Some(match self {
            Self::AngleBrackets => ("<", ">"),
            Self::Braces => ("{", "}"),
            Self::Quotes => ("“", "”"),
            Self::Guillemets => ("«", "»"),
            Self::Parens => ("(", ")"),
            Self::SquareBrackets => ("[", "]"),
            Self::CornerBrackets => ("「", "」"),
            _ => return None,
        })
    }

    /// 轮廓采样点（顺时针）。曲线形状用密集采样近似，填充和描边共用同一组点。
    fn points(self, r: Rect, zoom: f32, depth: usize) -> Vec<Pos2> {
        let (l, rt, t, b) = (r.left(), r.right(), r.top(), r.bottom());
        let (cx, cy) = (r.center().x, r.center().y);
        let (w, h) = (r.width(), r.height());
        match self {
            Self::Square | Self::DoubleRect => vec![
                egui::pos2(l, t),
                egui::pos2(rt, t),
                egui::pos2(rt, b),
                egui::pos2(l, b),
            ],
            Self::Round | Self::DoubleRound => {
                let rad = if depth == 0 { 10.0 * zoom } else { 7.0 * zoom };
                round_rect_points(r, rad)
            }
            Self::Capsule | Self::DoubleCapsule => round_rect_points(r, h / 2.0),
            Self::Ellipse | Self::Oval => ellipse_points(r, 48),
            Self::Circle => ellipse_points(r, 48),
            Self::Diamond => vec![
                egui::pos2(cx, t),
                egui::pos2(rt, cy),
                egui::pos2(cx, b),
                egui::pos2(l, cy),
            ],
            Self::Parallelogram => {
                let skew = w * 0.18;
                vec![
                    egui::pos2(l + skew, t),
                    egui::pos2(rt, t),
                    egui::pos2(rt - skew, b),
                    egui::pos2(l, b),
                ]
            }
            Self::Hexagon => {
                let inset = w * 0.22;
                vec![
                    egui::pos2(l + inset, t),
                    egui::pos2(rt - inset, t),
                    egui::pos2(rt, cy),
                    egui::pos2(rt - inset, b),
                    egui::pos2(l + inset, b),
                    egui::pos2(l, cy),
                ]
            }
            Self::Wave => {
                let mut pts = vec![egui::pos2(l, t), egui::pos2(rt, t)];
                quad_samples(
                    egui::pos2(rt, t),
                    egui::pos2(rt - w * 0.20, cy),
                    egui::pos2(rt, b),
                    8,
                    &mut pts,
                );
                pts.push(egui::pos2(l, b));
                quad_samples(
                    egui::pos2(l, b),
                    egui::pos2(l + w * 0.20, cy),
                    egui::pos2(l, t),
                    8,
                    &mut pts,
                );
                pts.pop();
                pts
            }
            Self::ArcRect => {
                let mut pts = Vec::new();
                quad_samples(
                    egui::pos2(l, t),
                    egui::pos2(cx, t - h * 0.10),
                    egui::pos2(rt, t),
                    8,
                    &mut pts,
                );
                quad_samples(
                    egui::pos2(rt, t),
                    egui::pos2(rt, cy),
                    egui::pos2(rt, b),
                    4,
                    &mut pts,
                );
                quad_samples(
                    egui::pos2(rt, b),
                    egui::pos2(cx, b + h * 0.10),
                    egui::pos2(l, b),
                    8,
                    &mut pts,
                );
                quad_samples(
                    egui::pos2(l, b),
                    egui::pos2(l, cy),
                    egui::pos2(l, t),
                    4,
                    &mut pts,
                );
                pts.pop();
                pts
            }
            Self::Fold => {
                let cut = w * 0.16;
                vec![
                    egui::pos2(l, t),
                    egui::pos2(rt - cut, t),
                    egui::pos2(rt, t + cut),
                    egui::pos2(rt, b),
                    egui::pos2(l, b),
                ]
            }
            Self::Flag => vec![
                egui::pos2(l, t),
                egui::pos2(rt, t),
                egui::pos2(rt, b),
                egui::pos2(l, b),
                egui::pos2(l + w * 0.18, cy),
            ],
            Self::Cloud => cloud_points(r),
            Self::Gem => vec![
                egui::pos2(l, t),
                egui::pos2(rt, t),
                egui::pos2(rt, t + h * 0.30),
                egui::pos2(cx, b),
                egui::pos2(l, t + h * 0.30),
            ],
            Self::Drop => drop_points(r),
            Self::Heart => heart_points(r),
            Self::Tag => {
                let tip = w * 0.18;
                vec![
                    egui::pos2(l, t),
                    egui::pos2(rt - tip, t),
                    egui::pos2(rt, cy),
                    egui::pos2(rt - tip, b),
                    egui::pos2(l, b),
                ]
            }
            Self::ArrowRight => {
                let head = rt - w * 0.28;
                let body = h * 0.30;
                vec![
                    egui::pos2(l, cy - body),
                    egui::pos2(head, cy - body),
                    egui::pos2(head, t),
                    egui::pos2(rt, cy),
                    egui::pos2(head, b),
                    egui::pos2(head, cy + body),
                    egui::pos2(l, cy + body),
                ]
            }
            Self::ArrowLeft => {
                let head = l + w * 0.28;
                let body = h * 0.30;
                vec![
                    egui::pos2(rt, cy - body),
                    egui::pos2(head, cy - body),
                    egui::pos2(head, t),
                    egui::pos2(l, cy),
                    egui::pos2(head, b),
                    egui::pos2(head, cy + body),
                    egui::pos2(rt, cy + body),
                ]
            }
            Self::Shield => vec![
                egui::pos2(l, t),
                egui::pos2(rt, t),
                egui::pos2(rt, b - h * 0.28),
                egui::pos2(cx, b),
                egui::pos2(l, b - h * 0.28),
            ],
            Self::Star => star_points(r),
            _ => vec![
                egui::pos2(l, t),
                egui::pos2(rt, t),
                egui::pos2(rt, b),
                egui::pos2(l, b),
            ],
        }
    }

    fn line_segments(self, r: Rect, zoom: f32) -> Vec<[Pos2; 2]> {
        let y = r.bottom() - 3.0 * zoom;
        let seg = |dy: f32| [egui::pos2(r.left(), y + dy), egui::pos2(r.right(), y + dy)];
        match self {
            Self::DoubleLine => vec![seg(-3.0 * zoom), seg(0.0)],
            _ => vec![seg(0.0)],
        }
    }
}

/// 内置配色方案。只影响思维导图自己，不改全局主题。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub(crate) enum MindThemeKind {
    #[default]
    Ocean,
    Retro,
    Vivid,
    Mono,
    Forest,
    Sunset,
    Contrast,
    Royal,
}

impl MindThemeKind {
    /// 与参考图顺序一致：第一行两套、第二行两套……共 8 套。
    pub(crate) const ALL: [Self; 8] = [
        Self::Retro,
        Self::Ocean,
        Self::Forest,
        Self::Mono,
        Self::Royal,
        Self::Sunset,
        Self::Vivid,
        Self::Contrast,
    ];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Retro => "复古彩虹",
            Self::Ocean => "经典推荐",
            Self::Forest => "柔和雅韵",
            Self::Mono => "简约商务",
            Self::Royal => "紫色国韵",
            Self::Sunset => "紫红瑰丽",
            Self::Vivid => "活力幻彩",
            Self::Contrast => "活力对撞",
        }
    }

    fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|t| t.token() == s)
    }

    fn token(self) -> &'static str {
        match self {
            Self::Ocean => "ocean",
            Self::Retro => "retro",
            Self::Vivid => "vivid",
            Self::Mono => "mono",
            Self::Forest => "forest",
            Self::Sunset => "sunset",
            Self::Contrast => "contrast",
            Self::Royal => "royal",
        }
    }

    /// 深色风格自带的画布底色；浅色风格返回 None，沿用用户当前的背景设置。
    pub(crate) fn canvas_bg(self) -> Option<Color32> {
        match self {
            Self::Retro => Some(Color32::from_rgb(250, 249, 245)),
            Self::Forest => Some(Color32::from_rgb(246, 248, 246)),
            Self::Vivid => Some(Color32::from_rgb(39, 28, 62)),
            Self::Contrast => Some(Color32::from_rgb(44, 46, 50)),
            _ => None,
        }
    }

    /// 0 = 中心主题，1..=6 = 六个一级分支。
    pub(crate) fn color(self, branch: usize, fallback: Color32) -> Color32 {
        let colors: &[(u8, u8, u8)] = match self {
            // 参考图：白底中心、彩色六分支。
            Self::Ocean => &[
                (255, 255, 255),
                (71, 155, 117),
                (26, 163, 149),
                (45, 122, 125),
                (250, 78, 81),
                (236, 147, 58),
                (250, 205, 70),
            ],
            // 米白底、柔和复古色。
            Self::Retro => &[
                (204, 118, 92),
                (226, 235, 219),
                (106, 145, 132),
                (222, 195, 108),
                (232, 239, 236),
                (184, 79, 61),
                (204, 118, 92),
            ],
            // 绿色中心 + 浅灰分支。
            Self::Forest => &[
                (113, 186, 146),
                (226, 233, 229),
                (214, 217, 215),
                (232, 232, 232),
                (208, 210, 208),
                (222, 224, 222),
                (240, 240, 240),
            ],
            // 蓝色中心 + 浅灰分支。
            Self::Mono => &[
                (41, 92, 216),
                (225, 229, 233),
                (209, 216, 230),
                (233, 236, 239),
                (217, 221, 226),
                (228, 231, 235),
                (240, 242, 245),
            ],
            // 深墨色中心 + 浅灰分支。
            Self::Royal => &[
                (37, 36, 61),
                (203, 203, 206),
                (215, 215, 218),
                (226, 226, 229),
                (208, 208, 211),
                (232, 232, 235),
                (240, 240, 242),
            ],
            // 深紫中心 + 紫色渐变分支。
            Self::Sunset => &[
                (50, 18, 111),
                (107, 13, 200),
                (150, 20, 190),
                (60, 60, 210),
                (70, 50, 210),
                (80, 40, 200),
                (160, 30, 200),
            ],
            // 深紫底、白色中心、彩色分支。
            Self::Vivid => &[
                (255, 255, 255),
                (65, 141, 206),
                (76, 175, 120),
                (90, 170, 220),
                (76, 175, 120),
                (56, 140, 200),
                (120, 100, 200),
            ],
            // 深灰底、橙色中心、浅灰分支。
            Self::Contrast => &[
                (240, 122, 32),
                (234, 235, 236),
                (212, 211, 211),
                (242, 242, 242),
                (222, 222, 222),
                (230, 230, 230),
                (245, 245, 245),
            ],
        };
        colors
            .get(branch % colors.len())
            .map(|&(r, g, b)| Color32::from_rgb(r, g, b))
            .unwrap_or(fallback)
    }
}

/// 思维导图可选字体。优先选用可免费商用的字体；系统没装时回退到正文字体。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub(crate) enum MindFont {
    #[default]
    System,
    SourceHanSans,
    SourceHanSerif,
    PuhuiTi,
    CangErYuMo,
    Beau,
    Bertha,
    Brela,
    SmileySans,
    LxgwWenKai,
    GlowSans,
    ChillRound,
    ZcoolKuaiLe,
}

impl MindFont {
    pub(crate) const ALL: [Self; 13] = [
        Self::System,
        Self::SourceHanSans,
        Self::SourceHanSerif,
        Self::PuhuiTi,
        Self::CangErYuMo,
        Self::Beau,
        Self::Bertha,
        Self::Brela,
        Self::SmileySans,
        Self::LxgwWenKai,
        Self::GlowSans,
        Self::ChillRound,
        Self::ZcoolKuaiLe,
    ];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::System => "系统默认",
            Self::SourceHanSans => "思源黑体",
            Self::SourceHanSerif => "思源宋体",
            Self::PuhuiTi => "阿里巴巴普惠体",
            Self::CangErYuMo => "苍耳与墨",
            Self::Beau => "Beau",
            Self::Bertha => "Bertha",
            Self::Brela => "Brela",
            Self::SmileySans => "得意黑",
            Self::LxgwWenKai => "霞鹜文楷",
            Self::GlowSans => "未来荧黑",
            Self::ChillRound => "寒蝉全圆体",
            Self::ZcoolKuaiLe => "站酷快乐体",
        }
    }

    fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|f| f.token() == s)
    }

    fn token(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::SourceHanSans => "source-sans",
            Self::SourceHanSerif => "source-serif",
            Self::PuhuiTi => "puhuiti",
            Self::CangErYuMo => "cangeryumo",
            Self::Beau => "beau",
            Self::Bertha => "bertha",
            Self::Brela => "brela",
            Self::SmileySans => "smiley",
            Self::LxgwWenKai => "lxgw",
            Self::GlowSans => "glow",
            Self::ChillRound => "chill",
            Self::ZcoolKuaiLe => "zcool",
        }
    }

    /// 字体族名，与 `markd-platform/src/fonts.rs` 注册的名字保持一致。
    pub(crate) fn family(self) -> FontFamily {
        match self {
            Self::System => FontFamily::Proportional,
            Self::SourceHanSans => FontFamily::Name("markd-mm-source-sans".into()),
            Self::SourceHanSerif => FontFamily::Name("markd-mm-source-serif".into()),
            Self::PuhuiTi => FontFamily::Name("markd-mm-puhuiti".into()),
            Self::CangErYuMo => FontFamily::Name("markd-mm-cangeryumo".into()),
            Self::Beau => FontFamily::Name("markd-mm-beau".into()),
            Self::Bertha => FontFamily::Name("markd-mm-bertha".into()),
            Self::Brela => FontFamily::Name("markd-mm-brela".into()),
            Self::SmileySans => FontFamily::Name("markd-mm-smiley".into()),
            Self::LxgwWenKai => FontFamily::Name("markd-mm-lxgw".into()),
            Self::GlowSans => FontFamily::Name("markd-mm-glow".into()),
            Self::ChillRound => FontFamily::Name("markd-mm-chill".into()),
            Self::ZcoolKuaiLe => FontFamily::Name("markd-mm-zcool".into()),
        }
    }
}

/// 思维导图样式，存在围栏里的 `@style ...` 指令行。
/// 旧文档的 `%% markd-style ...` 注释仍能读取，写回时统一成新格式。
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct MindStyle {
    pub(crate) skeleton: MindSkeleton,
    pub(crate) dir: MindDir,
    pub(crate) theme: MindThemeKind,
    pub(crate) bg: Option<Color32>,
    pub(crate) shape: MindShape,
    /// 思维导图专属字号；默认 16，「大字体」开关切到 20。
    pub(crate) font_size: u16,
    /// 节点字体族。
    pub(crate) font_family: MindFont,
    /// 主题样式覆盖项：不设时用内置配色/主题边框。
    pub(crate) fill: Option<Color32>,
    pub(crate) border: Option<Color32>,
    pub(crate) border_width: f32,
    pub(crate) line: Option<Color32>,
    pub(crate) line_width: f32,
    /// 字体族：默认正文字体 / 等宽字体。
    pub(crate) mono: bool,
    /// 节点文字的粗体 / 斜体 / 下划线。
    pub(crate) bold: bool,
    pub(crate) italic: bool,
    pub(crate) underline: bool,
    /// 所有节点文字统一覆盖的颜色；None 跟随主题。
    pub(crate) text_color: Option<Color32>,
    /// 节点边框用虚线（纸张/手绘风格）。
    pub(crate) dashed: bool,
    /// 画布水印文字；空串表示不画。
    pub(crate) watermark: String,
    /// 手动拖过的节点坐标（键为节点在大纲里的行号，值为画布内中心点）。
    /// 没在列表里的节点继续用自动布局。
    pub(crate) positions: Vec<(usize, Vec2)>,
    /// 摘要气泡：挂在某一行节点上，值为 (行号, 文字)。
    /// 渲染成节点右侧（左侧布局时在左侧）的大括号 + 彩色气泡。
    pub(crate) summaries: Vec<(usize, String)>,
    /// 外框：需要画虚线包围框的节点序号（解析树里的顺序）。
    pub(crate) frames: Vec<usize>,
    /// 标注气泡：节点序号 → 文字，画在节点上方的红色气泡里。
    pub(crate) annotations: Vec<(usize, String)>,
}

/// 圆角矩形轮廓采样点（顺时针，从右上角开始）。
fn round_rect_points(rect: Rect, radius: f32) -> Vec<Pos2> {
    let r = radius
        .max(0.0)
        .min(rect.width() / 2.0)
        .min(rect.height() / 2.0);
    if r <= 0.5 {
        return vec![
            rect.left_top(),
            rect.right_top(),
            rect.right_bottom(),
            rect.left_bottom(),
        ];
    }
    let mut pts = Vec::with_capacity(36);
    let corners = [
        (
            egui::pos2(rect.right() - r, rect.top() + r),
            -std::f32::consts::FRAC_PI_2,
            0.0,
        ),
        (
            egui::pos2(rect.right() - r, rect.bottom() - r),
            0.0,
            std::f32::consts::FRAC_PI_2,
        ),
        (
            egui::pos2(rect.left() + r, rect.bottom() - r),
            std::f32::consts::FRAC_PI_2,
            std::f32::consts::PI,
        ),
        (
            egui::pos2(rect.left() + r, rect.top() + r),
            std::f32::consts::PI,
            1.5 * std::f32::consts::PI,
        ),
    ];
    for (c, a0, a1) in corners {
        for i in 0..=8 {
            let t = a0 + (a1 - a0) * (i as f32 / 8.0);
            pts.push(egui::pos2(c.x + r * t.cos(), c.y + r * t.sin()));
        }
    }
    pts
}

/// 椭圆轮廓采样点。
fn ellipse_points(rect: Rect, steps: usize) -> Vec<Pos2> {
    let (cx, cy) = (rect.center().x, rect.center().y);
    let (rx, ry) = (rect.width() / 2.0, rect.height() / 2.0);
    (0..steps)
        .map(|i| {
            let a = std::f32::consts::TAU * i as f32 / steps as f32;
            egui::pos2(cx + rx * a.cos(), cy + ry * a.sin())
        })
        .collect()
}

/// 二次贝塞尔采样：追加除起点外的 n 个点，便于把曲线拼进多边形。
fn quad_samples(p0: Pos2, p1: Pos2, p2: Pos2, n: usize, out: &mut Vec<Pos2>) {
    for i in 1..=n {
        let t = i as f32 / n as f32;
        let u = 1.0 - t;
        out.push(egui::pos2(
            u * u * p0.x + 2.0 * u * t * p1.x + t * t * p2.x,
            u * u * p0.y + 2.0 * u * t * p1.y + t * t * p2.y,
        ));
    }
}

/// 云朵：带明显起伏的闭合轮廓，底部略压平。
fn cloud_points(rect: Rect) -> Vec<Pos2> {
    let (cx, cy) = (rect.center().x, rect.center().y);
    // 半径留出 14% 的起伏余量，云朵的鼓包不会超出节点矩形。
    let (rx, ry) = (rect.width() * 0.44, rect.height() * 0.44);
    let mut pts = Vec::with_capacity(48);
    for i in 0..48 {
        let a = std::f32::consts::TAU * i as f32 / 48.0;
        let bump = 1.0 + 0.14 * (6.0 * a).sin();
        let mut y = cy + ry * bump * a.sin();
        let floor = cy + ry * 0.95;
        if y > floor {
            y = floor + (y - floor) * 0.15;
        }
        pts.push(egui::pos2(cx + rx * bump * a.cos(), y));
    }
    pts
}

/// 水滴：顶部尖角 + 下方圆弧。
fn drop_points(rect: Rect) -> Vec<Pos2> {
    let (cx, b) = (rect.center().x, rect.bottom());
    let (rx, ry) = (rect.width() / 2.0, rect.height() * 0.45);
    let c = egui::pos2(cx, b - ry);
    let mut pts = vec![egui::pos2(cx, rect.top())];
    for i in 0..=24 {
        let a = (-25.0 + 230.0 * i as f32 / 24.0).to_radians();
        pts.push(egui::pos2(c.x + rx * a.cos(), c.y + ry * a.sin()));
    }
    pts
}

/// 心形：经典参数方程采样后映射到节点矩形。
fn heart_points(rect: Rect) -> Vec<Pos2> {
    let (cx, cy) = (rect.center().x, rect.center().y);
    (0..48)
        .map(|i| {
            let t = std::f32::consts::TAU * i as f32 / 48.0;
            let x = 16.0 * t.sin().powi(3);
            let y =
                -(13.0 * t.cos() - 5.0 * (2.0 * t).cos() - 2.0 * (3.0 * t).cos() - (4.0 * t).cos());
            egui::pos2(
                cx + x / 18.0 * rect.width() * 0.5,
                cy + y / 18.0 * rect.height() * 0.5,
            )
        })
        .collect()
}

/// 五角星：外顶点 / 内顶点交替。
fn star_points(rect: Rect) -> Vec<Pos2> {
    let (cx, cy) = (rect.center().x, rect.center().y);
    let (rx, ry) = (rect.width() / 2.0, rect.height() / 2.0);
    (0..10)
        .map(|i| {
            let a = -std::f32::consts::FRAC_PI_2 + std::f32::consts::PI * i as f32 / 5.0;
            let k = if i % 2 == 0 { 1.0 } else { 0.42 };
            egui::pos2(cx + rx * k * a.cos(), cy + ry * k * a.sin())
        })
        .collect()
}

/// 填充一个简单多边形。
///
/// 凸形状直接交给 `convex_polygon`，轮廓就是真实边界，抗锯齿不会跑到内部；
/// 凹形状用「质心三角形网格」填充，避免把质心插进路径后，质心到首尾点的
/// 两条连线被当成边界羽毛化，在节点上擦出一个白色三角形。
fn filled_polygon(points: &[Pos2], color: Color32, convex: bool) -> egui::Shape {
    if points.len() < 3 {
        return egui::Shape::Noop;
    }
    if convex {
        return egui::Shape::convex_polygon(points.to_vec(), color, Stroke::NONE);
    }
    let c = points.iter().fold(Vec2::ZERO, |a, p| a + p.to_vec2()) / points.len() as f32;
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(Pos2::new(c.x, c.y), color);
    for p in points {
        mesh.colored_vertex(*p, color);
    }
    let n = points.len() as u32;
    for i in 0..n {
        mesh.add_triangle(0, 1 + i, 1 + (i + 1) % n);
    }
    egui::Shape::mesh(mesh)
}

/// 沿任意闭合/开放折线画虚线。
fn paint_dashed_path(p: &egui::Painter, pts: &[Pos2], closed: bool, stroke: Stroke) {
    let dash = (6.0 + stroke.width * 1.2).max(3.0);
    let gap = (3.5 + stroke.width * 0.8).max(2.0);
    let mut drawing = true;
    let mut acc = 0.0_f32;
    let mut edges: Vec<(Pos2, Pos2)> = pts.windows(2).map(|w| (w[0], w[1])).collect();
    if closed && pts.len() > 2 {
        edges.push((pts[pts.len() - 1], pts[0]));
    }
    for (a, b) in edges {
        let total = (b - a).length();
        if total <= f32::EPSILON {
            continue;
        }
        let dir = (b - a) / total;
        let mut cur = a;
        let mut remain = total;
        while remain > 0.0 {
            let limit = if drawing { dash } else { gap };
            if acc + remain < limit {
                if drawing {
                    p.line_segment([cur, b], stroke);
                }
                acc += remain;
                break;
            }
            let step = limit - acc;
            let end = cur + dir * step;
            if drawing {
                p.line_segment([cur, end], stroke);
            }
            cur = end;
            remain -= step;
            acc = 0.0;
            drawing = !drawing;
        }
    }
}

/// 形状选择器里的迷你图标：只描边不填充，括号类直接画分隔符。
pub(crate) fn paint_shape_icon(
    p: &egui::Painter,
    shape: MindShape,
    rect: Rect,
    color: Color32,
    stroke_width: f32,
) {
    let stroke = Stroke::new(stroke_width, color);
    match shape.kind() {
        ShapeKind::Closed => {
            let pts = shape.points(rect, 1.0, 1);
            p.add(egui::epaint::PathShape {
                points: pts.clone(),
                closed: true,
                fill: Color32::TRANSPARENT,
                stroke: stroke.into(),
            });
            if shape.is_double() {
                let inset = 2.5_f32.min(rect.width() * 0.15);
                let inner = shape.points(rect.shrink(inset), 1.0, 1);
                p.add(egui::epaint::PathShape {
                    points: inner,
                    closed: true,
                    fill: Color32::TRANSPARENT,
                    stroke: Stroke::new((stroke_width * 0.75).max(0.6), color).into(),
                });
            }
        }
        ShapeKind::Lines => {
            for seg in shape.line_segments(rect, 1.0) {
                p.line_segment(seg, stroke);
            }
        }
        ShapeKind::Brackets => {
            if let Some((open, close)) = shape.brackets() {
                let font = egui::FontId::proportional(12.0);
                p.text(
                    egui::pos2(rect.left() + 1.0, rect.center().y),
                    egui::Align2::LEFT_CENTER,
                    open,
                    font.clone(),
                    color,
                );
                p.text(
                    egui::pos2(rect.right() - 1.0, rect.center().y),
                    egui::Align2::RIGHT_CENTER,
                    close,
                    font,
                    color,
                );
            }
        }
        ShapeKind::Stack => {
            let back = Rect::from_min_max(rect.min + egui::vec2(3.0, -3.0), rect.max);
            p.rect_stroke(back, 2.0, stroke, egui::StrokeKind::Inside);
            p.rect_stroke(rect.shrink(1.0), 2.0, stroke, egui::StrokeKind::Inside);
        }
    }
}

/// 画布上节点背景：按形状填充 + 描边，双层形状再补一圈内框。
fn paint_node_shape(
    p: &egui::Painter,
    style: &MindStyle,
    theme: &Theme,
    visual: &NodePaint,
    r: Rect,
    depth: usize,
    zoom: f32,
    selected: bool,
) {
    let shape = style.shape;
    let border = Stroke::new((visual.border_width * zoom).max(0.5), visual.border);
    let accent = Stroke::new((2.0 * zoom).max(1.4), theme.accent);
    match shape.kind() {
        ShapeKind::Brackets => {}
        ShapeKind::Lines => {
            for seg in shape.line_segments(r, zoom) {
                p.line_segment(seg, if selected { accent } else { border });
            }
        }
        ShapeKind::Stack => {
            let back = Rect::from_min_max(r.min + egui::vec2(4.0 * zoom, -4.0 * zoom), r.max);
            p.rect_filled(
                back.translate(egui::vec2(0.0, 1.2 * zoom)),
                3.0 * zoom,
                visual.shadow,
            );
            p.rect_filled(back, 3.0 * zoom, visual.fill.gamma_multiply(0.82));
            let back_stroke = if selected { accent } else { border };
            if selected || visual.border_width > 0.0 {
                p.rect_stroke(back, 3.0 * zoom, back_stroke, egui::StrokeKind::Inside);
            }
            p.rect_filled(
                r.translate(egui::vec2(0.0, 1.2 * zoom)),
                3.0 * zoom,
                visual.shadow,
            );
            p.rect_filled(r, 3.0 * zoom, visual.fill);
            if selected || visual.border_width > 0.0 {
                p.rect_stroke(
                    r,
                    3.0 * zoom,
                    if selected { accent } else { border },
                    egui::StrokeKind::Inside,
                );
            }
        }
        ShapeKind::Closed => {
            let pts = shape.points(r, zoom, depth);
            let convex = shape.is_convex();
            let shadow_pts: Vec<Pos2> = pts
                .iter()
                .map(|q| *q + egui::vec2(0.0, 1.6 * zoom))
                .collect();
            p.add(filled_polygon(&shadow_pts, visual.shadow, convex));
            p.add(filled_polygon(&pts, visual.fill, convex));
            if selected || visual.border_width > 0.0 {
                let stroke = if selected { accent } else { border };
                if style.dashed && !selected {
                    paint_dashed_path(p, &pts, true, stroke);
                } else {
                    p.add(egui::epaint::PathShape {
                        points: pts.clone(),
                        closed: true,
                        fill: Color32::TRANSPARENT,
                        stroke: stroke.into(),
                    });
                }
            }
            if shape.is_double() {
                let inner = shape.points(r.shrink((4.0 * zoom).max(2.0)), zoom, depth);
                p.add(egui::epaint::PathShape {
                    points: inner,
                    closed: true,
                    fill: Color32::TRANSPARENT,
                    stroke: Stroke::new((1.0 * zoom).max(0.6), visual.border).into(),
                });
            }
        }
    }
}

impl MindStyle {
    /// 某个节点的标注文字。
    pub(crate) fn annotation_of(&self, idx: usize) -> Option<&str> {
        self.annotations
            .iter()
            .find(|(i, _)| *i == idx)
            .map(|(_, t)| t.as_str())
    }

    /// 给节点设置标注；文字为空白则移除。
    pub(crate) fn set_annotation(&mut self, idx: usize, text: &str) {
        let text = text.trim();
        if text.is_empty() {
            self.annotations.retain(|(i, _)| *i != idx);
            return;
        }
        if let Some(entry) = self.annotations.iter_mut().find(|(i, _)| *i == idx) {
            entry.1 = text.to_string();
        } else {
            self.annotations.push((idx, text.to_string()));
        }
        self.annotations.sort_by_key(|(i, _)| *i);
    }

    /// 某个节点是否带外框。
    pub(crate) fn has_frame(&self, idx: usize) -> bool {
        self.frames.contains(&idx)
    }

    /// 给节点添加 / 取消外框。
    pub(crate) fn toggle_frame(&mut self, idx: usize) {
        if let Some(pos) = self.frames.iter().position(|i| *i == idx) {
            self.frames.remove(pos);
        } else {
            self.frames.push(idx);
            self.frames.sort_unstable();
        }
    }

    /// 某一行节点上的摘要文字。
    pub(crate) fn summary_of(&self, line: usize) -> Option<&str> {
        self.summaries
            .iter()
            .find(|(i, _)| *i == line)
            .map(|(_, t)| t.as_str())
    }

    /// 给某一行节点设置摘要；文字为空白则移除。
    pub(crate) fn set_summary(&mut self, line: usize, text: &str) {
        let text = text.trim();
        if text.is_empty() {
            self.summaries.retain(|(i, _)| *i != line);
            return;
        }
        if let Some(entry) = self.summaries.iter_mut().find(|(i, _)| *i == line) {
            entry.1 = text.to_string();
        } else {
            self.summaries.push((line, text.to_string()));
        }
        self.summaries.sort_by_key(|(i, _)| *i);
    }

    pub(crate) fn position_of(&self, line: usize) -> Option<Vec2> {
        self.positions
            .iter()
            .find(|(i, _)| *i == line)
            .map(|(_, p)| *p)
    }

    pub(crate) fn set_position(&mut self, line: usize, pos: Vec2) {
        if let Some(entry) = self.positions.iter_mut().find(|(i, _)| *i == line) {
            entry.1 = pos;
        } else {
            self.positions.push((line, pos));
        }
        self.positions.sort_by_key(|(i, _)| *i);
    }

    pub(crate) fn clear_positions(&mut self) {
        self.positions.clear();
    }
}

impl Default for MindStyle {
    fn default() -> Self {
        Self {
            // 新建思维导图默认双侧分支，中心主题落在画布正中。
            skeleton: MindSkeleton::Logic,
            dir: MindDir::Both,
            theme: MindThemeKind::Ocean,
            bg: None,
            shape: MindShape::Round,
            font_size: 16,
            font_family: MindFont::System,
            fill: None,
            border: None,
            border_width: 1.2,
            line: None,
            line_width: 1.4,
            mono: false,
            bold: false,
            italic: false,
            underline: false,
            text_color: None,
            dashed: false,
            watermark: String::new(),
            positions: Vec::new(),
            summaries: Vec::new(),
            frames: Vec::new(),
            annotations: Vec::new(),
        }
    }
}

// 原生思维导图的指令行：`@style key=value …`，不再使用 Mermaid 的 `%%` 注释。
// 旧文档里的 `%% markd-*` 仍能读取，写回时统一转换成新格式。
const STYLE_PREFIX: &str = "@style";
const POS_PREFIX: &str = "@pos";
const WATERMARK_PREFIX: &str = "@watermark";
const SUMMARY_PREFIX: &str = "@summary";
const FRAME_PREFIX: &str = "@frame";
const ANNOTATION_PREFIX: &str = "@note";
const LEGACY_STYLE_PREFIX: &str = "%% markd-style";
const LEGACY_POS_PREFIX: &str = "%% markd-pos";
const LEGACY_WATERMARK_PREFIX: &str = "%% markd-watermark";

fn hex_color(s: &str) -> Option<Color32> {
    let s = s.trim().trim_start_matches('#');
    if s.len() != 6 {
        return None;
    }
    let r = u8::from_str_radix(&s[0..2], 16).ok()?;
    let g = u8::from_str_radix(&s[2..4], 16).ok()?;
    let b = u8::from_str_radix(&s[4..6], 16).ok()?;
    Some(Color32::from_rgb(r, g, b))
}

fn color_hex(c: Color32) -> String {
    format!("#{:02x}{:02x}{:02x}", c.r(), c.g(), c.b())
}

fn luminance(c: Color32) -> f32 {
    (c.r() as f32 * 0.299 + c.g() as f32 * 0.587 + c.b() as f32 * 0.114) / 255.0
}

/// 深背景下把节点文字翻白，避免换了背景色后字和底糊在一起。
fn mind_text_color(bg: Option<Color32>, base: Color32) -> Color32 {
    match bg {
        Some(c) if luminance(c) < 0.45 => Color32::WHITE,
        _ => base,
    }
}

/// 节点字号随层级略微收缩：中心主题最大，一级分支次之。
fn node_font_scale(depth: usize) -> f32 {
    match depth {
        0 => 1.18,
        1 => 1.02,
        _ => 1.0,
    }
}

/// 只有中心主题默认加粗；分支保持常规字重，避免整张图字太重。
fn node_font_family(style: &MindStyle, depth: usize) -> FontFamily {
    let bold = style.bold || depth == 0;
    if style.mono {
        return if bold {
            FontFamily::Name("markd-code-bold".into())
        } else {
            FontFamily::Monospace
        };
    }
    if style.font_family == MindFont::System {
        if bold {
            FontFamily::Name("markd-bold".into())
        } else {
            FontFamily::Proportional
        }
    } else {
        // 自定义字体没有单独的粗体文件时，直接用该字族，避免回退到默认字体。
        style.font_family.family()
    }
}

/// 节点内边距：中心主题最舒展，深层节点更紧凑。
fn node_padding(depth: usize, zoom: f32) -> (f32, f32) {
    let (x, y) = match depth {
        0 => (32.0, 17.0),
        1 => (22.0, 11.0),
        _ => (18.0, 9.0),
    };
    (x * zoom, y * zoom)
}

/// 排版时文字用 Placeholder，真正颜色在绘制阶段按节点底色决定。
fn text_color_for_placeholder(style: &MindStyle, theme: &Theme) -> Color32 {
    style.text_color.unwrap_or(theme.text)
}

fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let f = |x: u8, y: u8| (x as f32 * (1.0 - t) + y as f32 * t).round() as u8;
    Color32::from_rgb(f(a.r(), b.r()), f(a.g(), b.g()), f(a.b(), b.b()))
}

fn darken(c: Color32, t: f32) -> Color32 {
    mix(c, Color32::BLACK, t)
}

/// 按底色亮度选黑字或白字，保证任何主题下都有足够对比度。
fn contrast_text(fill: Color32) -> Color32 {
    if luminance(fill) < 0.6 {
        Color32::WHITE
    } else {
        Color32::from_rgb(47, 54, 66)
    }
}

/// 一个节点最终要画成什么样：填充、描边、文字与水印都由它统一决定。
struct NodePaint {
    fill: Color32,
    border: Color32,
    border_width: f32,
    text: Color32,
    shadow: Color32,
}

fn node_paint(style: &MindStyle, theme: &Theme, meta: &NodeMeta) -> NodePaint {
    let branch = style
        .theme
        .color(meta.branch, palette_color(theme, meta.branch));
    let canvas = style.bg.unwrap_or(Color32::WHITE);
    // 参考 MindMaster：只有中心主题用实色，其余分支是白卡片 + 浅灰描边，
    // 层次靠留白和连线表达，不靠大块颜色堆叠。
    let card = if luminance(canvas) < 0.5 {
        mix(canvas, Color32::WHITE, 0.08)
    } else {
        Color32::WHITE
    };
    let card_border = mix(card, theme.text, 0.16);
    let (fill, border, text) = if let Some(fill) = style.fill {
        (
            fill,
            style.border.unwrap_or_else(|| darken(fill, 0.22)),
            style.text_color.unwrap_or_else(|| contrast_text(fill)),
        )
    } else if meta.depth == 0 {
        (
            branch,
            style.border.unwrap_or_else(|| {
                if luminance(branch) > 0.85 {
                    mix(branch, theme.text, 0.45)
                } else {
                    darken(branch, 0.12)
                }
            }),
            style.text_color.unwrap_or_else(|| contrast_text(branch)),
        )
    } else if meta.depth == 1 {
        // 一级分支直接使用配色方案里的颜色，和风格预览卡片一一对应。
        (
            branch,
            style.border.unwrap_or_else(|| darken(branch, 0.12)),
            style.text_color.unwrap_or_else(|| contrast_text(branch)),
        )
    } else {
        (
            card,
            style.border.unwrap_or(card_border),
            style.text_color.unwrap_or_else(|| contrast_text(card)),
        )
    };
    let root_light = meta.depth == 0 && luminance(branch) > 0.85;
    NodePaint {
        fill,
        border,
        border_width: if meta.depth == 0 {
            if root_light {
                style.border_width.max(1.0)
            } else {
                0.0
            }
        } else {
            style.border_width
        },
        text,
        shadow: Color32::from_black_alpha(if meta.depth == 0 { 44 } else { 22 }),
    }
}

/// 读取样式注释；没写或写错就回落到默认值，绝不让一条坏注释毁掉渲染。
pub(crate) fn parse_mind_style(code: &str) -> MindStyle {
    let mut style = MindStyle::default();
    for line in code.lines() {
        let line = line.trim();
        if let Some(rest) = line
            .strip_prefix(POS_PREFIX)
            .or_else(|| line.strip_prefix(LEGACY_POS_PREFIX))
        {
            for part in rest.split_whitespace() {
                let Some((key, value)) = part.split_once('=') else {
                    continue;
                };
                let Ok(idx) = key.parse::<usize>() else {
                    continue;
                };
                let mut xy = value.split(',');
                let (Some(x), Some(y)) = (xy.next(), xy.next()) else {
                    continue;
                };
                if let (Ok(x), Ok(y)) = (x.parse::<f32>(), y.parse::<f32>()) {
                    style.set_position(idx, Vec2::new(x, y));
                }
            }
            continue;
        }
        if let Some(rest) = line.strip_prefix(ANNOTATION_PREFIX) {
            let mut parts = rest.trim_start().splitn(2, char::is_whitespace);
            if let (Some(idx), Some(text)) = (parts.next(), parts.next())
                && let Ok(idx) = idx.parse::<usize>()
            {
                let text = text.trim();
                if !text.is_empty() {
                    style.set_annotation(idx, text);
                }
            }
            continue;
        }
        if let Some(rest) = line.strip_prefix(FRAME_PREFIX) {
            for part in rest.split_whitespace() {
                if let Ok(idx) = part.parse::<usize>()
                    && !style.frames.contains(&idx)
                {
                    style.frames.push(idx);
                }
            }
            style.frames.sort_unstable();
            continue;
        }
        if let Some(rest) = line.strip_prefix(SUMMARY_PREFIX) {
            let mut parts = rest.trim_start().splitn(2, char::is_whitespace);
            if let (Some(idx), Some(text)) = (parts.next(), parts.next())
                && let Ok(idx) = idx.parse::<usize>()
            {
                let text = text.trim();
                if !text.is_empty() {
                    style.set_summary(idx, text);
                }
            }
            continue;
        }
        if let Some(rest) = line
            .strip_prefix(WATERMARK_PREFIX)
            .or_else(|| line.strip_prefix(LEGACY_WATERMARK_PREFIX))
        {
            style.watermark = rest.trim_start().to_string();
            continue;
        }
        let Some(rest) = line
            .strip_prefix(STYLE_PREFIX)
            .or_else(|| line.strip_prefix(LEGACY_STYLE_PREFIX))
        else {
            continue;
        };
        for part in rest.split_whitespace() {
            let Some((key, value)) = part.split_once('=') else {
                continue;
            };
            match key {
                "layout" => style.dir = MindDir::parse(value).unwrap_or(style.dir),
                "skeleton" => style.skeleton = MindSkeleton::parse(value).unwrap_or(style.skeleton),
                "theme" => style.theme = MindThemeKind::parse(value).unwrap_or(style.theme),
                "shape" => style.shape = MindShape::parse(value).unwrap_or(style.shape),
                "bg" => style.bg = hex_color(value).or(style.bg),
                "font" => {
                    if let Ok(size) = value.parse::<u16>()
                        && (10..=32).contains(&size)
                    {
                        style.font_size = size;
                    }
                }
                "family" => {
                    style.font_family = MindFont::parse(value).unwrap_or(style.font_family);
                }
                "fill" => style.fill = hex_color(value).or(style.fill),
                "border" => style.border = hex_color(value).or(style.border),
                "line" => style.line = hex_color(value).or(style.line),
                "bw" => {
                    if let Ok(w) = value.parse::<f32>()
                        && (0.0..=8.0).contains(&w)
                    {
                        style.border_width = w;
                    }
                }
                "lw" => {
                    if let Ok(w) = value.parse::<f32>()
                        && (0.0..=8.0).contains(&w)
                    {
                        style.line_width = w;
                    }
                }
                "mono" => style.mono = value != "0",
                "bold" => style.bold = value != "0",
                "italic" => style.italic = value != "0",
                "underline" => style.underline = value != "0",
                "dashed" => style.dashed = value != "0",
                "color" => style.text_color = hex_color(value).or(style.text_color),
                _ => {}
            }
        }
    }
    style
}

/// 把样式写回围栏：替换已有的 markd-style 行，没有就插在 `mindmap` 头行之后。
/// 其它 `%%` 注释和所有节点行原样保留。
pub(crate) fn with_mind_style(code: &str, style: &MindStyle) -> String {
    let hex = |c: Option<Color32>| c.map(color_hex).unwrap_or_else(|| "none".to_string());
    let mut line = format!(
        "{} layout={} theme={} shape={} bg={} font={} fill={} border={} bw={} line={} lw={}",
        STYLE_PREFIX,
        style.dir.token(),
        style.theme.token(),
        style.shape.token(),
        hex(style.bg),
        style.font_size,
        hex(style.fill),
        hex(style.border),
        style.border_width,
        hex(style.line),
        style.line_width,
    );
    // 骨架与默认逻辑图不同时才写入，旧文档保持原来的一行。
    if style.skeleton != MindSkeleton::Logic {
        line.push_str(&format!(" skeleton={}", style.skeleton.token()));
    }
    // 非默认字体才写入，旧文档保持干净。
    if style.font_family != MindFont::System {
        line.push_str(&format!(" family={}", style.font_family.token()));
    }
    // 新字段只在与默认值不同时追加，旧文档写回后仍是原来的干净一行。
    for (on, key) in [
        (style.mono, "mono"),
        (style.bold, "bold"),
        (style.italic, "italic"),
        (style.underline, "underline"),
        (style.dashed, "dashed"),
    ] {
        if on {
            line.push(' ');
            line.push_str(key);
            line.push_str("=1");
        }
    }
    if let Some(c) = style.text_color {
        line.push_str(&format!(" color={}", color_hex(c)));
    }
    let mut lines: Vec<String> = code
        .lines()
        .filter(|l| {
            let t = l.trim_start();
            !t.starts_with(STYLE_PREFIX)
                && !t.starts_with(POS_PREFIX)
                && !t.starts_with(WATERMARK_PREFIX)
                && !t.starts_with(SUMMARY_PREFIX)
                && !t.starts_with(FRAME_PREFIX)
                && !t.starts_with(ANNOTATION_PREFIX)
                && !t.starts_with(LEGACY_STYLE_PREFIX)
                && !t.starts_with(LEGACY_POS_PREFIX)
                && !t.starts_with(LEGACY_WATERMARK_PREFIX)
        })
        .map(str::to_string)
        .collect();
    // 原生格式不再需要 `mindmap` 头行，指令行直接放在最前面。
    lines.insert(0, line);
    let mut next = 1;
    if !style.positions.is_empty() {
        let pos_line = format!(
            "{} {}",
            POS_PREFIX,
            style
                .positions
                .iter()
                .map(|(i, p)| format!("{i}={:.1},{:.1}", p.x, p.y))
                .collect::<Vec<_>>()
                .join(" ")
        );
        lines.insert(next, pos_line);
        next += 1;
    }
    let watermark = style.watermark.trim();
    if !watermark.is_empty() {
        lines.insert(next, format!("{WATERMARK_PREFIX} {watermark}"));
        next += 1;
    }
    for (line_no, text) in &style.summaries {
        lines.insert(next, format!("{SUMMARY_PREFIX} {line_no} {text}"));
        next += 1;
    }
    if !style.frames.is_empty() {
        lines.insert(
            next,
            format!(
                "{} {}",
                FRAME_PREFIX,
                style
                    .frames
                    .iter()
                    .map(|i| i.to_string())
                    .collect::<Vec<_>>()
                    .join(" ")
            ),
        );
        next += 1;
    }
    for (idx, text) in &style.annotations {
        lines.insert(next, format!("{ANNOTATION_PREFIX} {idx} {text}"));
        next += 1;
    }
    lines.join("\n")
}

/// 一个节点的解析结果。`line` 是它在源码里的行号，插入弹窗用它把预览点选
/// 映射回大纲编辑器里的那一行。
#[derive(Clone, Debug)]
pub(crate) struct MindNode {
    pub(crate) label: String,
    pub(crate) depth: usize,
    pub(crate) parent: Option<usize>,
    pub(crate) branch: usize,
    pub(crate) line: usize,
}

fn mindmap_label(line: &str) -> String {
    let l = line.trim();
    if let Some(i) = l.find("((")
        && let Some(j) = l[i + 2..].find("))")
    {
        return l[i + 2..i + 2 + j].trim().to_string();
    }
    for (open, close) in [('[', ']'), ('(', ')'), ('{', '}')] {
        if let Some(i) = l.find(open) {
            let rest = &l[i + 1..];
            if let Some(j) = rest.rfind(close) {
                return rest[..j].trim().trim_matches('"').to_string();
            }
        }
    }
    l.trim_matches('"').to_string()
}

/// 按缩进建树：缩进更深的行是上一行的子节点。
pub(crate) fn parse_mindmap(code: &str) -> Vec<MindNode> {
    let mut nodes: Vec<MindNode> = Vec::new();
    let mut stack: Vec<(usize, usize)> = Vec::new();
    for (line_no, raw) in code.lines().enumerate() {
        let trimmed = raw.trim();
        if trimmed.is_empty()
            || trimmed.starts_with("%%")
            || trimmed.starts_with('@')
            || trimmed.eq_ignore_ascii_case("mindmap")
        {
            continue;
        }
        let indent: usize = raw
            .chars()
            .take_while(|c| *c == ' ' || *c == '\t')
            .map(|c| if c == '\t' { 4 } else { 1 })
            .sum();
        while stack.last().is_some_and(|(i, _)| *i >= indent) {
            stack.pop();
        }
        let parent = stack.last().map(|&(_, idx)| idx);
        let branch = match parent {
            None => nodes.len(),
            Some(p) if nodes[p].parent.is_none() => nodes.len(),
            Some(p) => nodes[p].branch,
        };
        nodes.push(MindNode {
            label: mindmap_label(trimmed),
            depth: stack.len(),
            parent,
            branch,
            line: line_no,
        });
        stack.push((indent, nodes.len() - 1));
    }
    nodes
}

/// 子树布局：条目是 (节点下标, 相对子树根中心的 y)，轮廓是每一层的上下边界。
/// 同一指纹的子树（文字、高度、所有孩子都没变）直接复用，这就是增量布局。
#[derive(Clone, Debug)]
struct SubtreeLayout {
    entries: Vec<(usize, f32)>,
    contours: Vec<(f32, f32)>,
}

#[derive(Clone, Copy, Debug)]
struct NodeMeta {
    parent: Option<usize>,
    branch: usize,
    line: usize,
    /// 缩进层级：0 = 中心主题，1 = 一级分支，其余为子节点。
    depth: usize,
    /// -1 = 画在根节点左侧，1 = 右侧。
    side: i8,
}

#[derive(Clone, Debug)]
pub(crate) struct LayoutNode {
    pub(crate) center: Pos2,
    pub(crate) size: Vec2,
}

/// 一个摘要气泡的排版结果：挂在哪个节点、气泡尺寸与文字排版。
#[derive(Clone, Debug)]
struct SummaryLayout {
    node: usize,
    size: Vec2,
    galley: Arc<egui::Galley>,
}

/// 摘要气泡与节点之间的水平间距（也叫大括号占用的宽度）。
fn summary_gap(zoom: f32) -> f32 {
    (28.0 * zoom).max(20.0)
}

/// 摘要气泡矩形：默认在节点右侧；左侧布局的节点放到左侧。
fn summary_rect(node: Rect, size: Vec2, side: i8, zoom: f32) -> Rect {
    let gap = summary_gap(zoom);
    let cx = if side >= 0 {
        node.right() + gap + size.x / 2.0
    } else {
        node.left() - gap - size.x / 2.0
    };
    Rect::from_center_size(egui::pos2(cx, node.center().y), size)
}

/// 标注气泡的排版结果：挂在哪个节点、气泡尺寸与文字排版。
#[derive(Clone, Debug)]
struct NoteLayout {
    node: usize,
    size: Vec2,
    galley: Arc<egui::Galley>,
}

/// 标注气泡的固定强调色（红色），和主题里的分支配色区分开。
fn annotation_fill() -> Color32 {
    Color32::from_rgb(0xEE, 0x4B, 0x5B)
}

/// 标注气泡与节点顶部之间的间距，也作为小尾巴的高度。
fn annotation_gap(zoom: f32) -> f32 {
    (10.0 * zoom).max(6.0)
}

/// 标注气泡矩形：水平居中在节点正上方，尾巴指向节点顶部。
fn annotation_rect(node: Rect, size: Vec2, zoom: f32) -> Rect {
    let gap = annotation_gap(zoom);
    Rect::from_center_size(
        egui::pos2(node.center().x, node.top() - gap - size.y / 2.0),
        size,
    )
}

#[derive(Clone, Debug)]
pub(crate) struct MindLayout {
    pub(crate) nodes: Vec<LayoutNode>,
    /// 画图需要的拓扑信息也跟着缓存，每帧不再重新 parse 源码。
    metas: Vec<NodeMeta>,
    /// 摘要气泡（挂在 metas 的节点下标上）。
    summaries: Vec<SummaryLayout>,
    /// 标注气泡（挂在 metas 的节点下标上）。
    annotations: Vec<NoteLayout>,
    /// 文本排版结果跟着布局一起缓存；每帧画字只是 Arc 克隆，不再走 fonts.layout。
    pub(crate) galleys: Vec<Arc<egui::Galley>>,
    pub(crate) size: Vec2,
}

#[derive(Clone, Default)]
struct MindMapCache {
    /// 整图布局对应的源码/字体/主题指纹。
    source_hash: u64,
    layout: Option<Arc<MindLayout>>,
    /// 跨源码变更保留：只改一个叶子时，其它子树仍能命中。
    subtrees: std::collections::HashMap<u64, Arc<SubtreeLayout>>,
}

const CACHE_ID: &str = "markd::mindmap::layout::v3";
const SIBLING_GAP: f32 = 22.0;
const COLUMN_GAP: f32 = 44.0;
/// 指纹缓存上限；超过就整体淘汰，避免长期编辑后无限增长。
const SUBTREE_CACHE_LIMIT: usize = 1024;

fn hash_of<T: Hash>(value: &T) -> u64 {
    let mut h = DefaultHasher::new();
    value.hash(&mut h);
    h.finish()
}

/// Walker 风格的轮廓合并：把 `sub` 放到已有 `acc` 右边，返回需要下移的距离。
fn shift_for(acc: &[(f32, f32)], contours: &[(f32, f32)], gap: f32) -> f32 {
    let mut shift = 0.0_f32;
    for (&(lo, _), (_, prev_hi)) in contours.iter().zip(acc.iter()) {
        shift = shift.max(prev_hi + gap - lo);
    }
    shift.max(0.0)
}

fn merge_contours(acc: &mut Vec<(f32, f32)>, contours: &[(f32, f32)], shift: f32) {
    for (d, &(lo, hi)) in contours.iter().enumerate() {
        let (lo, hi) = (lo + shift, hi + shift);
        if d >= acc.len() {
            acc.push((lo, hi));
        } else {
            acc[d].0 = acc[d].0.min(lo);
            acc[d].1 = acc[d].1.max(hi);
        }
    }
}

/// 递归布局一棵子树，命中指纹缓存就直接返回克隆的 `Arc`。
fn layout_subtree(
    idx: usize,
    children: &[Vec<usize>],
    heights: &[f32],
    keys: &[u64],
    cache: &mut std::collections::HashMap<u64, Arc<SubtreeLayout>>,
) -> Arc<SubtreeLayout> {
    if let Some(hit) = cache.get(&keys[idx]) {
        return hit.clone();
    }
    let own = SubtreeLayout {
        entries: vec![(idx, 0.0)],
        contours: vec![(-heights[idx] / 2.0, heights[idx] / 2.0)],
    };
    if children[idx].is_empty() {
        let arc = Arc::new(own);
        cache.insert(keys[idx], arc.clone());
        return arc;
    }

    let mut acc: Vec<(f32, f32)> = Vec::new();
    // 子树根节点自己也要占一条：否则父节点永远停在 y=0，和兄弟/子节点重叠。
    let mut entries: Vec<(usize, f32)> = vec![(idx, 0.0)];
    let mut first_root = 0.0_f32;
    let mut last_root = 0.0_f32;
    for (n, &child) in children[idx].iter().enumerate() {
        let sub = layout_subtree(child, children, heights, keys, cache);
        let shift = shift_for(&acc, &sub.contours, SIBLING_GAP);
        merge_contours(&mut acc, &sub.contours, shift);
        for &(node, y) in &sub.entries {
            entries.push((node, y + shift));
        }
        // 孩子子树的 entries[0] 是它自己的根，取它算父节点的居中位置。
        let root_y = sub.entries[0].1 + shift;
        if n == 0 {
            first_root = root_y;
        }
        last_root = root_y;
    }
    let parent_y = (first_root + last_root) / 2.0;
    // 只把子树往下挪到父节点居中位置，子树根自己始终留在 y=0。
    // 之前连根一起平移，导致根节点和某个子节点对齐、整棵树偏心。
    for (_, y) in entries.iter_mut().skip(1) {
        *y -= parent_y;
    }
    let mut contours = vec![(-heights[idx] / 2.0, heights[idx] / 2.0)];
    contours.extend(
        acc.into_iter()
            .map(|(lo, hi)| (lo - parent_y, hi - parent_y)),
    );
    let arc = Arc::new(SubtreeLayout { entries, contours });
    cache.insert(keys[idx], arc.clone());
    arc
}

/// 给一组根做纵向排布，返回每个节点的 y（中心）以及实际排到的节点下标。
fn layout_roots(
    roots: &[usize],
    children: &[Vec<usize>],
    heights: &[f32],
    keys: &[u64],
    cache: &mut std::collections::HashMap<u64, Arc<SubtreeLayout>>,
) -> (Vec<f32>, Vec<usize>) {
    let mut ys = vec![0.0_f32; heights.len()];
    let mut placed = Vec::new();
    let mut acc: Vec<(f32, f32)> = Vec::new();
    for &root in roots {
        let sub = layout_subtree(root, children, heights, keys, cache);
        let shift = shift_for(&acc, &sub.contours, SIBLING_GAP);
        merge_contours(&mut acc, &sub.contours, shift);
        for &(i, y) in &sub.entries {
            ys[i] = y + shift;
            placed.push(i);
        }
    }
    (ys, placed)
}

fn vertical_center(ys: &[f32], placed: &[usize], heights: &[f32]) -> Option<f32> {
    if placed.is_empty() {
        return None;
    }
    let top = placed
        .iter()
        .fold(f32::INFINITY, |m, &i| m.min(ys[i] - heights[i] / 2.0));
    let bottom = placed
        .iter()
        .fold(f32::NEG_INFINITY, |m, &i| m.max(ys[i] + heights[i] / 2.0));
    Some((top + bottom) / 2.0)
}

fn mark_side(idx: usize, side: i8, children: &[Vec<usize>], sides: &mut [i8]) {
    sides[idx] = side;
    for &c in &children[idx] {
        mark_side(c, side, children, sides);
    }
}

/// 放射 / 网络 / 星形：中心主题居中，第一层均分在圆周上，更深层围绕父节点展开。
fn radial_layout(
    skeleton: MindSkeleton,
    root: usize,
    children: &[Vec<usize>],
    positions: &mut [LayoutNode],
    zoom: f32,
) -> Vec2 {
    positions[root].center = egui::Pos2::ZERO;
    let first = &children[root];
    let n = first.len().max(1);
    fn place(
        parent: usize,
        base_angle: f32,
        depth: usize,
        children: &[Vec<usize>],
        positions: &mut [LayoutNode],
        first_n: usize,
        zoom: f32,
    ) {
        let n = children[parent].len();
        for (k, &c) in children[parent].iter().enumerate() {
            let angle = if depth == 1 {
                base_angle + std::f32::consts::TAU * k as f32 / first_n as f32
            } else {
                base_angle + (k as f32 - (n as f32 - 1.0) / 2.0) * 0.9
            };
            let radius = if depth == 1 {
                132.0 * zoom
            } else {
                82.0 * zoom
            };
            positions[c].center =
                positions[parent].center + egui::vec2(angle.cos() * radius, angle.sin() * radius);
            place(c, angle, depth + 1, children, positions, first_n, zoom);
        }
    }
    for (k, &c) in first.iter().enumerate() {
        let angle = -std::f32::consts::FRAC_PI_2 + std::f32::consts::TAU * k as f32 / n as f32;
        let radius = if skeleton == MindSkeleton::Star {
            112.0
        } else {
            132.0
        } * zoom;
        positions[c].center = egui::pos2(angle.cos() * radius, angle.sin() * radius);
        place(c, angle, 2, children, positions, n, zoom);
    }
    // 平移到正坐标区域，并留 24px 边距。
    let min_x = positions
        .iter()
        .fold(0.0_f32, |m, p| m.min(p.center.x - p.size.x / 2.0));
    let min_y = positions
        .iter()
        .fold(0.0_f32, |m, p| m.min(p.center.y - p.size.y / 2.0));
    let max_x = positions
        .iter()
        .fold(0.0_f32, |m, p| m.max(p.center.x + p.size.x / 2.0));
    let max_y = positions
        .iter()
        .fold(0.0_f32, |m, p| m.max(p.center.y + p.size.y / 2.0));
    for p in positions.iter_mut() {
        p.center -= egui::vec2(min_x - 24.0, min_y - 24.0);
    }
    Vec2::new(max_x - min_x + 48.0, max_y - min_y + 48.0)
}

/// 取得（或重建）当前源码对应的布局。返回 `Arc`，每帧绘制只克隆指针。
fn cached_layout(
    ui: &mut egui::Ui,
    code: &str,
    theme: &Theme,
    style: &MindStyle,
    zoom: f32,
) -> Arc<MindLayout> {
    let zoom = zoom.clamp(0.4, 2.5);
    let id = egui::Id::NULL.with(CACHE_ID);
    let theme_key = hash_of(&format!("{:?}", theme.text));
    let style_key_a = (
        style.skeleton,
        style.dir,
        style.theme,
        style.shape,
        style.font_size,
        style.font_family,
        style.bg.map(|c| (c.r(), c.g(), c.b())),
        style.fill.map(|c| (c.r(), c.g(), c.b())),
        style.border.map(|c| (c.r(), c.g(), c.b())),
        style.line.map(|c| (c.r(), c.g(), c.b())),
    );
    let style_key_b = (
        style.border_width.to_bits(),
        style.line_width.to_bits(),
        style.mono,
        style.bold,
        style.italic,
        style.underline,
        style.text_color.map(|c| (c.r(), c.g(), c.b())),
        style.dashed,
        zoom.to_bits(),
    );
    let pos_key = format!("{:?}", style.positions);
    let summary_key = format!("{:?}", style.summaries);
    let frame_key = format!("{:?}", style.frames);
    let annotation_key = format!("{:?}", style.annotations);
    let source_hash = hash_of(&(
        code,
        theme_key,
        style_key_a,
        style_key_b,
        pos_key,
        summary_key,
        frame_key,
        annotation_key,
    ));
    let cached = ui.data_mut(|d| {
        let entry = d.get_temp_mut_or_default::<MindMapCache>(id);
        (entry.source_hash == source_hash)
            .then(|| entry.layout.clone())
            .flatten()
    });
    if let Some(layout) = cached {
        return layout;
    }

    let nodes = parse_mindmap(code);
    // 中心主题与一级分支的字号略大、默认加粗，形成 MindMaster 那样的层级观感；
    // 文字颜色留到绘制阶段按节点底色现算（Placeholder = 使用 Painter 的回退色）。
    let galleys: Vec<Arc<egui::Galley>> = nodes
        .iter()
        .map(|n| {
            let font = FontId::new(
                style.font_size as f32 * node_font_scale(n.depth) * zoom,
                node_font_family(style, n.depth),
            );
            let mut job = LayoutJob::default();
            job.append(
                &n.label,
                0.0,
                TextFormat {
                    font_id: font,
                    color: Color32::PLACEHOLDER,
                    italics: style.italic,
                    underline: if style.underline {
                        Stroke::new(1.0, text_color_for_placeholder(style, theme))
                    } else {
                        Stroke::NONE
                    },
                    ..Default::default()
                },
            );
            ui.fonts_mut(|f| f.layout_job(job))
        })
        .collect();
    let sizes: Vec<Vec2> = galleys
        .iter()
        .zip(&nodes)
        .map(|(g, n)| {
            let (pad_x, pad_y) = node_padding(n.depth, zoom);
            let (sx, sy) = style.shape.size_scale();
            let min_w = if n.depth == 0 { 92.0 } else { 54.0 } * zoom;
            let min_h = if n.depth == 0 { 46.0 } else { 30.0 } * zoom;
            Vec2::new(
                ((g.size().x + pad_x) * sx + style.shape.bracket_extra() * zoom).max(min_w),
                ((g.size().y + pad_y) * sy).max(min_h),
            )
        })
        .collect();

    // 组织结构图 / 树形向下 / 时间轴 / 树形表格把「层级」轴竖起来：
    // 先用交换宽高后的尺寸排版，最后再把坐标转置回来，节点实际尺寸仍是 sizes[i]。
    let vertical = style.skeleton.vertical();
    let upward = style.skeleton.upward();
    let layout_sizes: Vec<Vec2> = if vertical {
        sizes.iter().map(|s| Vec2::new(s.y, s.x)).collect()
    } else {
        sizes.clone()
    };

    let max_depth = nodes.iter().map(|n| n.depth).max().unwrap_or(0);
    let mut col_w = vec![0.0_f32; max_depth + 1];
    for (i, n) in nodes.iter().enumerate() {
        col_w[n.depth] = col_w[n.depth].max(layout_sizes[i].x);
    }
    let mut xs = vec![0.0_f32; max_depth + 1];
    for d in 1..=max_depth {
        xs[d] = xs[d - 1] + col_w[d - 1] + COLUMN_GAP;
    }

    let mut children: Vec<Vec<usize>> = vec![Vec::new(); nodes.len()];
    let mut roots: Vec<usize> = Vec::new();
    for (i, n) in nodes.iter().enumerate() {
        match n.parent {
            Some(p) => children[p].push(i),
            None => roots.push(i),
        }
    }
    // 解析保证父节点下标小于孩子，逆序即可算出每棵子树的指纹。
    let mut keys = vec![0_u64; nodes.len()];
    let mut heights = vec![0.0_f32; nodes.len()];
    for i in (0..nodes.len()).rev() {
        let mut h = DefaultHasher::new();
        // 指纹必须带上节点下标：两个内容完全相同的兄弟节点若共用指纹，
        // 第二个会直接复用第一个的 entries（里面存的是第一个节点的下标），
        // 结果两个节点叠在同一个位置。
        i.hash(&mut h);
        nodes[i].label.hash(&mut h);
        layout_sizes[i].y.to_bits().hash(&mut h);
        for &c in &children[i] {
            keys[c].hash(&mut h);
        }
        keys[i] = h.finish();
        heights[i] = layout_sizes[i].y;
    }

    let mut subtrees = ui
        .data_mut(|d| std::mem::take(&mut d.get_temp_mut_or_default::<MindMapCache>(id).subtrees));
    let mut ys = vec![0.0_f32; nodes.len()];
    let mut sides = vec![1_i8; nodes.len()];
    let logic = matches!(
        style.skeleton,
        MindSkeleton::Logic | MindSkeleton::LogicLine
    );
    let both_sides = style.skeleton.both_sides(style.dir);
    if style.skeleton.fixed_left() || (logic && style.dir == MindDir::Left) {
        sides.fill(-1);
    }

    if both_sides && !roots.is_empty() {
        let main = roots[0];
        let mut right_roots = Vec::new();
        let mut left_roots = Vec::new();
        for (k, &c) in children[main].iter().enumerate() {
            if k % 2 == 0 {
                right_roots.push(c);
                mark_side(c, 1, &children, &mut sides);
            } else {
                left_roots.push(c);
                mark_side(c, -1, &children, &mut sides);
            }
        }
        right_roots.extend(roots.iter().skip(1).copied());
        let (ys_r, placed_r) =
            layout_roots(&right_roots, &children, &heights, &keys, &mut subtrees);
        let (ys_l, placed_l) = layout_roots(&left_roots, &children, &heights, &keys, &mut subtrees);
        let center_r = vertical_center(&ys_r, &placed_r, &heights).unwrap_or(0.0);
        let center_l = vertical_center(&ys_l, &placed_l, &heights).unwrap_or(center_r);
        let shift_l = center_r - center_l;
        for &i in &placed_r {
            ys[i] = ys_r[i];
        }
        for &i in &placed_l {
            ys[i] = ys_l[i] + shift_l;
        }
        ys[main] = center_r;
    } else {
        let (placed_ys, _) = layout_roots(&roots, &children, &heights, &keys, &mut subtrees);
        ys = placed_ys;
    }
    if subtrees.len() > SUBTREE_CACHE_LIMIT {
        subtrees.clear();
    }

    let top = nodes.iter().enumerate().fold(f32::INFINITY, |m, (i, _)| {
        m.min(ys[i] - layout_sizes[i].y / 2.0)
    });
    let depth_span = xs[max_depth] + col_w[max_depth];
    let left_span = if sides.iter().any(|&s| s < 0) {
        depth_span
    } else {
        0.0
    };
    let origin_x = 10.0_f32 + left_span;
    let mut positions: Vec<LayoutNode> = nodes
        .iter()
        .enumerate()
        .map(|(i, n)| {
            // 先全部按自动布局算；手动坐标在完成居中后再套用，保证和拖动坐标一致。
            let cx = origin_x + sides[i] as f32 * xs[n.depth] + layout_sizes[i].x / 2.0;
            let cy = (ys[i] - top) + 8.0;
            LayoutNode {
                // 组织结构图等竖直布局把层级轴转成纵向；向上版再翻到根的上方。
                center: if vertical {
                    Pos2::new(cy, if upward { -cx } else { cx })
                } else {
                    Pos2::new(cx, cy)
                },
                size: sizes[i],
            }
        })
        .collect();
    let root = nodes.iter().position(|n| n.parent.is_none()).unwrap_or(0);
    let mut size;
    if vertical {
        // 组织结构图按内容包围盒归一化：根在顶部 / 底部，不会被放到整块内容的正中。
        let min_x = positions
            .iter()
            .fold(0.0_f32, |m, n| m.min(n.center.x - n.size.x / 2.0));
        let max_x = positions
            .iter()
            .fold(0.0_f32, |m, n| m.max(n.center.x + n.size.x / 2.0));
        let min_y = positions
            .iter()
            .fold(0.0_f32, |m, n| m.min(n.center.y - n.size.y / 2.0));
        let max_y = positions
            .iter()
            .fold(0.0_f32, |m, n| m.max(n.center.y + n.size.y / 2.0));
        for node in &mut positions {
            node.center -= egui::vec2(min_x - 16.0, min_y - 16.0);
        }
        size = Vec2::new(max_x - min_x + 32.0, max_y - min_y + 32.0);
    } else {
        // 拖到画布更远处时把内容框撑大，否则节点会被裁掉。
        // 以中心主题为原点算四周跨度，再把整棵树平移到画布正中。
        // 这样无论向右 / 向左 / 双侧布局，中心主题都落在正中间。
        let root_center = positions[root].center;
        for node in &mut positions {
            node.center -= root_center.to_vec2();
        }
        let min_x = positions
            .iter()
            .fold(0.0_f32, |m, n| m.min(n.center.x - n.size.x / 2.0));
        let max_x = positions
            .iter()
            .fold(0.0_f32, |m, n| m.max(n.center.x + n.size.x / 2.0));
        let min_y = positions
            .iter()
            .fold(0.0_f32, |m, n| m.min(n.center.y - n.size.y / 2.0));
        let max_y = positions
            .iter()
            .fold(0.0_f32, |m, n| m.max(n.center.y + n.size.y / 2.0));
        let half_w = min_x.abs().max(max_x.abs()) + 16.0;
        let half_h = min_y.abs().max(max_y.abs()) + 16.0;
        size = Vec2::new(half_w * 2.0, half_h * 2.0);
        for node in &mut positions {
            node.center += egui::vec2(half_w, half_h);
        }
    }
    if style.skeleton.radial() {
        size = radial_layout(style.skeleton, root, &children, &mut positions, zoom);
    }
    // 自动布局完成后才套用手动坐标：拖动时记录的坐标就是画布内容坐标。
    // 中心主题始终由布局算法钉在正中间，不接受手动坐标。
    for (i, n) in nodes.iter().enumerate() {
        if n.parent.is_some()
            && let Some(p) = style.position_of(n.line)
        {
            positions[i].center = p.to_pos2();
        }
    }
    // 拖到自动布局范围外时把内容框撑大，避免节点被裁掉；原点保持不变。
    for node in &positions {
        size.x = size.x.max(node.center.x + node.size.x / 2.0 + 16.0);
        size.y = size.y.max(node.center.y + node.size.y / 2.0 + 16.0);
    }
    // 摘要 / 标注气泡：先排版文字，再按节点当前矩形定位置。
    let mut summaries: Vec<SummaryLayout> = Vec::new();
    for (idx, text) in &style.summaries {
        let Some(node) = nodes.get(*idx) else {
            continue;
        };
        let text = text.trim();
        if text.is_empty() {
            continue;
        }
        let font = FontId::new(
            style.font_size as f32 * node_font_scale(node.depth) * zoom,
            node_font_family(style, node.depth),
        );
        let mut job = LayoutJob::default();
        job.append(
            text,
            0.0,
            TextFormat {
                font_id: font,
                color: Color32::PLACEHOLDER,
                italics: style.italic,
                ..Default::default()
            },
        );
        let galley = ui.fonts_mut(|f| f.layout_job(job));
        let (pad_x, pad_y) = (12.0 * zoom, 7.0 * zoom);
        let pill = Vec2::new(
            (galley.size().x + pad_x * 2.0).max(48.0 * zoom),
            (galley.size().y + pad_y * 2.0).max(28.0 * zoom),
        );
        summaries.push(SummaryLayout {
            node: *idx,
            size: pill,
            galley,
        });
    }
    let mut annotations: Vec<NoteLayout> = Vec::new();
    for (idx, text) in &style.annotations {
        let Some(node) = nodes.get(*idx) else {
            continue;
        };
        let text = text.trim();
        if text.is_empty() {
            continue;
        }
        let font = FontId::new(
            style.font_size as f32 * node_font_scale(node.depth) * zoom,
            node_font_family(style, node.depth),
        );
        let mut job = LayoutJob::default();
        job.append(
            text,
            0.0,
            TextFormat {
                font_id: font,
                color: Color32::PLACEHOLDER,
                italics: style.italic,
                ..Default::default()
            },
        );
        let galley = ui.fonts_mut(|f| f.layout_job(job));
        let (pad_x, pad_y) = (12.0 * zoom, 6.0 * zoom);
        let bubble = Vec2::new(
            (galley.size().x + pad_x * 2.0).max(44.0 * zoom),
            (galley.size().y + pad_y * 2.0).max(26.0 * zoom),
        );
        annotations.push(NoteLayout {
            node: *idx,
            size: bubble,
            galley,
        });
    }
    // 汇总所有节点 / 气泡的外接矩形，必要时整体右移 / 下移，避免被画布边缘裁掉。
    let node_rect_at = |i: usize| Rect::from_center_size(positions[i].center, positions[i].size);
    let mut min_x = f32::INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    let mut include = |r: Rect| {
        min_x = min_x.min(r.left());
        min_y = min_y.min(r.top());
        max_x = max_x.max(r.right());
        max_y = max_y.max(r.bottom());
    };
    for node in &positions {
        include(Rect::from_center_size(node.center, node.size));
    }
    for s in &summaries {
        include(summary_rect(
            node_rect_at(s.node),
            s.size,
            sides[s.node],
            zoom,
        ));
    }
    for n in &annotations {
        include(annotation_rect(node_rect_at(n.node), n.size, zoom));
    }
    let dx = (8.0 - min_x).max(0.0);
    let dy = (8.0 - min_y).max(0.0);
    if dx > 0.0 || dy > 0.0 {
        for node in &mut positions {
            node.center += egui::vec2(dx, dy);
        }
        max_x += dx;
        max_y += dy;
    }
    size.x = size.x.max(max_x + 16.0);
    size.y = size.y.max(max_y + 16.0);
    let metas = nodes
        .iter()
        .enumerate()
        .map(|(i, n)| NodeMeta {
            parent: n.parent,
            branch: n.branch,
            line: n.line,
            depth: n.depth,
            side: sides[i],
        })
        .collect();
    let layout = Arc::new(MindLayout {
        nodes: positions,
        metas,
        summaries,
        annotations,
        galleys,
        size,
    });
    ui.data_mut(|d| {
        let entry = d.get_temp_mut_or_default::<MindMapCache>(id);
        entry.source_hash = source_hash;
        entry.layout = Some(layout.clone());
        entry.subtrees = subtrees;
    });
    layout
}

/// 画布返回给编辑器的命中信息：节点源码行 + 它在屏幕上的矩形。
#[derive(Clone, Copy, Debug)]
pub(crate) struct MindHit {
    pub(crate) line: usize,
    pub(crate) rect: Rect,
}

pub(crate) struct MindCanvasOut {
    pub(crate) response: egui::Response,
    pub(crate) rect: Rect,
    /// 画布内容总尺寸（含编辑留白），编辑器据此把初始滚动居中。
    pub(crate) content_size: egui::Vec2,
    pub(crate) clicked: Option<MindHit>,
    pub(crate) double_clicked: Option<MindHit>,
    /// 右键命中的节点，用来弹 MindMaster 风格的节点菜单。
    pub(crate) secondary_clicked: Option<MindHit>,
    pub(crate) drag_started: Option<MindHit>,
    /// 鼠标当前悬停的节点；编辑器和画布用它切换抓手光标。
    pub(crate) hovered: Option<MindHit>,
    /// 当前帧所有节点的屏幕矩形，拖拽落点靠它吸附到兄弟槽位。
    pub(crate) nodes: Vec<MindHit>,
}

impl MindCanvasOut {
    fn empty(response: egui::Response) -> Self {
        let rect = response.rect;
        Self {
            response,
            rect,
            content_size: egui::Vec2::ZERO,
            clicked: None,
            double_clicked: None,
            secondary_clicked: None,
            drag_started: None,
            hovered: None,
            nodes: Vec::new(),
        }
    }
}

/// 虚线圆角矩形：沿圆角矩形轮廓采样后按 dash / gap 交替画短段。
fn paint_dashed_round_rect(p: &egui::Painter, rect: Rect, radius: f32, stroke: Stroke) {
    let r = radius
        .min(rect.width() / 2.0)
        .min(rect.height() / 2.0)
        .max(0.0);
    let mut pts: Vec<Pos2> = Vec::new();
    let circles = [
        (
            egui::pos2(rect.right() - r, rect.top() + r),
            -std::f32::consts::FRAC_PI_2,
            0.0,
        ),
        (
            egui::pos2(rect.right() - r, rect.bottom() - r),
            0.0,
            std::f32::consts::FRAC_PI_2,
        ),
        (
            egui::pos2(rect.left() + r, rect.bottom() - r),
            std::f32::consts::FRAC_PI_2,
            std::f32::consts::PI,
        ),
        (
            egui::pos2(rect.left() + r, rect.top() + r),
            std::f32::consts::PI,
            1.5 * std::f32::consts::PI,
        ),
    ];
    const STEPS: usize = 8;
    for (center, a0, a1) in circles {
        for i in 0..=STEPS {
            let t = a0 + (a1 - a0) * (i as f32 / STEPS as f32);
            pts.push(egui::pos2(center.x + r * t.cos(), center.y + r * t.sin()));
        }
    }
    let dash = (6.0 + stroke.width * 1.2).max(3.0);
    let gap = (3.5 + stroke.width * 0.8).max(2.0);
    let mut drawing = true;
    let mut acc = 0.0_f32;
    for pair in pts.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        let total = (b - a).length();
        if total <= f32::EPSILON {
            continue;
        }
        let dir = (b - a) / total;
        let mut cur = a;
        let mut remain = total;
        while remain > 0.0 {
            let limit = if drawing { dash } else { gap };
            if acc + remain < limit {
                if drawing {
                    p.line_segment([cur, b], stroke);
                }
                acc += remain;
                break;
            }
            let step = limit - acc;
            let end = cur + dir * step;
            if drawing {
                p.line_segment([cur, end], stroke);
            }
            cur = end;
            remain -= step;
            acc = 0.0;
            drawing = !drawing;
        }
    }
}

/// 摘要气泡与节点之间的大括号「}」；左侧布局时镜像成「{」。
fn paint_summary_brace(
    p: &egui::Painter,
    node: Rect,
    pill: Rect,
    side: i8,
    stroke: Stroke,
    zoom: f32,
) {
    let dir = if side >= 0 { 1.0 } else { -1.0 };
    let x = if side >= 0 {
        node.right() + 4.0 * zoom
    } else {
        node.left() - 4.0 * zoom
    };
    let w = (summary_gap(zoom) * 0.42).max(5.0 * zoom);
    let half = (pill.height().max(node.height()) * 0.36).max(9.0 * zoom);
    let mid = node.center().y;
    let (top, bottom) = (mid - half, mid + half);
    let k = (half * 0.55).max(4.0 * zoom);
    let tip = x + w * 1.5 * dir;
    for pts in [
        [
            egui::pos2(x, top),
            egui::pos2(x + w * dir, top),
            egui::pos2(x + w * dir, mid - k),
            egui::pos2(tip, mid),
        ],
        [
            egui::pos2(tip, mid),
            egui::pos2(x + w * dir, mid + k),
            egui::pos2(x + w * dir, bottom),
            egui::pos2(x, bottom),
        ],
    ] {
        p.add(egui::epaint::CubicBezierShape::from_points_stroke(
            pts,
            false,
            Color32::TRANSPARENT,
            stroke,
        ));
    }
}

/// 绘制入口。`pick` 为真时报告单击/双击命中，供画布编辑器直接改节点。
fn paint_mindmap(
    ui: &mut egui::Ui,
    code: &str,
    theme: &Theme,
    style: &MindStyle,
    selected_line: Option<usize>,
    pick: bool,
    zoom: f32,
    viewport_h: Option<f32>,
) -> MindCanvasOut {
    let layout = cached_layout(ui, code, theme, style, zoom);
    if layout.nodes.is_empty() {
        return MindCanvasOut::empty(raw_code(ui, code, theme));
    }
    let avail = ui.available_size();
    let avail_h = viewport_h.unwrap_or(avail.y);
    let editing = viewport_h.is_some();
    // 编辑画布：内容四周留出固定边距，保证上下左右都有滚动空间，
    // 中心主题也能通过纵向平移真正上下拖动。
    const EDITOR_PAD: f32 = 400.0;
    let tree_w = layout.size.x.max(280.0);
    let tree_h = layout.size.y.max(160.0);
    let (w, h, tree_pad_x, tree_pad_y, pad_x) = if editing {
        // 内容始终比视口大一圈：左右可滚动，中心主题也有上下拖动空间。
        let w = (tree_w + EDITOR_PAD * 2.0).max(avail.x + EDITOR_PAD * 2.0);
        let h = (tree_h + EDITOR_PAD * 2.0).max(avail_h + EDITOR_PAD * 2.0);
        (w, h, (w - tree_w) * 0.5, (h - tree_h) * 0.5, 0.0)
    } else {
        let w = tree_w.min(avail.x.max(280.0));
        let h = tree_h;
        // 文档里的思维导图块只做水平居中，不再按剩余高度做垂直居中。
        // 之前把 pad_x/pad_y 都当成垂直留白塞进上方，导致图被推到页面下方一大截。
        let pad_x = (avail.x - w).max(0.0) * 0.5;
        (w, h, 0.0, 0.0, pad_x)
    };
    let sense = if pick {
        Sense::click_and_drag()
    } else {
        Sense::click()
    };
    let (rect, resp) = if pad_x > 0.0 {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.add_space(pad_x);
            ui.allocate_exact_size(Vec2::new(w, h), sense)
        })
        .inner
    } else {
        ui.allocate_exact_size(Vec2::new(w, h), sense)
    };
    let origin = rect.min + egui::vec2(tree_pad_x, tree_pad_y);
    // 编辑器的拖动/命中都以树所在区域为坐标原点，留白只用于滚动，不参与节点坐标。
    let tree_rect = Rect::from_min_size(
        origin,
        egui::vec2(w - tree_pad_x * 2.0, h - tree_pad_y * 2.0),
    );
    let watermark = {
        let text = style.watermark.trim();
        if text.is_empty() {
            None
        } else {
            let size = (style.font_size as f32 * 3.0 * zoom).clamp(24.0, 160.0);
            let color = style
                .text_color
                .unwrap_or_else(|| mind_text_color(style.bg, theme.dim));
            let galley = ui.ctx().fonts_mut(|f| {
                f.layout(
                    text.to_string(),
                    FontId::proportional(size),
                    Color32::PLACEHOLDER,
                    f32::INFINITY,
                )
            });
            Some((galley, color))
        }
    };
    let p = ui.painter();
    if ui.is_rect_visible(rect) {
        if let Some(bg) = style.bg {
            p.rect_filled(rect, egui::CornerRadius::same(6), bg);
        } else if editing {
            // 编辑画布默认白底，和 MindMaster 的页面观感一致。
            p.rect_filled(rect, egui::CornerRadius::same(6), egui::Color32::WHITE);
        }
        let visible = ui.clip_rect().intersect(rect);
        if editing {
            // 细点网格：只画视口内的点，滚动时跟随内容移动，像 WPS 的画布一样安静。
            let step = (22.0 * zoom).max(12.0);
            let dot = if luminance(style.bg.unwrap_or(Color32::WHITE)) < 0.45 {
                Color32::from_white_alpha(24)
            } else {
                Color32::from_black_alpha(20)
            };
            let mut x = rect.left() + ((visible.left() - rect.left()) / step).floor() * step;
            while x <= visible.right() {
                let mut y = rect.top() + ((visible.top() - rect.top()) / step).floor() * step;
                while y <= visible.bottom() {
                    p.circle_filled(Pos2::new(x, y), 1.1 * zoom, dot);
                    y += step;
                }
                x += step;
            }
            p.rect_stroke(
                rect,
                egui::CornerRadius::same(6),
                Stroke::new(1.0, Color32::from_black_alpha(14)),
                egui::StrokeKind::Inside,
            );
        }
        let node_rect = |i: usize| -> Rect {
            Rect::from_center_size(
                origin + layout.nodes[i].center.to_vec2(),
                layout.nodes[i].size,
            )
        };

        // 连线先画：不同骨架走不同的连接方式。
        for (i, n) in layout.metas.iter().enumerate() {
            let Some(parent) = n.parent else { continue };
            let a = origin + layout.nodes[parent].center.to_vec2();
            let b = origin + layout.nodes[i].center.to_vec2();
            let pw = layout.nodes[parent].size.x / 2.0;
            let cw = layout.nodes[i].size.x / 2.0;
            let color = style.line.unwrap_or_else(|| {
                // 连线用中性灰，不抢节点的视觉重心；深色主题下自动提亮。
                let canvas = style.bg.unwrap_or(Color32::WHITE);
                mix(canvas, theme.text, 0.26)
            });
            // 统一细线，只在根到一级分支略微加粗。
            let width = if n.depth <= 1 {
                style.line_width * 1.35
            } else {
                style.line_width
            }
            .max(0.6)
                * zoom;
            let strokes = [
                Stroke::new(width * 2.6, color.gamma_multiply(0.12)),
                Stroke::new(width, color),
            ];
            match style.skeleton {
                // 竖直层级图：组织结构 / 树形向下 / 树形表格。
                MindSkeleton::OrgDown
                | MindSkeleton::OrgUp
                | MindSkeleton::TreeDown
                | MindSkeleton::TreeUp
                | MindSkeleton::TreeTableDown => {
                    let ph = layout.nodes[parent].size.y / 2.0;
                    let ch = layout.nodes[i].size.y / 2.0;
                    let up = style.skeleton.upward();
                    let (start, end) = if up {
                        (Pos2::new(a.x, a.y - ph), Pos2::new(b.x, b.y + ch))
                    } else {
                        (Pos2::new(a.x, a.y + ph), Pos2::new(b.x, b.y - ch))
                    };
                    let bound = Rect::from_two_pos(start, end).expand(2.0);
                    if !bound.intersects(visible) {
                        continue;
                    }
                    let mid = (start.y + end.y) / 2.0;
                    for stroke in strokes {
                        // 组织结构图 / 树形图 / 树形表格统一使用直角折线，不做半曲不直的过渡。
                        p.line_segment([start, Pos2::new(start.x, mid)], stroke);
                        p.line_segment([Pos2::new(start.x, mid), Pos2::new(end.x, mid)], stroke);
                        p.line_segment([Pos2::new(end.x, mid), end], stroke);
                    }
                }
                // 时间轴：一条直线串起上下层，节点端点加一个小圆点。
                MindSkeleton::TimelineDown | MindSkeleton::TimelineUp => {
                    let ph = layout.nodes[parent].size.y / 2.0;
                    let ch = layout.nodes[i].size.y / 2.0;
                    let up = style.skeleton.upward();
                    let (start, end) = if up {
                        (Pos2::new(a.x, a.y - ph), Pos2::new(b.x, b.y + ch))
                    } else {
                        (Pos2::new(a.x, a.y + ph), Pos2::new(b.x, b.y - ch))
                    };
                    let bound = Rect::from_two_pos(start, end).expand(4.0);
                    if !bound.intersects(visible) {
                        continue;
                    }
                    for stroke in strokes {
                        p.line_segment([start, end], stroke);
                    }
                    p.circle_filled(end, 2.2 * zoom, color);
                }
                // 横向时间轴：直线从父节点连到子节点，端点带圆点。
                MindSkeleton::TimelineRight
                | MindSkeleton::TimelineLeft
                | MindSkeleton::TimelineCenter => {
                    let sx = if n.side >= 0 { a.x + pw } else { a.x - pw };
                    let ex = if n.side >= 0 { b.x - cw } else { b.x + cw };
                    let start = Pos2::new(sx, a.y);
                    let end = Pos2::new(ex, b.y);
                    let bound = Rect::from_two_pos(start, end).expand(4.0);
                    if !bound.intersects(visible) {
                        continue;
                    }
                    for stroke in strokes {
                        p.line_segment([start, end], stroke);
                    }
                    p.circle_filled(end, 2.2 * zoom, color);
                }
                // 水平折线：树形图 / 树形表格。
                MindSkeleton::TreeRight
                | MindSkeleton::TreeLeft
                | MindSkeleton::TreeBoth
                | MindSkeleton::TreeTableRight => {
                    let (start_x, end_x) = if n.side >= 0 {
                        (a.x + pw, b.x - cw)
                    } else {
                        (a.x - pw, b.x + cw)
                    };
                    let start = Pos2::new(start_x, a.y);
                    let end = Pos2::new(end_x, b.y);
                    let bound = Rect::from_two_pos(start, end).expand(2.0);
                    if !bound.intersects(visible) {
                        continue;
                    }
                    let mid = (start.x + end.x) / 2.0;
                    for stroke in strokes {
                        p.line_segment([start, Pos2::new(mid, start.y)], stroke);
                        p.line_segment([Pos2::new(mid, start.y), Pos2::new(mid, end.y)], stroke);
                        p.line_segment([Pos2::new(mid, end.y), end], stroke);
                    }
                }
                // 括号图：同一条竖脊把兄弟节点串起来。
                MindSkeleton::BracketRight | MindSkeleton::BracketLeft => {
                    let (start_x, end_x) = if n.side >= 0 {
                        (a.x + pw, b.x - cw)
                    } else {
                        (a.x - pw, b.x + cw)
                    };
                    let start = Pos2::new(start_x, a.y);
                    let end = Pos2::new(end_x, b.y);
                    let bound = Rect::from_two_pos(start, end).expand(2.0);
                    if !bound.intersects(visible) {
                        continue;
                    }
                    let spine = if n.side >= 0 {
                        start.x + (end.x - start.x) * 0.45
                    } else {
                        start.x - (start.x - end.x) * 0.45
                    };
                    for stroke in strokes {
                        p.line_segment([start, Pos2::new(spine, start.y)], stroke);
                        p.line_segment(
                            [Pos2::new(spine, start.y), Pos2::new(spine, end.y)],
                            stroke,
                        );
                        p.line_segment([Pos2::new(spine, end.y), end], stroke);
                    }
                }
                // 鱼骨图：主刺加斜向鱼刺。
                MindSkeleton::FishboneRight | MindSkeleton::FishboneLeft => {
                    let (start_x, end_x) = if n.side >= 0 {
                        (a.x + pw, b.x - cw)
                    } else {
                        (a.x - pw, b.x + cw)
                    };
                    let start = Pos2::new(start_x, a.y);
                    let end = Pos2::new(end_x, b.y);
                    let bound = Rect::from_two_pos(start, end).expand(4.0);
                    if !bound.intersects(visible) {
                        continue;
                    }
                    let rib = Pos2::new(
                        if n.side >= 0 {
                            end.x - 14.0 * zoom
                        } else {
                            end.x + 14.0 * zoom
                        },
                        start.y,
                    );
                    for stroke in strokes {
                        p.line_segment([start, rib], stroke);
                        p.line_segment([rib, end], stroke);
                    }
                }
                // 直线逻辑图 / 扇形树：父节点边缘到子节点边缘一条直线。
                MindSkeleton::LogicLine | MindSkeleton::TreeFan => {
                    let (start_x, end_x) = if n.side >= 0 {
                        (a.x + pw, b.x - cw)
                    } else {
                        (a.x - pw, b.x + cw)
                    };
                    let start = Pos2::new(start_x, a.y);
                    let end = Pos2::new(end_x, b.y);
                    if !Rect::from_two_pos(start, end)
                        .expand(2.0)
                        .intersects(visible)
                    {
                        continue;
                    }
                    for stroke in strokes {
                        p.line_segment([start, end], stroke);
                    }
                }
                // 其他：放射 / 网络 / 星形，全部用直线连到中心。
                MindSkeleton::Radial | MindSkeleton::Network | MindSkeleton::Star => {
                    if !Rect::from_two_pos(a, b).expand(4.0).intersects(visible) {
                        continue;
                    }
                    for stroke in strokes {
                        p.line_segment([a, b], stroke);
                    }
                }
                // 逻辑图 / 组织结构图（左右方向）：平滑贝塞尔。
                _ => {
                    let (start_x, end_x) = if n.side >= 0 {
                        (a.x + pw, b.x - cw)
                    } else {
                        (a.x - pw, b.x + cw)
                    };
                    let start = Pos2::new(start_x, a.y);
                    let end = Pos2::new(end_x, b.y);
                    let bound = Rect::from_two_pos(start, end).expand(2.0);
                    if !bound.intersects(visible) {
                        continue;
                    }
                    let mid = (start.x + end.x) / 2.0;
                    for stroke in strokes {
                        p.add(egui::epaint::CubicBezierShape::from_points_stroke(
                            [start, Pos2::new(mid, start.y), Pos2::new(mid, end.y), end],
                            false,
                            Color32::TRANSPARENT,
                            stroke,
                        ));
                    }
                }
            }
        }

        // 外框：虚线圆角矩形，画在节点下面，作为一组主题的分组框。
        for &idx in &style.frames {
            let Some(node) = layout.nodes.get(idx) else {
                continue;
            };
            let r = Rect::from_center_size(origin + node.center.to_vec2(), node.size)
                .expand((10.0 * zoom).max(6.0));
            if !r.intersects(visible) {
                continue;
            }
            let canvas = style.bg.unwrap_or(Color32::WHITE);
            let color = style.line.unwrap_or_else(|| mix(canvas, theme.text, 0.30));
            let radius = (12.0 * zoom).min(r.height() / 2.0);
            paint_dashed_round_rect(
                p,
                r,
                radius,
                Stroke::new((style.line_width * 0.9).max(1.0) * zoom, color),
            );
        }

        // 节点：同一个 Painter，不创建任何 Widget；文本用缓存好的 Galley（Arc 克隆）。
        for (i, n) in layout.metas.iter().enumerate() {
            let r = node_rect(i);
            if !r.intersects(visible) {
                continue;
            }
            let visual = node_paint(style, theme, n);
            let selected = selected_line == Some(n.line);
            // 线 / 括号类没有填充，文字要跟画布底色对比，而不是跟分支配色对比。
            let bare = matches!(style.shape.kind(), ShapeKind::Lines | ShapeKind::Brackets);
            let text_color = if bare {
                style
                    .text_color
                    .unwrap_or_else(|| mind_text_color(style.bg, theme.text))
            } else {
                visual.text
            };
            paint_node_shape(p, style, theme, &visual, r, n.depth, zoom, selected);
            let g = layout.galleys[i].clone();
            p.galley(
                Pos2::new(
                    r.center().x - g.size().x / 2.0,
                    r.center().y - g.size().y / 2.0,
                ),
                g,
                text_color,
            );
            // 括号类形状：文字两侧直接画分隔符，节点不画背景。
            if let Some((open, close)) = style.shape.brackets() {
                let font = FontId::new(
                    style.font_size as f32 * node_font_scale(n.depth) * zoom * 1.05,
                    node_font_family(style, n.depth),
                );
                let color = if selected { theme.accent } else { text_color };
                p.text(
                    egui::pos2(r.left() + 4.0 * zoom, r.center().y),
                    egui::Align2::LEFT_CENTER,
                    open,
                    font.clone(),
                    color,
                );
                p.text(
                    egui::pos2(r.right() - 4.0 * zoom, r.center().y),
                    egui::Align2::RIGHT_CENTER,
                    close,
                    font,
                    color,
                );
            }
        }

        // 摘要：大括号 + 彩色气泡，颜色跟随所属分支，和节点一起绘制。
        for s in &layout.summaries {
            let node_r = node_rect(s.node);
            let pill_r = summary_rect(node_r, s.size, layout.metas[s.node].side, zoom);
            if !node_r
                .expand(summary_gap(zoom) + s.size.x)
                .intersects(visible)
            {
                continue;
            }
            let meta = &layout.metas[s.node];
            let fill = style
                .theme
                .color(meta.branch, palette_color(theme, meta.branch));
            let text_color = style.text_color.unwrap_or_else(|| contrast_text(fill));
            let canvas = style.bg.unwrap_or(Color32::WHITE);
            let brace_color = style.line.unwrap_or_else(|| mix(canvas, theme.text, 0.26));
            paint_summary_brace(
                p,
                node_r,
                pill_r,
                meta.side,
                Stroke::new((style.line_width * 1.2).max(0.8) * zoom, brace_color),
                zoom,
            );
            let radius = (7.0 * zoom).min(pill_r.height() / 2.0);
            p.rect_filled(
                pill_r.translate(egui::vec2(0.0, 1.6 * zoom)),
                radius,
                Color32::from_black_alpha(22),
            );
            p.rect_filled(pill_r, radius, fill);
            if fill.r() > 225 && fill.g() > 225 && fill.b() > 225 {
                p.rect_stroke(
                    pill_r,
                    radius,
                    Stroke::new(1.0, mix(fill, theme.text, 0.35)),
                    egui::StrokeKind::Inside,
                );
            }
            let g = s.galley.clone();
            p.galley(
                Pos2::new(
                    pill_r.center().x - g.size().x / 2.0,
                    pill_r.center().y - g.size().y / 2.0,
                ),
                g,
                text_color,
            );
        }

        // 标注：节点上方的红色气泡 + 指向节点的小尾巴。
        for note in &layout.annotations {
            let node_r = node_rect(note.node);
            let bubble = annotation_rect(node_r, note.size, zoom);
            if !bubble
                .union(node_r)
                .expand(annotation_gap(zoom))
                .intersects(visible)
            {
                continue;
            }
            let fill = annotation_fill();
            let cx = node_r.center().x;
            // 尾巴先画，再盖气泡，接缝处不会露出锯齿。
            p.add(egui::Shape::convex_polygon(
                vec![
                    egui::pos2(cx - 5.0 * zoom, bubble.bottom() - 1.0),
                    egui::pos2(cx + 5.0 * zoom, bubble.bottom() - 1.0),
                    egui::pos2(cx, node_r.top() - 1.0),
                ],
                fill,
                Stroke::NONE,
            ));
            let radius = (8.0 * zoom).min(bubble.height() / 2.0);
            p.rect_filled(
                bubble.translate(egui::vec2(0.0, 1.4 * zoom)),
                radius,
                Color32::from_black_alpha(26),
            );
            p.rect_filled(bubble, radius, fill);
            let g = note.galley.clone();
            p.galley(
                Pos2::new(
                    bubble.center().x - g.size().x / 2.0,
                    bubble.center().y - g.size().y / 2.0,
                ),
                g,
                Color32::WHITE,
            );
        }

        if let Some((galley, color)) = watermark {
            let mut shape =
                egui::epaint::TextShape::new(rect.center() - galley.size() / 2.0, galley, color);
            shape.angle = -0.45;
            shape.override_text_color = Some(color.gamma_multiply(0.16));
            p.add(shape);
        }
    }

    let mut out = MindCanvasOut::empty(resp);
    out.rect = tree_rect;
    out.content_size = Vec2::new(w, h);
    if !pick {
        return out;
    }
    out.nodes = layout
        .metas
        .iter()
        .enumerate()
        .map(|(i, n)| MindHit {
            line: n.line,
            rect: Rect::from_center_size(
                origin + layout.nodes[i].center.to_vec2(),
                layout.nodes[i].size,
            ),
        })
        .collect();
    let hit_at = |pos: Pos2| -> Option<MindHit> {
        layout
            .metas
            .iter()
            .enumerate()
            .rev()
            .find(|(i, _)| {
                let r = Rect::from_center_size(
                    origin + layout.nodes[*i].center.to_vec2(),
                    layout.nodes[*i].size,
                );
                r.contains(pos)
            })
            .map(|(i, n)| MindHit {
                line: n.line,
                rect: Rect::from_center_size(
                    origin + layout.nodes[i].center.to_vec2(),
                    layout.nodes[i].size,
                ),
            })
    };
    if out.response.clicked() {
        out.clicked = ui.ctx().pointer_latest_pos().and_then(hit_at);
    }
    if out.response.double_clicked() {
        out.double_clicked = ui.ctx().pointer_latest_pos().and_then(hit_at);
    }
    if out.response.secondary_clicked() {
        out.secondary_clicked = ui.ctx().pointer_latest_pos().and_then(hit_at);
    }
    if out.response.drag_started() {
        out.drag_started = ui.input(|i| i.pointer.press_origin()).and_then(hit_at);
    }
    out.hovered = out.response.hover_pos().and_then(hit_at);
    out
}

pub(crate) fn draw_mindmap(ui: &mut egui::Ui, code: &str, theme: &Theme) -> egui::Response {
    // 正文预览同样使用自动布局，忽略历史版本留下的手动坐标，避免节点重叠。
    let mut style = parse_mind_style(code);
    style.clear_positions();
    paint_mindmap(ui, code, theme, &style, None, false, 1.0, None).response
}

/// 画布编辑器专用：返回点击/双击命中的节点及其矩形。
pub(crate) fn mindmap_canvas(
    ui: &mut egui::Ui,
    code: &str,
    theme: &Theme,
    style: &MindStyle,
    selected_line: Option<usize>,
    zoom: f32,
    viewport_h: Option<f32>,
) -> MindCanvasOut {
    paint_mindmap(
        ui,
        code,
        theme,
        style,
        selected_line,
        true,
        zoom,
        viewport_h,
    )
}

/// 导出 SVG：复用同一套布局，把节点/连线/水印写成矢量文本。
/// 不依赖屏幕截图，因此导出图和编辑器里看到的版式完全一致。
pub(crate) fn mindmap_svg(
    ui: &mut egui::Ui,
    code: &str,
    theme: &Theme,
    style: &MindStyle,
    zoom: f32,
) -> String {
    fn esc(s: &str) -> String {
        s.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('"', "&quot;")
    }
    fn css(c: Color32) -> String {
        format!("#{:02x}{:02x}{:02x}", c.r(), c.g(), c.b())
    }
    let layout = cached_layout(ui, code, theme, style, zoom);
    let w = layout.size.x.max(1.0);
    let h = layout.size.y.max(1.0);
    let mut out = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w:.0}\" height=\"{h:.0}\" viewBox=\"0 0 {w:.0} {h:.0}\">"
    );
    let bg = style.bg.unwrap_or(Color32::WHITE);
    out.push_str(&format!(
        "<rect width=\"100%\" height=\"100%\" fill=\"{}\"/>",
        css(bg)
    ));
    // 连线
    for (i, n) in layout.metas.iter().enumerate() {
        let Some(parent) = n.parent else { continue };
        let a = layout.nodes[parent].center;
        let b = layout.nodes[i].center;
        let pw = layout.nodes[parent].size.x / 2.0;
        let cw = layout.nodes[i].size.x / 2.0;
        let color = style.line.unwrap_or_else(|| {
            let canvas = style.bg.unwrap_or(Color32::WHITE);
            mix(canvas, theme.text, 0.26)
        });
        // 导出与画布共用同一套骨架走线，避免 SVG 里组织结构图被画成逻辑图。
        let d = if style.skeleton.vertical() {
            let ph = layout.nodes[parent].size.y / 2.0;
            let ch = layout.nodes[i].size.y / 2.0;
            let up = style.skeleton.upward();
            let (start, end) = if up {
                (Pos2::new(a.x, a.y - ph), Pos2::new(b.x, b.y + ch))
            } else {
                (Pos2::new(a.x, a.y + ph), Pos2::new(b.x, b.y - ch))
            };
            if matches!(
                style.skeleton,
                MindSkeleton::TimelineDown | MindSkeleton::TimelineUp
            ) {
                format!(
                    "M {:.1} {:.1} L {:.1} {:.1}",
                    start.x, start.y, end.x, end.y
                )
            } else if matches!(
                style.skeleton,
                MindSkeleton::TreeDown | MindSkeleton::TreeUp | MindSkeleton::TreeTableDown
            ) {
                let mid = (start.y + end.y) / 2.0;
                format!(
                    "M {:.1} {:.1} L {:.1} {:.1} L {:.1} {:.1} L {:.1} {:.1}",
                    start.x, start.y, start.x, mid, end.x, mid, end.x, end.y
                )
            } else {
                let mid = (start.y + end.y) / 2.0;
                format!(
                    "M {:.1} {:.1} L {:.1} {:.1} L {:.1} {:.1} L {:.1} {:.1}",
                    start.x, start.y, start.x, mid, end.x, mid, end.x, end.y
                )
            }
        } else if matches!(
            style.skeleton,
            MindSkeleton::Radial | MindSkeleton::Network | MindSkeleton::Star
        ) {
            format!("M {:.1} {:.1} L {:.1} {:.1}", a.x, a.y, b.x, b.y)
        } else {
            let (sx, ex) = if n.side >= 0 {
                (a.x + pw, b.x - cw)
            } else {
                (a.x - pw, b.x + cw)
            };
            let straight = matches!(
                style.skeleton,
                MindSkeleton::LogicLine
                    | MindSkeleton::TreeFan
                    | MindSkeleton::TimelineRight
                    | MindSkeleton::TimelineLeft
                    | MindSkeleton::TimelineCenter
            );
            if straight {
                format!("M {:.1} {:.1} L {:.1} {:.1}", sx, a.y, ex, b.y)
            } else {
                let orth = matches!(
                    style.skeleton,
                    MindSkeleton::TreeRight
                        | MindSkeleton::TreeLeft
                        | MindSkeleton::TreeBoth
                        | MindSkeleton::TreeTableRight
                        | MindSkeleton::BracketRight
                        | MindSkeleton::BracketLeft
                        | MindSkeleton::FishboneRight
                        | MindSkeleton::FishboneLeft
                );
                if orth {
                    let mid = (sx + ex) / 2.0;
                    format!(
                        "M {:.1} {:.1} L {:.1} {:.1} L {:.1} {:.1} L {:.1} {:.1}",
                        sx, a.y, mid, a.y, mid, b.y, ex, b.y
                    )
                } else {
                    let mid = (sx + ex) / 2.0;
                    format!(
                        "M {:.1} {:.1} C {:.1} {:.1} {:.1} {:.1} {:.1} {:.1}",
                        sx, a.y, mid, a.y, mid, b.y, ex, b.y
                    )
                }
            }
        };
        out.push_str(&format!(
            "<path d=\"{d}\" fill=\"none\" stroke=\"{}\" stroke-width=\"{:.1}\"/>",
            css(color),
            if n.depth <= 1 {
                style.line_width * 1.35
            } else {
                style.line_width
            }
            .max(0.6)
                * zoom,
        ));
    }
    // 外框：虚线圆角矩形
    for &idx in &style.frames {
        let Some(node) = layout.nodes.get(idx) else {
            continue;
        };
        let r = Rect::from_center_size(node.center, node.size).expand((10.0 * zoom).max(6.0));
        let color = style.line.unwrap_or_else(|| mix(bg, theme.text, 0.30));
        out.push_str(&format!(
            "<rect x=\"{:.1}\" y=\"{:.1}\" width=\"{:.1}\" height=\"{:.1}\" rx=\"{:.1}\" fill=\"none\" stroke=\"{}\" stroke-width=\"{:.1}\" stroke-dasharray=\"6 4\"/>",
            r.min.x,
            r.min.y,
            r.width(),
            r.height(),
            (12.0 * zoom).min(r.height() / 2.0),
            css(color),
            (style.line_width * 0.9).max(1.0) * zoom,
        ));
    }
    // 节点
    for (i, n) in layout.metas.iter().enumerate() {
        let node = &layout.nodes[i];
        let r = Rect::from_center_size(node.center, node.size);
        let visual = node_paint(style, theme, n);
        let shape = style.shape;
        let bare = matches!(shape.kind(), ShapeKind::Lines | ShapeKind::Brackets);
        let text_fill = if bare {
            style
                .text_color
                .unwrap_or_else(|| mind_text_color(style.bg, theme.text))
        } else {
            visual.text
        };
        let fill = css(visual.fill);
        let border = css(visual.border);
        let bw = (visual.border_width * zoom).max(0.4);
        let dash = if style.dashed {
            " stroke-dasharray=\"6 4\""
        } else {
            ""
        };
        match shape.kind() {
            ShapeKind::Brackets => {
                if let Some((open, close)) = shape.brackets() {
                    let font = style.font_size as f32 * node_font_scale(n.depth) * zoom * 1.05;
                    let color = css(text_fill);
                    out.push_str(&format!(
                        "<text x=\"{:.1}\" y=\"{:.1}\" text-anchor=\"start\" dominant-baseline=\"central\" font-size=\"{font:.1}\" fill=\"{color}\">{}</text>",
                        r.left() + 4.0 * zoom,
                        r.center().y,
                        esc(open)
                    ));
                    out.push_str(&format!(
                        "<text x=\"{:.1}\" y=\"{:.1}\" text-anchor=\"end\" dominant-baseline=\"central\" font-size=\"{font:.1}\" fill=\"{color}\">{}</text>",
                        r.right() - 4.0 * zoom,
                        r.center().y,
                        esc(close)
                    ));
                }
            }
            ShapeKind::Lines => {
                for seg in shape.line_segments(r, zoom) {
                    out.push_str(&format!(
                        "<line x1=\"{:.1}\" y1=\"{:.1}\" x2=\"{:.1}\" y2=\"{:.1}\" stroke=\"{border}\" stroke-width=\"{bw:.1}\" />",
                        seg[0].x, seg[0].y, seg[1].x, seg[1].y
                    ));
                }
            }
            ShapeKind::Stack => {
                let back = Rect::from_min_max(r.min + egui::vec2(4.0 * zoom, -4.0 * zoom), r.max);
                for rr in [back, r] {
                    out.push_str(&format!(
                        "<rect x=\"{:.1}\" y=\"{:.1}\" width=\"{:.1}\" height=\"{:.1}\" rx=\"{:.1}\" fill=\"{fill}\" stroke=\"{border}\" stroke-width=\"{bw:.1}\"{dash} />",
                        rr.min.x,
                        rr.min.y,
                        rr.width(),
                        rr.height(),
                        3.0 * zoom
                    ));
                }
            }
            ShapeKind::Closed => {
                let pts = shape.points(r, zoom, n.depth);
                let attr = pts
                    .iter()
                    .map(|q| format!("{:.1},{:.1}", q.x, q.y))
                    .collect::<Vec<_>>()
                    .join(" ");
                out.push_str(&format!(
                    "<polygon points=\"{attr}\" fill=\"{fill}\" stroke=\"{border}\" stroke-width=\"{bw:.1}\"{dash} />"
                ));
                if shape.is_double() {
                    let inner = shape.points(r.shrink((4.0 * zoom).max(2.0)), zoom, n.depth);
                    let iattr = inner
                        .iter()
                        .map(|q| format!("{:.1},{:.1}", q.x, q.y))
                        .collect::<Vec<_>>()
                        .join(" ");
                    out.push_str(&format!(
                        "<polygon points=\"{iattr}\" fill=\"none\" stroke=\"{border}\" stroke-width=\"{:.1}\" />",
                        (1.0 * zoom).max(0.6)
                    ));
                }
            }
        }
        out.push_str(&format!(
            "<text x=\"{:.1}\" y=\"{:.1}\" text-anchor=\"middle\" dominant-baseline=\"central\" font-size=\"{:.1}\" font-family=\"{}\" fill=\"{}\"{}>{}</text>",
            r.center().x,
            r.center().y,
            style.font_size as f32 * node_font_scale(n.depth) * zoom,
            if style.mono { "monospace" } else if style.font_family == MindFont::System { "sans-serif" } else { style.font_family.label() },
            css(text_fill),
            if style.bold || n.depth == 0 {
                " font-weight=\"bold\""
            } else {
                ""
            },
            esc(layout.galleys[i].text()),
        ));
    }
    // 摘要：大括号 + 彩色气泡，颜色跟随所属分支。
    for s in &layout.summaries {
        let node = &layout.nodes[s.node];
        let meta = &layout.metas[s.node];
        let nr = Rect::from_center_size(node.center, node.size);
        let pr = summary_rect(nr, s.size, meta.side, zoom);
        let dir = if meta.side >= 0 { 1.0 } else { -1.0 };
        let x = if meta.side >= 0 {
            nr.right() + 4.0 * zoom
        } else {
            nr.left() - 4.0 * zoom
        };
        let w = (summary_gap(zoom) * 0.42).max(5.0 * zoom);
        let half = (pr.height().max(nr.height()) * 0.36).max(9.0 * zoom);
        let mid = nr.center().y;
        let (top, bottom) = (mid - half, mid + half);
        let k = (half * 0.55).max(4.0 * zoom);
        let tip = x + w * 1.5 * dir;
        let brace = style.line.unwrap_or_else(|| mix(bg, theme.text, 0.26));
        let d = format!(
            "M {:.1} {:.1} C {:.1} {:.1} {:.1} {:.1} {:.1} {:.1} C {:.1} {:.1} {:.1} {:.1} {:.1} {:.1}",
            x,
            top,
            x + w * dir,
            top,
            x + w * dir,
            mid - k,
            tip,
            mid,
            x + w * dir,
            mid + k,
            x + w * dir,
            bottom,
            x,
            bottom
        );
        out.push_str(&format!(
            "<path d=\"{d}\" fill=\"none\" stroke=\"{}\" stroke-width=\"{:.1}\"/>",
            css(brace),
            (style.line_width * 1.2).max(0.8) * zoom,
        ));
        let fill = style
            .theme
            .color(meta.branch, palette_color(theme, meta.branch));
        let text_color = style.text_color.unwrap_or_else(|| contrast_text(fill));
        let radius = (7.0 * zoom).min(pr.height() / 2.0);
        out.push_str(&format!(
            "<rect x=\"{:.1}\" y=\"{:.1}\" width=\"{:.1}\" height=\"{:.1}\" rx=\"{radius:.1}\" fill=\"{}\" />",
            pr.min.x,
            pr.min.y,
            pr.width(),
            pr.height(),
            css(fill),
        ));
        out.push_str(&format!(
            "<text x=\"{:.1}\" y=\"{:.1}\" text-anchor=\"middle\" dominant-baseline=\"central\" font-size=\"{:.1}\" fill=\"{}\">{}</text>",
            pr.center().x,
            pr.center().y,
            style.font_size as f32 * node_font_scale(meta.depth) * zoom,
            css(text_color),
            esc(s.galley.text()),
        ));
    }
    // 标注：节点上方的红色气泡 + 小尾巴
    for note in &layout.annotations {
        let node = &layout.nodes[note.node];
        let nr = Rect::from_center_size(node.center, node.size);
        let br = annotation_rect(nr, note.size, zoom);
        let cx = nr.center().x;
        out.push_str(&format!(
            "<polygon points=\"{:.1},{:.1} {:.1},{:.1} {:.1},{:.1}\" fill=\"{}\"/>",
            cx - 5.0 * zoom,
            br.bottom() - 1.0,
            cx + 5.0 * zoom,
            br.bottom() - 1.0,
            cx,
            nr.top() - 1.0,
            css(annotation_fill()),
        ));
        out.push_str(&format!(
            "<rect x=\"{:.1}\" y=\"{:.1}\" width=\"{:.1}\" height=\"{:.1}\" rx=\"{:.1}\" fill=\"{}\" />",
            br.min.x,
            br.min.y,
            br.width(),
            br.height(),
            (8.0 * zoom).min(br.height() / 2.0),
            css(annotation_fill()),
        ));
        out.push_str(&format!(
            "<text x=\"{:.1}\" y=\"{:.1}\" text-anchor=\"middle\" dominant-baseline=\"central\" font-size=\"{:.1}\" fill=\"#ffffff\">{}</text>",
            br.center().x,
            br.center().y,
            style.font_size as f32
                * node_font_scale(layout.metas[note.node].depth)
                * zoom,
            esc(note.galley.text()),
        ));
    }
    let wm = style.watermark.trim();
    if !wm.is_empty() {
        out.push_str(&format!(
            "<text x=\"{:.1}\" y=\"{:.1}\" text-anchor=\"middle\" font-size=\"{:.1}\" fill=\"{}\" opacity=\"0.18\" transform=\"rotate(-26 {:.1} {:.1})\">{}</text>",
            w / 2.0,
            h / 2.0,
            style.font_size as f32 * 3.0 * zoom,
            css(style.text_color.unwrap_or(theme.dim)),
            w / 2.0,
            h / 2.0,
            esc(wm),
        ));
    }
    out.push_str("</svg>");
    out
}

/// 旧的预览接口：只要单击行号时用得上，新编辑器直接用 `mindmap_canvas`。
#[allow(dead_code)]
pub(crate) fn mindmap_preview(
    ui: &mut egui::Ui,
    code: &str,
    theme: &Theme,
    selected_line: Option<usize>,
) -> Option<usize> {
    mindmap_canvas(
        ui,
        code,
        theme,
        &parse_mind_style(code),
        selected_line,
        1.0,
        None,
    )
    .clicked
    .map(|h| h.line)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_mindmap_keeps_source_lines() {
        let nodes = parse_mindmap(
            "mindmap\n    root((中心))\n        采集\n            网页剪藏\n        输出\n",
        );
        assert_eq!(nodes.len(), 4);
        assert_eq!(nodes[0].label, "中心");
        assert_eq!(nodes[0].depth, 0);
        assert_eq!(nodes[1].line, 2);
        assert_eq!(nodes[2].line, 3);
        assert_eq!(nodes[2].parent, Some(1));
        assert_eq!(nodes[3].line, 4);
        assert_eq!(nodes[3].branch, 3);
    }

    #[test]
    fn style_comment_roundtrips_and_ignores_bad_values() {
        let code = "mindmap\n    root((中心))\n        子节点";
        let mut style = MindStyle {
            skeleton: MindSkeleton::OrgUp,
            dir: MindDir::Both,
            theme: MindThemeKind::Forest,
            bg: hex_color("#F5F7FA"),
            shape: MindShape::Square,
            font_size: 20,
            fill: Some(Color32::from_rgb(58, 126, 201)),
            border: Some(Color32::from_rgb(31, 42, 68)),
            border_width: 2.0,
            line: Some(Color32::from_rgb(214, 92, 74)),
            line_width: 2.5,
            positions: Vec::new(),
            ..Default::default()
        };
        style.set_position(1, Vec2::new(120.5, 48.0));
        style.set_position(0, Vec2::new(32.0, 64.0));
        let styled = with_mind_style(code, &style);
        assert!(styled.starts_with("@style"));
        assert!(styled.contains("@pos 0=32.0,64.0 1=120.5,48.0"));
        assert!(
            styled.contains("skeleton=org-up"),
            "骨架应随样式写回：{styled}"
        );
        assert!(styled.contains("font=20"), "字号应随样式写回：{styled}");
        assert!(
            styled.contains("fill=#3a7ec9")
                && styled.contains("border=#1f2a44")
                && styled.contains("bw=2")
                && styled.contains("line=#d65c4a")
                && styled.contains("lw=2.5"),
            "主题样式应随样式写回：{styled}"
        );
        assert_eq!(parse_mind_style(&styled), style);
        assert_eq!(parse_mindmap(&styled).len(), 2, "注释行不该变成节点");

        let broken = "mindmap\n%% markd-style layout=sideways bg=oops\n    root";
        assert_eq!(parse_mind_style(broken).dir, MindDir::Both);
        assert_eq!(parse_mind_style(broken).bg, None);
    }

    #[test]
    fn style_text_extras_and_watermark_roundtrip() {
        let code = "mindmap\n    中心";
        let mut style = MindStyle {
            mono: true,
            bold: true,
            italic: true,
            underline: true,
            dashed: true,
            text_color: Some(Color32::from_rgb(214, 92, 74)),
            watermark: "内部资料".to_string(),
            ..Default::default()
        };
        let styled = with_mind_style(code, &style);
        assert!(styled.contains("mono=1 bold=1 italic=1 underline=1 dashed=1"));
        assert!(styled.contains("color=#d65c4a"));
        assert!(styled.contains("@watermark 内部资料"));
        assert_eq!(parse_mind_style(&styled), style);

        style.watermark.clear();
        let cleared = with_mind_style(&styled, &style);
        assert!(!cleared.contains(WATERMARK_PREFIX), "空水印应移除旧水印行");
        assert_eq!(parse_mind_style(&cleared), style);
    }

    #[test]
    fn summary_directive_roundtrip_and_layout_expands() {
        let code = "mindmap\n    中心\n        分支主题";
        let mut style = MindStyle::default();
        style.set_summary(1, "概要");
        let styled = with_mind_style(code, &style);
        assert!(
            styled.contains("@summary 1 概要"),
            "摘要应随样式写回：{styled}"
        );
        assert_eq!(parse_mind_style(&styled), style);

        let theme = Theme::get(crate::theme::ThemeKind::Light);
        egui::__run_test_ui(|ui| {
            let layout = cached_layout(ui, "中心\n    分支主题", &theme, &style, 1.0);
            assert_eq!(layout.summaries.len(), 1);
            let s = &layout.summaries[0];
            assert_eq!(s.node, 1, "摘要挂在第二个节点上");
            let node = &layout.nodes[s.node];
            let pill = summary_rect(
                Rect::from_center_size(node.center, node.size),
                s.size,
                layout.metas[s.node].side,
                1.0,
            );
            assert!(
                pill.right() <= layout.size.x + 0.1,
                "气泡不能被画布裁掉：{pill:?} / {:?}",
                layout.size
            );
        });

        // 留空即删除摘要。
        style.set_summary(1, "  ");
        assert!(style.summaries.is_empty());
    }

    #[test]
    fn frame_directive_roundtrip() {
        let code = "mindmap\n    中心\n        分支主题";
        let mut style = MindStyle::default();
        style.toggle_frame(1);
        let styled = with_mind_style(code, &style);
        assert!(styled.contains("@frame 1"), "外框应随样式写回：{styled}");
        assert_eq!(parse_mind_style(&styled), style);
        assert_eq!(parse_mindmap(&styled).len(), 2, "指令行不该变成节点");

        style.toggle_frame(1);
        assert!(style.frames.is_empty());
    }

    #[test]
    fn annotation_directive_roundtrip_and_layout() {
        let code = "mindmap\n    中心\n        分支主题";
        let mut style = MindStyle::default();
        style.set_annotation(1, "重点说明");
        let styled = with_mind_style(code, &style);
        assert!(
            styled.contains("@note 1 重点说明"),
            "标注应随样式写回：{styled}"
        );
        assert_eq!(parse_mind_style(&styled), style);
        assert_eq!(parse_mindmap(&styled).len(), 2, "指令行不该变成节点");

        let theme = Theme::get(crate::theme::ThemeKind::Light);
        egui::__run_test_ui(|ui| {
            let layout = cached_layout(ui, "中心\n    分支主题", &theme, &style, 1.0);
            assert_eq!(layout.annotations.len(), 1);
            let note = &layout.annotations[0];
            assert_eq!(note.node, 1);
            let node = &layout.nodes[note.node];
            let bubble = annotation_rect(
                Rect::from_center_size(node.center, node.size),
                note.size,
                1.0,
            );
            assert!(
                bubble.top() >= 0.0 && bubble.right() <= layout.size.x + 0.1,
                "标注气泡不能被画布裁掉：{bubble:?} / {:?}",
                layout.size
            );
        });

        // 留空即删除标注。
        style.set_annotation(1, " ");
        assert!(style.annotations.is_empty());
    }

    #[test]
    fn all_shapes_serialize_and_geometry_is_valid() {
        let code = "mindmap\n    中心\n        分支主题";
        for shape in MindShape::ALL {
            let mut style = MindStyle::default();
            style.shape = shape;
            let styled = with_mind_style(code, &style);
            assert_eq!(
                parse_mind_style(&styled).shape,
                shape,
                "形状 {} 序列化后应能还原",
                shape.label()
            );
            egui::__run_test_ui(|ui| {
                let r = Rect::from_min_size(egui::pos2(10.0, 10.0), egui::vec2(120.0, 40.0));
                match shape.kind() {
                    ShapeKind::Closed => {
                        let pts = shape.points(r, 1.0, 1);
                        assert!(pts.len() >= 4, "{} 的轮廓点太少", shape.label());
                        assert!(
                            pts.iter().all(|p| p.x.is_finite() && p.y.is_finite()),
                            "{} 的轮廓点出现 NaN",
                            shape.label()
                        );
                    }
                    ShapeKind::Lines => {
                        assert!(!shape.line_segments(r, 1.0).is_empty());
                    }
                    ShapeKind::Brackets => {
                        assert!(shape.brackets().is_some());
                    }
                    ShapeKind::Stack => {}
                }
                paint_shape_icon(ui.painter(), shape, r, Color32::BLACK, 1.0);
            });
        }
    }

    #[test]
    fn convex_fill_keeps_boundary_only() {
        let r = Rect::from_min_size(egui::pos2(10.0, 10.0), egui::vec2(120.0, 40.0));
        for shape in MindShape::ALL {
            if shape.kind() != ShapeKind::Closed || !shape.is_convex() {
                continue;
            }
            let pts = shape.points(r, 1.0, 1);
            match filled_polygon(&pts, Color32::BLACK, true) {
                egui::Shape::Path(p) => assert_eq!(
                    p.points.len(),
                    pts.len(),
                    "{} 的填充路径不应额外插入质心",
                    shape.label()
                ),
                _ => panic!("{} 的凸多边形应走 PathShape 填充", shape.label()),
            }
        }
    }

    #[test]
    fn root_node_is_centered_in_canvas() {
        let theme = Theme::get(crate::theme::ThemeKind::Light);
        egui::__run_test_ui(|ui| {
            let layout = cached_layout(
                ui,
                "mindmap\n    root((中心))\n        采集\n        输出",
                &theme,
                &MindStyle::default(),
                1.0,
            );
            let root = layout.nodes[0].center;
            assert!(
                (root.x - layout.size.x / 2.0).abs() < 0.1,
                "中心主题应水平居中：{root:?} / {:?}",
                layout.size
            );
            assert!(
                (root.y - layout.size.y / 2.0).abs() < 0.1,
                "中心主题应垂直居中：{root:?} / {:?}",
                layout.size
            );
        });
    }

    #[test]
    fn contour_shift_separates_siblings() {
        // 上一棵子树在 depth 1 延伸到 y=40，新子树从 y=-10 开始 →
        // 至少下移 40 + 22(SIBLING_GAP) + 10 = 72。
        let acc = vec![(-10.0, 10.0), (20.0, 40.0)];
        let contours = vec![(-5.0, 5.0), (-10.0, -5.0)];
        let shift = shift_for(&acc, &contours, SIBLING_GAP);
        assert!((shift - 72.0).abs() < 0.01, "shift={shift}");
    }

    #[test]
    fn auto_layout_never_overlaps_nodes() {
        let theme = Theme::get(crate::theme::ThemeKind::Light);
        // 多个一级分支、每个分支两个孩子：根节点曾因为没进 entries 全部堆在 y=0，
        // 表现为分支互相盖住。这里直接检查任意两个节点矩形都不相交。
        let codes = [
            "中心主题\n    采集\n        网页剪藏\n        手动录入\n    整理\n        标签体系\n        双向链接\n    输出\n        文章\n        演示文稿\n    新节点",
            // 兄弟节点名字完全相同时，也不能因为子树指纹相同而复用同一个位置。
            "中心主题\n    分支主题\n    分支主题\n    分支主题\n    分支主题",
        ];
        for code in codes {
            for skeleton in [
                MindSkeleton::Logic,
                MindSkeleton::LogicLine,
                MindSkeleton::OrgDown,
                MindSkeleton::OrgUp,
                MindSkeleton::OrgRight,
                MindSkeleton::OrgLeft,
                MindSkeleton::TreeRight,
                MindSkeleton::TreeLeft,
                MindSkeleton::TreeDown,
                MindSkeleton::TreeUp,
                MindSkeleton::TreeBoth,
                MindSkeleton::TreeFan,
                MindSkeleton::FishboneRight,
                MindSkeleton::FishboneLeft,
                MindSkeleton::TimelineDown,
                MindSkeleton::TimelineUp,
                MindSkeleton::TimelineRight,
                MindSkeleton::TimelineLeft,
                MindSkeleton::TimelineCenter,
                MindSkeleton::CenterMap,
                MindSkeleton::BracketRight,
                MindSkeleton::BracketLeft,
                MindSkeleton::TreeTableDown,
                MindSkeleton::TreeTableRight,
            ] {
                for dir in [MindDir::Both, MindDir::Right, MindDir::Left] {
                    let style = MindStyle {
                        skeleton,
                        dir,
                        ..Default::default()
                    };
                    egui::__run_test_ui(|ui| {
                        let layout = cached_layout(ui, code, &theme, &style, 1.0);
                        // 组织结构图 / 树形图 / 时间轴的根必须落在对应方向的最外侧。
                        let root = layout.nodes[0].center;
                        let child = layout.nodes[1].center;
                        let both = skeleton.both_sides(dir) || skeleton == MindSkeleton::CenterMap;
                        let logic =
                            matches!(skeleton, MindSkeleton::Logic | MindSkeleton::LogicLine);
                        if skeleton.vertical() {
                            if skeleton.upward() {
                                assert!(root.y > child.y, "{skeleton:?} 根应在最下方");
                            } else {
                                assert!(root.y < child.y, "{skeleton:?} 根应在最上方");
                            }
                        } else if both {
                            // 双侧布局根在中间，不做左右断言。
                        } else if skeleton.fixed_left() || (logic && dir == MindDir::Left) {
                            assert!(root.x > child.x, "{skeleton:?} 根应在右侧");
                        } else {
                            assert!(root.x < child.x, "{skeleton:?} 根应在左侧");
                        }
                        for i in 0..layout.nodes.len() {
                            for j in (i + 1)..layout.nodes.len() {
                                let a = egui::Rect::from_center_size(
                                    layout.nodes[i].center,
                                    layout.nodes[i].size,
                                );
                                let b = egui::Rect::from_center_size(
                                    layout.nodes[j].center,
                                    layout.nodes[j].size,
                                );
                                assert!(
                                    !a.intersects(b),
                                    "{skeleton:?}/{dir:?} 布局里节点 {i} 与 {j} 重叠：{a:?} / {b:?}"
                                );
                            }
                        }
                    });
                }
            }
        }
    }
}
