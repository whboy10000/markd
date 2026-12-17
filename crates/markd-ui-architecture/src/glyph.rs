//! 参数化装饰形状。
//!
//! 侧栏「基本图形形状」里的图形数量很多，且大多是同一族的参数变体（圆角、边数、角数）。
//! 与其给每种形状加一个 `NodeShape` 变体并把九处 `match` 全部改一遍，这里用一个可序列化的
//! `ShapeGlyph` 描述形状，画布节点与侧栏图标共用 `paint_glyph` 一套绘制，新增形状只需加数据。
//!
//! `NodeShape` 仍是节点的语义形状（决定锚点、连线走向、默认配色）；`glyph` 只是覆盖外观轮廓。

use egui::{Color32, Pos2, Rect, Stroke, Vec2, pos2, vec2};
use std::f32::consts::TAU;

/// 可序列化的参数化形状。字段都用整数，便于写进 `@glyph` 指令且可读。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShapeGlyph {
    /// 圆角矩形：`round` 是圆角占短边的百分比（0=直角，100=胶囊）。
    Rect { round: u8 },
    /// 椭圆 / 圆环：`ring` 表示同心双线，`heavy` 表示加粗。
    Ellipse { ring: bool, heavy: bool },
    /// 正多边形：`sides` 边，`rot` 旋转角度，
    /// `skew` 0=正 1=平行四边形 2=梯形 3=直角三角形 4=倒三角。
    Polygon { sides: u8, rot: i16, skew: u8 },
    /// 星形：`points` 角，`inner` 内半径百分比，`rot` 旋转角度。
    Star { points: u8, inner: u8, rot: i16 },
    /// 齿轮：`teeth` 齿，`inner` 齿谷半径百分比。
    Gear { teeth: u8, inner: u8 },
    /// 花朵：`petals` 瓣。
    Flower { petals: u8 },
    Heart,
    Moon,
    Drop,
    Shield,
    Lightning,
    Cross,
    Plus,
    Chevron,
    Crown,
    Wave,
    SWave,
    Cloud,
    /// 对话气泡：`round` 为 true 用椭圆气泡，false 用圆角方气泡。
    Callout { round: bool },
    /// 双线矩形：`round` 为圆角百分比。
    DoubleRect { round: u8 },
    /// 网格填充：`kind` 0=菱形 1=六边形 2=五边形。
    Grid { kind: u8 },
    /// 扇形：`half` 为 true 是半圆，false 是四分之一圆。
    Pie { half: bool },
    /// 卷角文档。
    Note,
    // —— 基本流程图形状（Visio 风格）——
    /// 磁带 / 显示：顶部平、底部波浪。
    Tape,
    /// 预定义处理：矩形带两条内竖线。
    Predefined,
    /// 子流程：矩形两侧带竖条。
    Subprocess,
    /// 手动操作：火柴人。
    Person,
    /// 手动输入：圆头 + 圆角身体。
    PersonRound,
    /// 判断结果：椭圆内写 Yes。
    YesOval,
    /// 数据库：竖圆柱。
    Cylinder,
    /// 存储数据：左右两边内凹。
    CurvedSides,
    /// 连线：圆带一条短尾。
    CircleTail,
    /// 数据库：横圆柱。
    CylinderH,
    /// 标签：横向五边形（右尖）。
    Tag,
    /// 双横线（准备）。
    DoubleLine,
    /// 页外引用：向下五边形。
    PentagonDown,
    /// 右向箭头。
    ArrowRight,
    /// 文档（带文字行）。
    DocLines,
    /// 弧线（连接线）。
    Arc,
    /// 大括号：`left` 为 true 是 `{`，false 是 `}`。
    Brace { left: bool },
}

impl Default for ShapeGlyph {
    fn default() -> Self {
        Self::Rect { round: 30 }
    }
}

