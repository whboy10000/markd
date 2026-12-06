use crate::prelude::*;
use super::*;


/// 节点形状：覆盖参考图里的整组形状（基础框、双层框、线、几何图形、箭头、括号等）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum MindShape {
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
pub enum ShapeKind {
    Closed,
    Lines,
    Brackets,
    Stack,
}

impl MindShape {
    /// 形状选择器里的顺序，和参考图逐行一一对应。
    pub const ALL: [Self; 35] = [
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

    pub fn label(self) -> &'static str {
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

    pub fn parse(s: &str) -> Option<Self> {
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

    pub fn token(self) -> &'static str {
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

    pub fn kind(self) -> ShapeKind {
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

    pub fn is_double(self) -> bool {
        matches!(
            self,
            Self::DoubleRect | Self::DoubleRound | Self::DoubleCapsule
        )
    }

    /// 轮廓是否凸多边形。凹形状不能用带质心的扇形路径直接填充，
    /// 否则抗锯齿会在质心到首尾点的连线上「擦」出一个白色三角。
    pub fn is_convex(self) -> bool {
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
    pub fn size_scale(self) -> (f32, f32) {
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
    pub fn bracket_extra(self) -> f32 {
        if self.kind() == ShapeKind::Brackets {
            26.0
        } else {
            0.0
        }
    }

    /// 括号类形状：返回左右两侧要画的分隔符。
    pub fn brackets(self) -> Option<(&'static str, &'static str)> {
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
    pub fn points(self, r: Rect, zoom: f32, depth: usize) -> Vec<Pos2> {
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

    pub fn line_segments(self, r: Rect, zoom: f32) -> Vec<[Pos2; 2]> {
        let y = r.bottom() - 3.0 * zoom;
        let seg = |dy: f32| [egui::pos2(r.left(), y + dy), egui::pos2(r.right(), y + dy)];
        match self {
            Self::DoubleLine => vec![seg(-3.0 * zoom), seg(0.0)],
            _ => vec![seg(0.0)],
        }
    }
}