impl ShapeGlyph {
    /// 紧凑可读的 token，写进 `@glyph n0 <token>`。
    pub fn as_token(self) -> String {
        match self {
            Self::Rect { round } => format!("rect:{round}"),
            Self::Ellipse { ring, heavy } => {
                format!("ellipse:{}:{}", u8::from(ring), u8::from(heavy))
            }
            Self::Polygon { sides, rot, skew } => format!("poly:{sides}:{rot}:{skew}"),
            Self::Star { points, inner, rot } => format!("star:{points}:{inner}:{rot}"),
            Self::Gear { teeth, inner } => format!("gear:{teeth}:{inner}"),
            Self::Flower { petals } => format!("flower:{petals}"),
            Self::Heart => "heart".into(),
            Self::Moon => "moon".into(),
            Self::Drop => "drop".into(),
            Self::Shield => "shield".into(),
            Self::Lightning => "lightning".into(),
            Self::Cross => "cross".into(),
            Self::Plus => "plus".into(),
            Self::Chevron => "chevron".into(),
            Self::Crown => "crown".into(),
            Self::Wave => "wave".into(),
            Self::SWave => "swave".into(),
            Self::Cloud => "cloud".into(),
            Self::Callout { round } => format!("callout:{}", u8::from(round)),
            Self::DoubleRect { round } => format!("drect:{round}"),
            Self::Grid { kind } => format!("grid:{kind}"),
            Self::Pie { half } => format!("pie:{}", u8::from(half)),
            Self::Note => "note".into(),
            Self::Tape => "tape".into(),
            Self::Predefined => "predefined".into(),
            Self::Subprocess => "subprocess".into(),
            Self::Person => "person".into(),
            Self::PersonRound => "person_round".into(),
            Self::YesOval => "yes_oval".into(),
            Self::Cylinder => "cylinder".into(),
            Self::CurvedSides => "curved_sides".into(),
            Self::CircleTail => "circle_tail".into(),
            Self::CylinderH => "cylinder_h".into(),
            Self::Tag => "tag".into(),
            Self::DoubleLine => "double_line".into(),
            Self::PentagonDown => "pentagon_down".into(),
            Self::ArrowRight => "arrow_right".into(),
            Self::DocLines => "doc_lines".into(),
            Self::Arc => "arc".into(),
            Self::Brace { left } => format!("brace:{}", u8::from(left)),
        }
    }

    /// token 解析；未知 token 返回 None，由调用方忽略。
    pub fn from_token(token: &str) -> Option<Self> {
        fn u8at(p: &[&str], i: usize) -> Option<u8> {
            p.get(i)?.parse().ok()
        }
        fn i16at(p: &[&str], i: usize) -> Option<i16> {
            p.get(i)?.parse().ok()
        }
        fn flagat(p: &[&str], i: usize) -> Option<bool> {
            u8at(p, i).map(|v| v != 0)
        }
        let t = token.trim().to_ascii_lowercase();
        let p: Vec<&str> = t.split(':').collect();
        let head = *p.first()?;
        Some(match head {
            "rect" => Self::Rect { round: u8at(&p, 1)? },
            "ellipse" => Self::Ellipse {
                ring: flagat(&p, 1)?,
                heavy: flagat(&p, 2)?,
            },
            "poly" => Self::Polygon {
                sides: u8at(&p, 1)?,
                rot: i16at(&p, 2)?,
                skew: u8at(&p, 3)?,
            },
            "star" => Self::Star {
                points: u8at(&p, 1)?,
                inner: u8at(&p, 2)?,
                rot: i16at(&p, 3)?,
            },
            "gear" => Self::Gear {
                teeth: u8at(&p, 1)?,
                inner: u8at(&p, 2)?,
            },
            "flower" => Self::Flower { petals: u8at(&p, 1)? },
            "heart" => Self::Heart,
            "moon" => Self::Moon,
            "drop" => Self::Drop,
            "shield" => Self::Shield,
            "lightning" => Self::Lightning,
            "cross" => Self::Cross,
            "plus" => Self::Plus,
            "chevron" => Self::Chevron,
            "crown" => Self::Crown,
            "wave" => Self::Wave,
            "swave" => Self::SWave,
            "cloud" => Self::Cloud,
            "callout" => Self::Callout { round: flagat(&p, 1)? },
            "drect" => Self::DoubleRect { round: u8at(&p, 1)? },
            "grid" => Self::Grid { kind: u8at(&p, 1)? },
            "pie" => Self::Pie { half: flagat(&p, 1)? },
            "note" => Self::Note,
            "tape" => Self::Tape,
            "predefined" => Self::Predefined,
            "subprocess" => Self::Subprocess,
            "person" => Self::Person,
            "person_round" | "person-round" => Self::PersonRound,
            "yes_oval" | "yes-oval" => Self::YesOval,
            "cylinder" => Self::Cylinder,
            "curved_sides" | "curved-sides" => Self::CurvedSides,
            "circle_tail" | "circle-tail" => Self::CircleTail,
            "cylinder_h" | "cylinder-h" => Self::CylinderH,
            "tag" => Self::Tag,
            "double_line" | "double-line" => Self::DoubleLine,
            "pentagon_down" | "pentagon-down" => Self::PentagonDown,
            "arrow_right" | "arrow-right" => Self::ArrowRight,
            "doc_lines" | "doc-lines" => Self::DocLines,
            "arc" => Self::Arc,
            "brace" => Self::Brace { left: flagat(&p, 1)? },
            _ => return None,
        })
    }
}

fn regular(c: Pos2, r: Vec2, sides: u8, rot_deg: f32) -> Vec<Pos2> {
    let n = sides.max(3) as usize;
    (0..n)
        .map(|i| {
            let a = rot_deg.to_radians() + i as f32 * TAU / n as f32;
            pos2(c.x + r.x * a.cos(), c.y + r.y * a.sin())
        })
        .collect()
}

fn star(c: Pos2, r: Vec2, points: u8, inner: f32, rot_deg: f32) -> Vec<Pos2> {
    let n = points.max(3) as usize;
    let ratio = (inner / 100.0).clamp(0.05, 0.95);
    let mut out = Vec::with_capacity(n * 2);
    for i in 0..n * 2 {
        let a = rot_deg.to_radians() + i as f32 * TAU / (n * 2) as f32;
        let k = if i % 2 == 0 { 1.0 } else { ratio };
        out.push(pos2(c.x + r.x * k * a.cos(), c.y + r.y * k * a.sin()));
    }
    out
}

fn gear(c: Pos2, r: Vec2, teeth: u8, inner: f32) -> Vec<Pos2> {
    let n = teeth.max(6) as usize;
    let valley = (inner / 100.0).clamp(0.4, 0.9);
    let mut out = Vec::with_capacity(n * 4);
    // 每个齿四段：谷→齿起→齿顶→齿落，形成方形齿。
    for i in 0..n {
        let base = i as f32 * TAU / n as f32;
        let step = TAU / n as f32;
        for (frac, k) in [(0.0, valley), (0.22, valley), (0.28, 1.0), (0.72, 1.0), (0.78, valley)] {
            let a = base + step * frac;
            out.push(pos2(c.x + r.x * k * a.cos(), c.y + r.y * k * a.sin()));
        }
    }
    out
}

/// 把 0..1 归一化点映射到矩形内。
fn norm(rect: Rect, pts: &[(f32, f32)]) -> Vec<Pos2> {
    pts.iter()
        .map(|(x, y)| pos2(rect.left() + rect.width() * x, rect.top() + rect.height() * y))
        .collect()
}

fn poly_path(painter: &egui::Painter, pts: Vec<Pos2>, stroke: Stroke, fill: Color32) {
    painter.add(egui::Shape::Path(egui::epaint::PathShape {
        points: pts,
        closed: true,
        fill,
        stroke: stroke.into(),
    }));
}

/// 圆柱（数据库符号）：`horizontal` 控制椭圆端面在左右还是上下。
fn paint_cylinder(
    painter: &egui::Painter,
    rect: Rect,
    stroke: Stroke,
    fill: Color32,
    horizontal: bool,
) {
    let c = rect.center();
    if horizontal {
        // 左右端面为窄椭圆，中间为矩形。
        let cap = rect.height() * 0.16;
        let body = Rect::from_min_max(
            pos2(rect.left() + cap, rect.top()),
            pos2(rect.right() - cap, rect.bottom()),
        );
        painter.rect_filled(body, 0.0, fill);
        painter.rect_stroke(body, 0.0, stroke, egui::StrokeKind::Inside);
        for x in [rect.left() + cap, rect.right() - cap] {
            painter.add(egui::Shape::ellipse_filled(pos2(x, c.y), vec2(cap, rect.height() * 0.5), fill));
            painter.add(egui::Shape::ellipse_stroke(pos2(x, c.y), vec2(cap, rect.height() * 0.5), stroke));
        }
    } else {
        let cap = rect.width() * 0.16;
        let body = Rect::from_min_max(
            pos2(rect.left(), rect.top() + cap),
            pos2(rect.right(), rect.bottom() - cap),
        );
        painter.rect_filled(body, 0.0, fill);
        painter.rect_stroke(body, 0.0, stroke, egui::StrokeKind::Inside);
        for y in [rect.top() + cap, rect.bottom() - cap] {
            painter.add(egui::Shape::ellipse_filled(pos2(c.x, y), vec2(rect.width() * 0.5, cap), fill));
            painter.add(egui::Shape::ellipse_stroke(pos2(c.x, y), vec2(rect.width() * 0.5, cap), stroke));
        }
    }
}

/// 形状的轮廓点；矩形/椭圆等返回空，由调用方用外接矩形或椭圆做命中。
pub fn glyph_polygon(glyph: ShapeGlyph, rect: Rect) -> Vec<Pos2> {
    let c = rect.center();
    let r = rect.size() * 0.5;
    match glyph {
        ShapeGlyph::Polygon { sides, rot, skew } => match skew {
            1 => vec![
                pos2(rect.left() + rect.width() * 0.2, rect.top()),
                pos2(rect.right(), rect.top()),
                pos2(rect.left() + rect.width() * 0.8, rect.bottom()),
                pos2(rect.left(), rect.bottom()),
            ],
            2 => vec![
                pos2(rect.left() + rect.width() * 0.22, rect.top()),
                pos2(rect.right() - rect.width() * 0.22, rect.top()),
                pos2(rect.right(), rect.bottom()),
                pos2(rect.left(), rect.bottom()),
            ],
            3 => vec![
                rect.left_top(),
                rect.right_top(),
                rect.left_bottom(),
            ],
            4 => vec![
                rect.left_bottom(),
                rect.right_bottom(),
                pos2(c.x, rect.top()),
            ],
            _ => regular(c, r, sides, rot as f32),
        },
        ShapeGlyph::Star { points, inner, rot } => star(c, r, points, inner as f32, rot as f32),
        ShapeGlyph::Gear { teeth, inner } => gear(c, r, teeth, inner as f32),
        ShapeGlyph::Heart => norm(rect, HEART),
        ShapeGlyph::Moon => norm(rect, MOON),
        ShapeGlyph::Drop => norm(rect, DROP),
        ShapeGlyph::Shield => norm(rect, SHIELD),
        ShapeGlyph::Lightning => norm(rect, LIGHTNING),
        ShapeGlyph::Cross => norm(rect, CROSS),
        ShapeGlyph::Plus => norm(rect, PLUS),
        ShapeGlyph::Chevron => norm(rect, CHEVRON),
        ShapeGlyph::Crown => norm(rect, CROWN),
        ShapeGlyph::Wave => norm(rect, WAVE),
        ShapeGlyph::SWave => Vec::new(),
        ShapeGlyph::Cloud => norm(rect, CLOUD),
        ShapeGlyph::Pie { half } => {
            let mut pts = vec![pos2(c.x, c.y)];
            let (a0, a1) = if half { (0.0, std::f32::consts::PI) } else { (0.0, std::f32::consts::FRAC_PI_2) };
            let steps = 16;
            for i in 0..=steps {
                let a = a0 + (a1 - a0) * i as f32 / steps as f32;
                pts.push(pos2(c.x + r.x * a.cos(), c.y + r.y * a.sin()));
            }
            pts
        }
        ShapeGlyph::Tag => vec![
            rect.left_top(),
            pos2(rect.right(), c.y),
            rect.left_bottom(),
        ],
        ShapeGlyph::PentagonDown => norm(rect, PENTAGON_DOWN),
        ShapeGlyph::ArrowRight => norm(rect, ARROW_RIGHT),
        ShapeGlyph::Cylinder | ShapeGlyph::CylinderH | ShapeGlyph::CurvedSides
        | ShapeGlyph::CircleTail | ShapeGlyph::Tape | ShapeGlyph::Predefined
        | ShapeGlyph::Subprocess | ShapeGlyph::Person | ShapeGlyph::PersonRound
        | ShapeGlyph::YesOval | ShapeGlyph::DoubleLine | ShapeGlyph::DocLines
        | ShapeGlyph::Arc | ShapeGlyph::Brace { .. } => Vec::new(),
        _ => Vec::new(),
    }
}

/// 是否按多边形做命中（而不是外接矩形/椭圆）。
pub fn glyph_is_polygon(glyph: ShapeGlyph) -> bool {
    !matches!(
        glyph,
        ShapeGlyph::Rect { .. }
            | ShapeGlyph::Ellipse { .. }
            | ShapeGlyph::Flower { .. }
            | ShapeGlyph::DoubleRect { .. }
            | ShapeGlyph::Grid { .. }
            | ShapeGlyph::SWave
            | ShapeGlyph::Callout { .. }
    )
}

/// 统一绘制：侧栏图标与画布节点共用。
pub fn paint_glyph(painter: &egui::Painter, rect: Rect, glyph: ShapeGlyph, stroke: Stroke, fill: Color32) {
    let c = rect.center();
    let r = rect.size() * 0.5;
    let line = |a, b| painter.line_segment([a, b], stroke);
    match glyph {
        ShapeGlyph::Rect { round } => {
            let radius = r.x.min(r.y) * (round as f32 / 100.0);
            painter.rect_filled(rect, radius, fill);
            painter.rect_stroke(rect, radius, stroke, egui::StrokeKind::Inside);
        }
        ShapeGlyph::Ellipse { ring, heavy } => {
            let s = if heavy {
                Stroke::new(stroke.width * 2.2, stroke.color)
            } else {
                stroke
            };
            painter.add(egui::Shape::ellipse_filled(c, r, fill));
            painter.add(egui::Shape::ellipse_stroke(c, r, s));
            if ring {
                painter.add(egui::Shape::ellipse_stroke(c, r * 0.66, s));
            }
        }
        ShapeGlyph::Polygon { .. } => {
            poly_path(painter, glyph_polygon(glyph, rect), stroke, fill);
        }
        ShapeGlyph::Star { points, inner, rot } => {
            poly_path(painter, star(c, r, points, inner as f32, rot as f32), stroke, fill);
        }
        ShapeGlyph::Gear { teeth, inner } => {
            poly_path(painter, gear(c, r, teeth, inner as f32), stroke, fill);
        }
        ShapeGlyph::Flower { petals } => {
            let n = petals.max(3) as usize;
            let pr = r.x.min(r.y) * 0.52;
            let orbit = r.x.min(r.y) - pr;
            for i in 0..n {
                let a = i as f32 * TAU / n as f32;
                let pc = pos2(c.x + orbit * a.cos(), c.y + orbit * a.sin());
                painter.add(egui::Shape::circle_filled(pc, pr, fill));
                painter.add(egui::Shape::circle_stroke(pc, pr, stroke));
            }
            painter.add(egui::Shape::circle_filled(c, pr * 0.9, fill));
            painter.add(egui::Shape::circle_stroke(c, pr * 0.9, stroke));
        }
        ShapeGlyph::Heart => poly_path(painter, norm(rect, HEART), stroke, fill),
        ShapeGlyph::Moon => poly_path(painter, norm(rect, MOON), stroke, fill),
        ShapeGlyph::Drop => poly_path(painter, norm(rect, DROP), stroke, fill),
        ShapeGlyph::Shield => poly_path(painter, norm(rect, SHIELD), stroke, fill),
        ShapeGlyph::Lightning => poly_path(painter, norm(rect, LIGHTNING), stroke, fill),
        ShapeGlyph::Cross => poly_path(painter, norm(rect, CROSS), stroke, fill),
        ShapeGlyph::Plus => poly_path(painter, norm(rect, PLUS), stroke, fill),
        ShapeGlyph::Chevron => poly_path(painter, norm(rect, CHEVRON), stroke, fill),
        ShapeGlyph::Crown => poly_path(painter, norm(rect, CROWN), stroke, fill),
        ShapeGlyph::Wave => poly_path(painter, norm(rect, WAVE), stroke, fill),
        ShapeGlyph::SWave => {
            let pts: Vec<Pos2> = (0..=24)
                .map(|i| {
                    let t = i as f32 / 24.0;
                    let x = rect.left() + rect.width() * t;
                    let y = c.y + r.y * 0.55 * (t * TAU).sin();
                    pos2(x, y)
                })
                .collect();
            painter.add(egui::Shape::Path(egui::epaint::PathShape {
                points: pts,
                closed: false,
                fill: Color32::TRANSPARENT,
                stroke: stroke.into(),
            }));
        }
        ShapeGlyph::Cloud => poly_path(painter, norm(rect, CLOUD), stroke, fill),
        ShapeGlyph::Callout { round } => {
            if round {
                let ec = rect.center_top() + vec2(0.0, rect.height() * 0.58);
                let er = vec2(r.x, rect.height() * 0.38);
                painter.add(egui::Shape::ellipse_filled(ec, er, fill));
                painter.add(egui::Shape::ellipse_stroke(ec, er, stroke));
                let tip = pos2(rect.left() + rect.width() * 0.28, rect.bottom() - rect.height() * 0.16);
                poly_path(painter, vec![tip, tip + vec2(rect.width() * 0.16, rect.height() * 0.16), tip + vec2(rect.width() * 0.02, rect.height() * 0.14)], stroke, fill);
            } else {
                let body = Rect::from_min_max(rect.left_top(), pos2(rect.right(), rect.bottom() - rect.height() * 0.2));
                let radius = body.height() * 0.22;
                painter.rect_filled(body, radius, fill);
                painter.rect_stroke(body, radius, stroke, egui::StrokeKind::Inside);
                let tip = pos2(rect.left() + rect.width() * 0.24, body.bottom());
                poly_path(painter, vec![tip, tip + vec2(rect.width() * 0.18, 0.0), tip + vec2(rect.width() * 0.04, rect.height() * 0.2)], stroke, fill);
            }
        }
        ShapeGlyph::DoubleRect { round } => {
            let radius = r.x.min(r.y) * (round as f32 / 100.0);
            painter.rect_filled(rect, radius, fill);
            painter.rect_stroke(rect, radius, stroke, egui::StrokeKind::Inside);
            let inner = rect.shrink(rect.width().min(rect.height()) * 0.14);
            painter.rect_stroke(inner, radius * 0.6, stroke, egui::StrokeKind::Inside);
        }
        ShapeGlyph::Grid { kind } => {
            painter.rect_filled(rect, 2.0, fill);
            painter.rect_stroke(rect, 2.0, stroke, egui::StrokeKind::Inside);
            let clip = rect.shrink(2.0);
            match kind {
                0 => {
                    // 菱形网格
                    let step = clip.height() / 3.0;
                    let mut x = clip.left();
                    while x < clip.right() + step {
                        painter.line_segment([pos2(x, clip.top()), pos2(x + clip.height(), clip.bottom())], stroke);
                        painter.line_segment([pos2(x, clip.bottom()), pos2(x + clip.height(), clip.top())], stroke);
                        x += step;
                    }
                }
                _ => {
                    // 六边形网格（近似：交错竖线 + 斜线）
                    let step = clip.width() / 4.0;
                    let mut x = clip.left();
                    while x <= clip.right() {
                        painter.line_segment([pos2(x, clip.top()), pos2(x, clip.bottom())], stroke);
                        x += step;
                    }
                    for y in [clip.top() + clip.height() * 0.33, clip.top() + clip.height() * 0.66] {
                        painter.line_segment([pos2(clip.left(), y), pos2(clip.right(), y)], stroke);
                    }
                }
            }
        }
        ShapeGlyph::Pie { half } => {
            poly_path(painter, glyph_polygon(glyph, rect), stroke, fill);
            if half {
                line(pos2(rect.left(), c.y), pos2(rect.right(), c.y));
            } else {
                line(pos2(c.x, c.y), pos2(rect.right(), c.y));
                line(pos2(c.x, c.y), pos2(c.x, rect.bottom()));
            }
        }
        ShapeGlyph::Note => {
            let fold = 14.0_f32.min(rect.width() * 0.25);
            let pts = vec![
                rect.left_top(),
                pos2(rect.right() - fold, rect.top()),
                pos2(rect.right(), rect.top() + fold),
                rect.right_bottom(),
                rect.left_bottom(),
            ];
            poly_path(painter, pts, stroke, fill);
            line(pos2(rect.right() - fold, rect.top()), pos2(rect.right() - fold, rect.top() + fold));
            line(pos2(rect.right() - fold, rect.top() + fold), pos2(rect.right(), rect.top() + fold));
        }
        ShapeGlyph::Tape => {
            // 顶边平直，底边由多个凹弧组成。
            let mut pts = vec![rect.left_top(), rect.right_top(), rect.right_bottom()];
            let segs = 4;
            let seg_w = rect.width() / segs as f32;
            for i in (0..segs).rev() {
                let x0 = rect.left() + seg_w * i as f32;
                let hump = rect.bottom() - rect.height() * 0.18;
                pts.push(pos2(x0 + seg_w * 0.5, hump));
                pts.push(pos2(x0, rect.bottom()));
            }
            poly_path(painter, pts, stroke, fill);
        }
        ShapeGlyph::Predefined => {
            painter.rect_filled(rect, 0.0, fill);
            painter.rect_stroke(rect, 0.0, stroke, egui::StrokeKind::Inside);
            let inset = rect.width() * 0.16;
            line(pos2(rect.left() + inset, rect.top()), pos2(rect.left() + inset, rect.bottom()));
            line(pos2(rect.right() - inset, rect.top()), pos2(rect.right() - inset, rect.bottom()));
        }
        ShapeGlyph::Subprocess => {
            painter.rect_filled(rect, 0.0, fill);
            painter.rect_stroke(rect, 0.0, stroke, egui::StrokeKind::Inside);
            let bar = rect.width() * 0.1;
            let inner = rect.shrink2(vec2(bar, 0.0));
            painter.rect_stroke(inner, 0.0, stroke, egui::StrokeKind::Inside);
        }
        ShapeGlyph::Person => {
            let h = rect.height();
            let head = pos2(c.x, rect.top() + h * 0.12);
            painter.add(egui::Shape::circle_stroke(head, h * 0.08, stroke));
            line(pos2(c.x, rect.top() + h * 0.2), pos2(c.x, rect.top() + h * 0.55));
            line(pos2(rect.left() + rect.width() * 0.28, rect.top() + h * 0.32), pos2(rect.right() - rect.width() * 0.28, rect.top() + h * 0.32));
            line(pos2(c.x, rect.top() + h * 0.55), pos2(rect.left() + rect.width() * 0.3, rect.bottom()));
            line(pos2(c.x, rect.top() + h * 0.55), pos2(rect.right() - rect.width() * 0.3, rect.bottom()));
        }
        ShapeGlyph::PersonRound => {
            let h = rect.height();
            let head = pos2(c.x, rect.top() + h * 0.16);
            painter.add(egui::Shape::circle_filled(head, h * 0.12, fill));
            painter.add(egui::Shape::circle_stroke(head, h * 0.12, stroke));
            let body = Rect::from_min_max(
                pos2(c.x - rect.width() * 0.22, rect.top() + h * 0.34),
                pos2(c.x + rect.width() * 0.22, rect.bottom()),
            );
            painter.rect_filled(body, body.width() * 0.35, fill);
            painter.rect_stroke(body, body.width() * 0.35, stroke, egui::StrokeKind::Inside);
        }
        ShapeGlyph::YesOval => {
            painter.add(egui::Shape::ellipse_filled(c, r, fill));
            painter.add(egui::Shape::ellipse_stroke(c, r, stroke));
            painter.text(c, egui::Align2::CENTER_CENTER, "Yes", egui::FontId::proportional((rect.height() * 0.34).max(8.0)), stroke.color);
        }
        ShapeGlyph::Cylinder => paint_cylinder(painter, rect, stroke, fill, false),
        ShapeGlyph::CylinderH => paint_cylinder(painter, rect, stroke, fill, true),
        ShapeGlyph::CurvedSides => {
            let mut pts = Vec::new();
            let steps = 12;
            // 左边内凹
            for i in 0..=steps {
                let t = i as f32 / steps as f32;
                let y = rect.top() + rect.height() * t;
                let x = rect.left() + rect.width() * 0.14 * (t * std::f32::consts::PI).sin();
                pts.push(pos2(x, y));
            }
            // 右边内凹
            for i in (0..=steps).rev() {
                let t = i as f32 / steps as f32;
                let y = rect.top() + rect.height() * t;
                let x = rect.right() - rect.width() * 0.14 * (t * std::f32::consts::PI).sin();
                pts.push(pos2(x, y));
            }
            poly_path(painter, pts, stroke, fill);
        }
        ShapeGlyph::CircleTail => {
            let ec = pos2(c.x, c.y - rect.height() * 0.08);
            let er = vec2(rect.width() * 0.42, rect.height() * 0.42);
            painter.add(egui::Shape::ellipse_filled(ec, er, fill));
            painter.add(egui::Shape::ellipse_stroke(ec, er, stroke));
            line(pos2(ec.x + er.x * 0.7, ec.y + er.y * 0.7), pos2(rect.right(), rect.bottom()));
            line(pos2(rect.right(), rect.bottom()), pos2(rect.left() + rect.width() * 0.55, rect.bottom()));
        }
        ShapeGlyph::Tag => poly_path(painter, glyph_polygon(glyph, rect), stroke, fill),
        ShapeGlyph::DoubleLine => {
            let y1 = rect.top() + rect.height() * 0.38;
            let y2 = rect.top() + rect.height() * 0.62;
            line(pos2(rect.left(), y1), pos2(rect.right(), y1));
            line(pos2(rect.left(), y2), pos2(rect.right(), y2));
        }
        ShapeGlyph::PentagonDown => poly_path(painter, norm(rect, PENTAGON_DOWN), stroke, fill),
        ShapeGlyph::ArrowRight => poly_path(painter, norm(rect, ARROW_RIGHT), stroke, fill),
        ShapeGlyph::DocLines => {
            painter.rect_filled(rect, 0.0, fill);
            painter.rect_stroke(rect, 0.0, stroke, egui::StrokeKind::Inside);
            let left = rect.left() + rect.width() * 0.12;
            let mut y = rect.top() + rect.height() * 0.16;
            let gap = rect.height() * 0.13;
            while y < rect.bottom() - rect.height() * 0.1 {
                let w = rect.width() * if y < rect.top() + rect.height() * 0.3 { 0.5 } else { 0.72 };
                line(pos2(left, y), pos2(left + w, y));
                y += gap;
            }
        }
        ShapeGlyph::Arc => {
            let pts: Vec<Pos2> = (0..=20)
                .map(|i| {
                    let a = std::f32::consts::PI - std::f32::consts::PI * i as f32 / 20.0;
                    pos2(c.x + r.x * a.cos(), rect.bottom() - r.y * 0.15 - r.y * a.sin())
                })
                .collect();
            painter.add(egui::Shape::Path(egui::epaint::PathShape {
                points: pts,
                closed: false,
                fill: Color32::TRANSPARENT,
                stroke: stroke.into(),
            }));
        }
        ShapeGlyph::Brace { left } => {
            let pts = if left { norm(rect, BRACE_LEFT) } else { norm(rect, BRACE_RIGHT) };
            painter.add(egui::Shape::Path(egui::epaint::PathShape {
                points: pts,
                closed: false,
                fill: Color32::TRANSPARENT,
                stroke: stroke.into(),
            }));
        }
    }
}

// 归一化轮廓（0..1，左上为原点）。
const HEART: &[(f32, f32)] = &[
    (0.5, 0.92), (0.12, 0.52), (0.06, 0.32), (0.14, 0.14), (0.34, 0.10), (0.5, 0.28),
    (0.66, 0.10), (0.86, 0.14), (0.94, 0.32), (0.88, 0.52),
];
const MOON: &[(f32, f32)] = &[
    (0.62, 0.06), (0.30, 0.12), (0.10, 0.36), (0.10, 0.64), (0.30, 0.88), (0.62, 0.94),
    (0.44, 0.78), (0.34, 0.5), (0.44, 0.22),
];
const DROP: &[(f32, f32)] = &[
    (0.5, 0.04), (0.72, 0.42), (0.86, 0.66), (0.80, 0.86), (0.5, 0.96), (0.20, 0.86),
    (0.14, 0.66), (0.28, 0.42),
];
const SHIELD: &[(f32, f32)] = &[
    (0.5, 0.04), (0.86, 0.18), (0.82, 0.62), (0.5, 0.96), (0.18, 0.62), (0.14, 0.18),
];
const LIGHTNING: &[(f32, f32)] = &[
    (0.58, 0.02), (0.20, 0.54), (0.46, 0.54), (0.34, 0.98), (0.82, 0.42), (0.54, 0.42),
];
const CROSS: &[(f32, f32)] = &[
    (0.38, 0.06), (0.62, 0.06), (0.62, 0.38), (0.94, 0.38), (0.94, 0.62), (0.62, 0.62),
    (0.62, 0.94), (0.38, 0.94), (0.38, 0.62), (0.06, 0.62), (0.06, 0.38), (0.38, 0.38),
];
const PLUS: &[(f32, f32)] = &[
    (0.40, 0.08), (0.60, 0.08), (0.60, 0.40), (0.92, 0.40), (0.92, 0.60), (0.60, 0.60),
    (0.60, 0.92), (0.40, 0.92), (0.40, 0.60), (0.08, 0.60), (0.08, 0.40), (0.40, 0.40),
];
const CHEVRON: &[(f32, f32)] = &[
    (0.30, 0.06), (0.70, 0.06), (0.94, 0.5), (0.70, 0.94), (0.30, 0.94), (0.54, 0.5),
];
const CROWN: &[(f32, f32)] = &[
    (0.04, 0.30), (0.24, 0.56), (0.5, 0.12), (0.76, 0.56), (0.96, 0.30), (0.86, 0.84),
    (0.14, 0.84),
];
const WAVE: &[(f32, f32)] = &[
    (0.02, 0.30), (0.30, 0.16), (0.52, 0.30), (0.74, 0.44), (0.98, 0.30), (0.98, 0.82),
    (0.74, 0.96), (0.52, 0.82), (0.30, 0.68), (0.02, 0.82),
];
const CLOUD: &[(f32, f32)] = &[
    (0.16, 0.78), (0.06, 0.58), (0.16, 0.38), (0.34, 0.34), (0.42, 0.16), (0.64, 0.12),
    (0.80, 0.28), (0.94, 0.44), (0.90, 0.68), (0.72, 0.82), (0.40, 0.86),
];
const PENTAGON_DOWN: &[(f32, f32)] = &[
    (0.0, 0.0), (1.0, 0.0), (1.0, 0.58), (0.5, 1.0), (0.0, 0.58),
];
const ARROW_RIGHT: &[(f32, f32)] = &[
    (0.0, 0.34), (0.62, 0.34), (0.62, 0.08), (1.0, 0.5), (0.62, 0.92), (0.62, 0.66), (0.0, 0.66),
];
const BRACE_LEFT: &[(f32, f32)] = &[
    (0.9, 0.0), (0.55, 0.0), (0.55, 0.40), (0.35, 0.48), (0.55, 0.56), (0.55, 1.0), (0.9, 1.0),
];
const BRACE_RIGHT: &[(f32, f32)] = &[
    (0.1, 0.0), (0.45, 0.0), (0.45, 0.40), (0.65, 0.48), (0.45, 0.56), (0.45, 1.0), (0.1, 1.0),
];
