use super::*;
use crate::render::CircleStyle;

/// 骨架画廊卡片：白底 + 迷你骨架示意，选中时描边用主题强调色。
pub(crate) fn paint_mind_skeleton_card(
    painter: &egui::Painter,
    rect: egui::Rect,
    skeleton: MindSkeleton,
    dir: MindDir,
    selected: bool,
    theme: &Theme,
) {
    painter.rect_filled(rect, 9.0, egui::Color32::WHITE);
    painter.rect_stroke(
        rect,
        9.0,
        egui::Stroke::new(
            if selected { 2.0 } else { 1.0 },
            if selected {
                theme.accent
            } else {
                egui::Color32::from_rgb(0xE4, 0xE8, 0xEF)
            },
        ),
        egui::StrokeKind::Inside,
    );
    let area = rect.shrink2(egui::vec2(10.0, 9.0));
    paint_mind_skeleton_glyph(painter, area, skeleton, dir, theme);
}

/// 骨架缩略图本身（不含卡片底色和文字），下拉预览与画廊卡片共用。
pub(crate) fn paint_mind_skeleton_glyph(
    painter: &egui::Painter,
    area: egui::Rect,
    skeleton: MindSkeleton,
    dir: MindDir,
    theme: &Theme,
) {
    let c = area.center();
    // 缩略图统一走灰阶：白底卡片上层次更稳定，也不受主题撞色影响。
    let toned = Theme {
        accent: egui::Color32::from_rgb(0x8D, 0x9A, 0xAD),
        dim: egui::Color32::from_rgb(0xB9, 0xC4, 0xD3),
        ..theme.clone()
    };
    let theme = &toned;
    let ink = egui::Stroke::new(1.3, theme.dim);
    // 统一的项目曲线算法：起点竖直起笔、终点水平收尾的二次贝塞尔。
    let curve = |painter: &egui::Painter, from: egui::Pos2, to: egui::Pos2, ink: egui::Stroke| {
        let mut pts = vec![from];
        for k in 1..=18 {
            let t = k as f32 / 18.0;
            let u = 1.0 - t;
            pts.push(egui::pos2(
                u * u * from.x + 2.0 * u * t * from.x + t * t * to.x,
                u * u * from.y + 2.0 * u * t * to.y + t * t * to.y,
            ));
        }
        painter.add(egui::Shape::line(pts, ink));
    };
    let node = |p: egui::Pos2, w: f32, h: f32, fill: egui::Color32| {
        painter.rect_filled(egui::Rect::from_center_size(p, egui::vec2(w, h)), 2.5, fill);
    };
    // 空心节点：圆角组织结构图用白底 + 细描边，和参考缩略图一致。
    let outline = |p: egui::Pos2, w: f32, h: f32| {
        let r = egui::Rect::from_center_size(p, egui::vec2(w, h));
        painter.rect_filled(r, 2.5, egui::Color32::WHITE);
        painter.rect_stroke(
            r,
            2.5,
            egui::Stroke::new(1.0, theme.dim),
            egui::StrokeKind::Inside,
        );
    };
    // 圆角折线：竖直 → 圆角 → 水平 → 圆角 → 竖直。
    let rounded_elbow = |from: egui::Pos2, to: egui::Pos2, r: f32| {
        let mid = (from.y + to.y) / 2.0;
        let dir = (to.x - from.x).signum();
        painter.line_segment([from, egui::pos2(from.x, mid - r)], ink);
        painter.add(egui::epaint::QuadraticBezierShape::from_points_stroke(
            [
                egui::pos2(from.x, mid - r),
                egui::pos2(from.x, mid),
                egui::pos2(from.x + dir * r, mid),
            ],
            false,
            egui::Color32::TRANSPARENT,
            ink,
        ));
        painter.line_segment(
            [
                egui::pos2(from.x + dir * r, mid),
                egui::pos2(to.x - dir * r, mid),
            ],
            ink,
        );
        painter.add(egui::epaint::QuadraticBezierShape::from_points_stroke(
            [
                egui::pos2(to.x - dir * r, mid),
                egui::pos2(to.x, mid),
                egui::pos2(to.x, mid + r),
            ],
            false,
            egui::Color32::TRANSPARENT,
            ink,
        ));
        painter.line_segment([egui::pos2(to.x, mid + r), to], ink);
    };
    match skeleton {
        MindSkeleton::Circle(kind) => {
            // 圆形图：灰阶缩略图 + 一个强调色，三种样式分别画扇形环 / 花瓣圆点 / 气泡。
            let scale = (area.width() / 80.0).min(area.height() / 56.0) * 0.42;
            let cc = area.center();
            let accent = egui::Color32::from_rgb(0x00, 0xC8, 0x8C);
            let gray = egui::Color32::from_rgb(0xDD, 0xDD, 0xDD);
            let blue = egui::Color32::from_rgb(0x35, 0x6C, 0xE8);
            match kind {
                CircleStyle::Fan => {
                    // 两圈浅灰环 + 青绿中心圆。
                    for &(r, w) in &[(17.0_f32, 3.0_f32), (11.0, 3.0)] {
                        painter.circle_stroke(cc, r * scale, egui::Stroke::new(w * scale, gray));
                    }
                    for k in 0..8 {
                        let a = std::f32::consts::TAU * k as f32 / 8.0;
                        painter.line_segment(
                            [
                                cc + egui::vec2(a.cos() * 9.0 * scale, a.sin() * 9.0 * scale),
                                cc + egui::vec2(a.cos() * 19.0 * scale, a.sin() * 19.0 * scale),
                            ],
                            egui::Stroke::new(1.0 * scale, gray),
                        );
                    }
                    painter.circle_filled(cc, 8.0 * scale, accent);
                }
                CircleStyle::Circle => {
                    painter.circle_stroke(cc, 19.0 * scale, egui::Stroke::new(1.4 * scale, gray));
                    let spots = [(-8.0_f32, -6.0_f32), (8.0, -6.0), (0.0, 8.0)];
                    for (k, &(dx, dy)) in spots.iter().enumerate() {
                        let p = cc + egui::vec2(dx * scale, dy * scale);
                        painter.circle_filled(p, 5.0 * scale, if k == 2 { blue } else { gray });
                    }
                }
                CircleStyle::Bubble => {
                    let center = egui::Color32::from_rgb(0x9A, 0xD0, 0x1E);
                    painter.circle_filled(cc, 9.0 * scale, center);
                    for k in 0..6 {
                        let a =
                            std::f32::consts::TAU * k as f32 / 6.0 - std::f32::consts::FRAC_PI_2;
                        let p = cc + egui::vec2(a.cos() * 17.0 * scale, a.sin() * 17.0 * scale);
                        painter.line_segment(
                            [
                                cc + egui::vec2(a.cos() * 9.0 * scale, a.sin() * 9.0 * scale),
                                p,
                            ],
                            egui::Stroke::new(1.2 * scale, gray),
                        );
                        painter.circle_filled(p, 4.5 * scale, gray);
                    }
                }
            }
        }
        MindSkeleton::Matrix(kind) => {
            // 矩阵图：4 行 × 4 列（彩色版）或 5 行 × 3 列（文字版）的迷你表格。
            // 用 80×56 设计画布 + 自适应缩放，避免小盒子里溢出。
            const DW: f32 = 80.0;
            const DH: f32 = 56.0;
            let scale = (area.width() / DW).min(area.height() / DH) * 0.86;
            let ox = area.center().x - DW * scale / 2.0;
            let oy = area.center().y - DH * scale / 2.0;
            let pt = |x: f32, y: f32| egui::pos2(ox + x * scale, oy + y * scale);
            let red = egui::Color32::from_rgb(0xE9, 0x6B, 0x6B);
            let orange = egui::Color32::from_rgb(0xF0, 0xA0, 0x60);
            let green = egui::Color32::from_rgb(0x7F, 0xC0, 0xA8);
            let dark = egui::Color32::from_rgb(0x1E, 0x1E, 0x1E);
            let line = |x0: f32, y0: f32, x1: f32, y1: f32, c: egui::Color32| {
                painter.line_segment(
                    [pt(x0, y0), pt(x1, y1)],
                    egui::Stroke::new((1.0 * scale).max(0.6), c),
                );
            };
            let fill = |x0: f32, y0: f32, x1: f32, y1: f32, c: egui::Color32| {
                painter.rect_filled(egui::Rect::from_min_max(pt(x0, y0), pt(x1, y1)), 0.0, c);
            };
            let classic = kind.transposed();
            if classic {
                // 彩色转置：中心整行黑底，下面 3 行 × 4 列；列头彩色、行头深灰、数据格花括号。
                fill(0.0, 0.0, DW, 13.0, dark);
                let colw = DW / 4.0;
                let rowh = (DH - 13.0) / 3.0;
                for c in 0..4 {
                    let x0 = colw * c as f32;
                    let fillc = match c {
                        1 => red,
                        2 => orange,
                        3 => green,
                        _ => dark,
                    };
                    fill(x0, 13.0, x0 + colw, 13.0 + rowh, fillc);
                }
                for r in 1..3 {
                    let y0 = 13.0 + rowh * r as f32;
                    fill(0.0, y0, colw, y0 + rowh, dark);
                }
                // 花括号（红色，两行各一个）。
                for r in 1..3 {
                    let y0 = 13.0 + rowh * r as f32 + rowh * 0.3;
                    let x0 = colw * 1.2;
                    line(x0, y0, x0 + 6.0, y0, red);
                    line(x0 + 6.0, y0 - 4.0, x0 + 6.0, y0 + 4.0, red);
                    line(x0 + 6.0, y0 - 4.0, x0 + 1.0, y0 - 5.0, red);
                    line(x0 + 6.0, y0 + 4.0, x0 + 1.0, y0 + 5.0, red);
                }
                for c in 0..=4 {
                    line(colw * c as f32, 0.0, colw * c as f32, DH, theme.dim);
                }
                for r in 0..=3 {
                    let y = if r == 0 {
                        0.0
                    } else {
                        13.0 + rowh * (r - 1) as f32
                    };
                    line(0.0, y, DW, y, theme.dim);
                }
                line(0.0, DH, DW, DH, theme.dim);
            } else {
                // 文字版：中心整行 + 表头行 + 3 数据行 × 3 列，白底黑框。
                let colw = DW / 3.0;
                let root_h = 13.0;
                let head_h = 11.0;
                let row_h = (DH - root_h - head_h) / 3.0;
                for c in 0..=3 {
                    line(colw * c as f32, root_h, colw * c as f32, DH, theme.accent);
                }
                for r in 0..=3 {
                    let y = root_h + head_h + row_h * r as f32;
                    line(0.0, y, DW, y, theme.accent);
                }
                line(0.0, 0.0, DW, 0.0, theme.accent);
                line(0.0, root_h, DW, root_h, theme.accent);
                line(0.0, root_h + head_h, DW, root_h + head_h, theme.accent);
                // 细分主题：花括号或方框树形，落在前两行数据格。
                for r in 0..2 {
                    let y0 = root_h + head_h + row_h * r as f32;
                    for c in 1..3 {
                        let cx0 = colw * c as f32;
                        let cy = y0 + row_h * 0.5;
                        if kind.card_subnodes() {
                            let bw = colw * 0.34;
                            let bh = row_h * 0.20;
                            painter.rect_stroke(
                                egui::Rect::from_center_size(
                                    pt(cx0 + colw * 0.5, cy - bh),
                                    egui::vec2(bw * scale, bh * scale),
                                ),
                                0.0,
                                egui::Stroke::new(0.8, red),
                                egui::StrokeKind::Inside,
                            );
                            for k in 0..2 {
                                let bx = cx0 + colw * (0.28 + k as f32 * 0.42);
                                painter.rect_stroke(
                                    egui::Rect::from_center_size(
                                        pt(bx, cy + bh),
                                        egui::vec2(bw * scale, bh * scale),
                                    ),
                                    0.0,
                                    egui::Stroke::new(0.8, red),
                                    egui::StrokeKind::Inside,
                                );
                                line(bx, cy, bx, cy + bh - bh * 0.5, red);
                            }
                            line(
                                cx0 + colw * 0.28,
                                cy - bh * 0.5,
                                cx0 + colw * 0.70,
                                cy - bh * 0.5,
                                red,
                            );
                        } else {
                            let x0 = cx0 + colw * 0.12;
                            line(x0, cy, x0 + 6.0, cy, red);
                            line(x0 + 6.0, cy - 4.0, x0 + 6.0, cy + 4.0, red);
                            line(x0 + 6.0, cy - 4.0, x0 + 1.0, cy - 5.0, red);
                            line(x0 + 6.0, cy + 4.0, x0 + 1.0, cy + 5.0, red);
                        }
                    }
                }
            }
        }
        MindSkeleton::Basic(kind) => {
            // 基础思维导图：12 种迷你示意图，尽量贴近参考图的连线与节点形态。
            let line = |from: egui::Pos2, to: egui::Pos2| {
                painter.line_segment([from, to], ink);
            };
            let soft = |from: egui::Pos2, to: egui::Pos2| {
                painter.line_segment([from, to], egui::Stroke::new(1.4, theme.dim));
            };
            let dot_bar = |p: egui::Pos2, w: f32| {
                painter.rect_filled(
                    egui::Rect::from_center_size(p, egui::vec2(w, 3.5)),
                    1.5,
                    theme.dim,
                );
            };
            match kind {
                BasicStyle::Card => {
                    // 缩略图：实心中心 + 每侧三条分支，中间直、上下弯，末端是浅色胶囊。
                    node(c, 24.0, 10.0, theme.accent);
                    for sx in [-1.0_f32, 1.0] {
                        for dy in [-10.0_f32, 0.0, 10.0] {
                            let p = egui::pos2(c.x + sx * 27.0, c.y + dy);
                            let end = egui::pos2(p.x - sx * 6.5, p.y);
                            if dy == 0.0 {
                                line(egui::pos2(c.x + sx * 12.0, c.y), end);
                            } else {
                                curve(
                                    painter,
                                    egui::pos2(c.x + sx * 6.0, c.y + dy.signum() * 4.0),
                                    end,
                                    ink,
                                );
                            }
                            node(p, 13.0, 6.0, theme.dim);
                        }
                    }
                }
                BasicStyle::TaperLine => {
                    // 参考缩略图：去掉中心方框，左右两组由粗到细的弧线在中心相接，
                    // 像一对相对的锥形；外侧末端是浅灰文字条。
                    let ink = egui::Color32::from_rgb(0x93, 0x9F, 0xB2);
                    let bar = egui::Color32::from_rgb(0xE3, 0xE7, 0xEE);
                    let taper = |pts: &[egui::Pos2], w0: f32, w1: f32| {
                        let n = pts.len();
                        let mut left: Vec<egui::Pos2> = Vec::with_capacity(n);
                        let mut right: Vec<egui::Pos2> = Vec::with_capacity(n);
                        for (i, &p) in pts.iter().enumerate() {
                            let prev = if i == 0 { p } else { pts[i - 1] };
                            let next = if i + 1 == n { p } else { pts[i + 1] };
                            let d = (next - prev).normalized();
                            let nor = egui::vec2(-d.y, d.x);
                            let w = w0 + (w1 - w0) * (i as f32 / (n.max(2) - 1) as f32);
                            left.push(p + nor * w * 0.5);
                            right.push(p - nor * w * 0.5);
                        }
                        left.extend(right.into_iter().rev());
                        painter.add(egui::Shape::convex_polygon(left, ink, egui::Stroke::NONE));
                    };
                    for sx in [-1.0_f32, 1.0] {
                        for dy in [-13.0_f32, 0.0, 13.0] {
                            let y = c.y + dy;
                            // 两侧共用中心作为粗端，合起来就是参考图里相对的锥形。
                            let start = egui::pos2(c.x, c.y);
                            let end = egui::pos2(c.x + sx * 30.0, y);
                            if dy == 0.0 {
                                painter.line_segment([start, end], egui::Stroke::new(1.6, ink));
                            } else {
                                let control = egui::pos2(start.x, y);
                                let mut pts = vec![start];
                                for k in 1..=10 {
                                    let t = k as f32 / 10.0;
                                    let u = 1.0 - t;
                                    pts.push(egui::pos2(
                                        u * u * start.x + 2.0 * u * t * control.x + t * t * end.x,
                                        u * u * start.y + 2.0 * u * t * control.y + t * t * end.y,
                                    ));
                                }
                                taper(&pts, 4.0, 1.0);
                            }
                            painter.rect_filled(
                                egui::Rect::from_center_size(
                                    egui::pos2(c.x + sx * 37.0, y - 4.0),
                                    egui::vec2(13.0, 3.0),
                                ),
                                1.0,
                                bar,
                            );
                        }
                    }
                }
                BasicStyle::RoundRule => {
                    // 参考缩略图：实心中心 + 每侧三条细圆角折线，文字条压在线上方，
                    // 末端用稍粗的横线托住。
                    let bar = egui::Color32::from_rgb(0xE3, 0xE7, 0xEE);
                    node(c, 24.0, 10.0, theme.accent);
                    for sx in [-1.0_f32, 1.0] {
                        for dy in [-11.0_f32, 0.0, 11.0] {
                            let y = c.y + dy;
                            let start = egui::pos2(c.x + sx * 12.0, c.y);
                            let elbow_x = c.x + sx * 21.0;
                            let end = egui::pos2(c.x + sx * 38.0, y);
                            if dy == 0.0 {
                                line(start, end);
                            } else {
                                line(start, egui::pos2(elbow_x, c.y));
                                painter.add(
                                    egui::epaint::QuadraticBezierShape::from_points_stroke(
                                        [
                                            egui::pos2(elbow_x, c.y),
                                            egui::pos2(elbow_x, y),
                                            egui::pos2(elbow_x + sx * 6.0, y),
                                        ],
                                        false,
                                        egui::Color32::TRANSPARENT,
                                        ink,
                                    ),
                                );
                                line(egui::pos2(elbow_x + sx * 6.0, y), end);
                            }
                            painter.line_segment(
                                [
                                    egui::pos2(end.x - sx * 9.0, y),
                                    egui::pos2(end.x + sx * 9.0, y),
                                ],
                                egui::Stroke::new(2.0, theme.accent),
                            );
                            painter.rect_filled(
                                egui::Rect::from_center_size(
                                    egui::pos2(end.x - sx * 2.0, y - 4.0),
                                    egui::vec2(13.0, 3.0),
                                ),
                                1.0,
                                bar,
                            );
                        }
                    }
                }
                BasicStyle::SharpRule => {
                    // 参考缩略图：实心中心 + 每侧三条细线，上下两条直接斜拉到子节点，
                    // 中间一条水平；文字条压在线上方，末端用横线托住。
                    let bar = egui::Color32::from_rgb(0xE3, 0xE7, 0xEE);
                    node(c, 24.0, 10.0, theme.accent);
                    for sx in [-1.0_f32, 1.0] {
                        for dy in [-11.0_f32, 0.0, 11.0] {
                            let y = c.y + dy;
                            let start = egui::pos2(c.x + sx * 12.0, c.y);
                            let elbow = egui::pos2(c.x + sx * 22.0, y);
                            let end = egui::pos2(c.x + sx * 38.0, y);
                            if dy == 0.0 {
                                line(start, end);
                            } else {
                                line(start, elbow);
                                line(elbow, end);
                            }
                            painter.line_segment(
                                [
                                    egui::pos2(end.x - sx * 9.0, y),
                                    egui::pos2(end.x + sx * 9.0, y),
                                ],
                                egui::Stroke::new(2.0, theme.accent),
                            );
                            painter.rect_filled(
                                egui::Rect::from_center_size(
                                    egui::pos2(end.x - sx * 2.0, y - 4.0),
                                    egui::vec2(13.0, 3.0),
                                ),
                                1.0,
                                bar,
                            );
                        }
                    }
                }
                BasicStyle::HollowCards => {
                    // 参考缩略图：中心与每侧三个子节点都是空心圆角框，
                    // 曲线从中心侧边连到子节点靠近中心的那条边。
                    outline(c, 24.0, 11.0);
                    for sx in [-1.0_f32, 1.0] {
                        for dy in [-11.0_f32, 0.0, 11.0] {
                            let p = egui::pos2(c.x + sx * 32.0, c.y + dy);
                            curve(
                                painter,
                                egui::pos2(c.x + sx * 12.0, c.y + dy * 0.35),
                                egui::pos2(p.x - sx * 8.0, p.y),
                                ink,
                            );
                            outline(p, 16.0, 7.0);
                        }
                    }
                }
                BasicStyle::SketchEllipse => {
                    let oval = |p: egui::Pos2, w: f32, h: f32, fill| {
                        let pts: Vec<egui::Pos2> = (0..36)
                            .map(|k| {
                                let a = std::f32::consts::TAU * k as f32 / 36.0;
                                egui::pos2(p.x + w * 0.5 * a.cos(), p.y + h * 0.5 * a.sin())
                            })
                            .collect();
                        painter.add(egui::Shape::convex_polygon(pts, fill, egui::Stroke::NONE));
                    };
                    // 参考缩略图：深灰中心椭圆 + 四个浅灰子椭圆，细曲线直接连到子椭圆边缘，
                    // 不再额外画小尾巴和横线。
                    oval(c, 30.0, 14.0, theme.accent);
                    for sx in [-1.0_f32, 1.0] {
                        for dy in [-11.0_f32, 11.0] {
                            let p = egui::pos2(c.x + sx * 29.0, c.y + dy);
                            curve(
                                painter,
                                egui::pos2(c.x + sx * 15.0, c.y),
                                egui::pos2(p.x - sx * 10.0, p.y),
                                ink,
                            );
                            oval(p, 18.0, 8.0, theme.dim);
                        }
                    }
                }
                BasicStyle::SpineRight => {
                    // 参考缩略图：实心中心 → 一条竖直主干 → 直线接入两个实心分支框；
                    // 每个分支框右侧再用细曲线连出两个浅灰文字条。
                    let bar = egui::Color32::from_rgb(0xE3, 0xE7, 0xEE);
                    let root = egui::pos2(area.left() + 8.0, c.y);
                    node(root, 14.0, 9.0, theme.accent);
                    let trunk_x = area.left() + 20.0;
                    line(
                        egui::pos2(root.x + 7.0, root.y),
                        egui::pos2(trunk_x, root.y),
                    );
                    line(
                        egui::pos2(trunk_x, c.y - 9.0),
                        egui::pos2(trunk_x, c.y + 9.0),
                    );
                    for dy in [-9.0_f32, 9.0] {
                        let child = egui::pos2(area.left() + 29.0, c.y + dy);
                        line(
                            egui::pos2(trunk_x, child.y),
                            egui::pos2(child.x - 7.0, child.y),
                        );
                        node(child, 14.0, 7.0, theme.dim);
                        for gdy in [-3.5_f32, 3.5] {
                            let grand = egui::pos2(area.right() - 5.0, child.y + gdy);
                            curve(
                                painter,
                                egui::pos2(child.x + 7.0, child.y),
                                egui::pos2(grand.x - 5.0, grand.y),
                                ink,
                            );
                            painter.rect_filled(
                                egui::Rect::from_center_size(
                                    egui::pos2(grand.x, grand.y),
                                    egui::vec2(9.0, 2.5),
                                ),
                                1.0,
                                bar,
                            );
                        }
                    }
                }
                BasicStyle::LongLine => {
                    // 参考缩略图：实心中心 → 曲线压成长横线托住分支文字，
                    // 横线末端再用小曲线分出孙节点的短横线。
                    let root = egui::pos2(area.left() + 9.0, c.y);
                    node(root, 14.0, 9.0, theme.accent);
                    for dy in [-10.0_f32, 10.0] {
                        let y = c.y + dy;
                        let flat = egui::pos2(area.left() + 26.0, y);
                        let tail = egui::pos2(area.left() + 36.0, y);
                        curve(
                            painter,
                            egui::pos2(root.x + 7.0, root.y),
                            egui::pos2(flat.x, flat.y),
                            ink,
                        );
                        soft(flat, tail);
                        dot_bar(egui::pos2(flat.x - 5.0, y - 4.0), 10.0);
                        for gdy in [-4.5_f32, 4.5] {
                            let gy = y + gdy;
                            let gx = area.right() - 5.0;
                            curve(
                                painter,
                                egui::pos2(tail.x, tail.y),
                                egui::pos2(gx - 4.0, gy),
                                ink,
                            );
                            soft(egui::pos2(gx - 4.0, gy), egui::pos2(gx, gy));
                        }
                    }
                }
                BasicStyle::CapsuleRight => {
                    // 参考缩略图：空心胶囊中心，右侧中线分出两条曲线连到子节点文字，
                    // 每条曲线末端再分出两条曲线连到孙节点文字。
                    let root = egui::pos2(area.left() + 14.0, c.y);
                    let rr = egui::Rect::from_center_size(root, egui::vec2(24.0, 11.0));
                    painter.rect_filled(rr, 5.5, egui::Color32::WHITE);
                    painter.rect_stroke(
                        rr,
                        5.5,
                        egui::Stroke::new(1.1, theme.accent),
                        egui::StrokeKind::Inside,
                    );
                    for dy in [-9.0_f32, 9.0] {
                        let y = c.y + dy;
                        let child = egui::pos2(area.left() + 32.0, y);
                        curve(painter, egui::pos2(rr.right(), c.y), child, ink);
                        dot_bar(egui::pos2(child.x + 5.0, y), 10.0);
                        for gdy in [-4.0_f32, 4.0] {
                            let grand = egui::pos2(area.right() - 3.0, y + gdy);
                            curve(
                                painter,
                                egui::pos2(child.x + 10.0, y),
                                egui::pos2(grand.x - 4.0, grand.y),
                                ink,
                            );
                            dot_bar(egui::pos2(grand.x - 2.0, grand.y), 7.0);
                        }
                    }
                }
                BasicStyle::CardRight => {
                    let root = egui::pos2(area.left() + 14.0, c.y);
                    let rr = egui::Rect::from_center_size(root, egui::vec2(24.0, 12.0));
                    painter.rect_filled(rr, 2.5, egui::Color32::WHITE);
                    painter.rect_stroke(
                        rr,
                        2.5,
                        egui::Stroke::new(1.1, theme.accent),
                        egui::StrokeKind::Inside,
                    );
                    for (k, dy) in [-13.0_f32, -4.5, 4.5, 13.0].iter().enumerate() {
                        let y = c.y + dy;
                        let p = egui::pos2(area.right() - 24.0, y);
                        let sy = rr.top() + rr.height() * (k as f32 + 0.5) / 4.0;
                        curve(
                            painter,
                            egui::pos2(rr.right(), sy),
                            egui::pos2(p.x - 10.0, y),
                            ink,
                        );
                        node(p, 16.0, 5.0, theme.dim);
                        line(egui::pos2(p.x + 8.0, y), egui::pos2(p.x + 14.0, y));
                        dot_bar(egui::pos2(p.x + 18.0, y), 6.0);
                    }
                }
                BasicStyle::BrushRight => {
                    let root = egui::pos2(area.left() + 14.0, c.y);
                    node(root, 22.0, 11.0, theme.accent);
                    for k in 0..3 {
                        let y = root.y - 3.0 + k as f32 * 3.0;
                        painter.line_segment(
                            [egui::pos2(root.x - 8.0, y), egui::pos2(root.x + 8.0, y)],
                            egui::Stroke::new(1.0, egui::Color32::WHITE),
                        );
                    }
                    for dy in [-13.0_f32, -4.5, 4.5, 13.0] {
                        let y = c.y + dy;
                        let p = egui::pos2(area.right() - 24.0, y);
                        curve(
                            painter,
                            egui::pos2(root.x + 11.0, root.y),
                            egui::pos2(p.x - 10.0, y),
                            ink,
                        );
                        node(p, 16.0, 5.0, theme.dim);
                        line(egui::pos2(p.x + 8.0, y), egui::pos2(p.x + 14.0, y));
                        dot_bar(egui::pos2(p.x + 18.0, y), 6.0);
                    }
                }
                BasicStyle::HatchRight => {
                    let root = egui::pos2(area.left() + 14.0, c.y);
                    node(root, 22.0, 11.0, theme.accent);
                    for k in 0..3 {
                        painter.line_segment(
                            [
                                egui::pos2(root.x - 8.0 + k as f32 * 5.0, root.y + 5.0),
                                egui::pos2(root.x - 2.0 + k as f32 * 5.0, root.y - 5.0),
                            ],
                            egui::Stroke::new(0.9, egui::Color32::WHITE),
                        );
                    }
                    for dy in [-13.0_f32, -4.5, 4.5, 13.0] {
                        let y = c.y + dy;
                        let p = egui::pos2(area.right() - 24.0, y);
                        curve(
                            painter,
                            egui::pos2(root.x + 11.0, root.y),
                            egui::pos2(p.x - 10.0, y),
                            ink,
                        );
                        node(p, 16.0, 5.0, theme.dim);
                        line(egui::pos2(p.x + 8.0, y), egui::pos2(p.x + 14.0, y));
                        dot_bar(egui::pos2(p.x + 18.0, y), 6.0);
                    }
                }
            }
        }
        MindSkeleton::Bracket(kind) => {
            // 括号图：根在左，一条分组花括号串起两个分支，每个分支再带两个子主题。
            let cy = c.y;
            let root_x = area.left() + 12.0;
            let spine = area.left() + area.width() * 0.40;
            let branch_x = spine + 9.0;
            let branch_w = 17.0;
            let child_x = area.left() + area.width() * 0.78;
            let rows = [cy - 13.0, cy + 13.0];
            let sub_off = 4.5;
            let light = egui::Color32::from_rgb(0xDA, 0xE1, 0xEA);
            let brace = |spine_x: f32, top: f32, cusp: f32, bottom: f32, tip: f32, stroke| {
                let k = ((cusp - top).abs() / 2.0).clamp(2.0, 5.0);
                let beziers = [
                    [
                        egui::pos2(spine_x + tip, top),
                        egui::pos2(spine_x, top),
                        egui::pos2(spine_x, top + k),
                        egui::pos2(spine_x - tip * 0.7, cusp),
                    ],
                    [
                        egui::pos2(spine_x - tip * 0.7, cusp),
                        egui::pos2(spine_x, bottom - k),
                        egui::pos2(spine_x, bottom),
                        egui::pos2(spine_x + tip, bottom),
                    ],
                ];
                for pts in beziers {
                    painter.add(egui::epaint::CubicBezierShape::from_points_stroke(
                        pts,
                        false,
                        egui::Color32::TRANSPARENT,
                        stroke,
                    ));
                }
            };
            if kind.sketch() {
                // 手绘括号图：深蓝灰手绘圆 → 花括号 → 两个浅灰圆角块
                // → 各自花括号 → 四条浅灰文字条。参考图没有右上角纸张角标。
                let root = egui::pos2(area.left() + 21.0, cy);
                let pts: Vec<egui::Pos2> = (0..28)
                    .map(|k| {
                        let a = std::f32::consts::TAU * k as f32 / 28.0;
                        let r = 8.5 + ((k as f32 * 2.1).sin() * 0.7);
                        egui::pos2(root.x + r * a.cos(), root.y + r * a.sin())
                    })
                    .collect();
                painter.add(egui::Shape::convex_polygon(
                    pts,
                    theme.accent,
                    egui::Stroke::NONE,
                ));
                for dy in [-3.0_f32, 2.0] {
                    painter.line_segment(
                        [
                            egui::pos2(root.x - 6.0, root.y + dy),
                            egui::pos2(root.x + 6.0, root.y + dy - 3.0),
                        ],
                        egui::Stroke::new(1.0, egui::Color32::from_white_alpha(150)),
                    );
                }
                let sketch_rows = [cy - 12.0, cy + 12.0];
                let brace_ink = egui::Stroke::new(1.8, theme.accent);
                let spine_x = area.left() + 34.0;
                brace(spine_x, sketch_rows[0], cy, sketch_rows[1], 5.0, brace_ink);
                let branch_x = spine_x + 6.0;
                let branch_w = 15.0;
                let branch_h = 11.0;
                for &row in &sketch_rows {
                    painter.rect_filled(
                        egui::Rect::from_min_size(
                            egui::pos2(branch_x, row - branch_h / 2.0),
                            egui::vec2(branch_w, branch_h),
                        ),
                        branch_h / 2.0,
                        light,
                    );
                    let spine2 = branch_x + branch_w + 3.0;
                    brace(spine2, row - 5.0, row, row + 5.0, 3.5, brace_ink);
                    let child_x = spine2 + 7.0;
                    for (k, dy) in [-5.0_f32, 5.0].into_iter().enumerate() {
                        let w = if k == 0 { 9.0 } else { 12.0 };
                        painter.rect_filled(
                            egui::Rect::from_min_size(
                                egui::pos2(child_x, row + dy - 1.5),
                                egui::vec2(w, 3.0),
                            ),
                            1.5,
                            light,
                        );
                    }
                }
                return;
            }
            // 根节点：卡片 / 双横线。
            match kind {
                BracketStyle::Card => {
                    node(egui::pos2(root_x, cy), 19.0, 8.0, theme.accent);
                }
                BracketStyle::Text => {
                    painter.line_segment(
                        [
                            egui::pos2(root_x - 9.0, cy - 2.5),
                            egui::pos2(root_x + 7.0, cy - 2.5),
                        ],
                        egui::Stroke::new(2.6, theme.dim),
                    );
                    painter.line_segment(
                        [
                            egui::pos2(root_x - 9.0, cy + 3.0),
                            egui::pos2(root_x + 11.0, cy + 3.0),
                        ],
                        egui::Stroke::new(2.6, theme.accent),
                    );
                }
                BracketStyle::Sketch => {}
            }
            // 分组花括号：从根指向两个分支。
            brace(spine, rows[0], cy, rows[1], 4.5, ink);
            for &row in &rows {
                match kind {
                    BracketStyle::Card => {
                        painter.rect_filled(
                            egui::Rect::from_min_size(
                                egui::pos2(branch_x, row - 3.0),
                                egui::vec2(branch_w, 6.0),
                            ),
                            2.5,
                            theme.dim,
                        );
                    }
                    BracketStyle::Text => {
                        painter.rect_filled(
                            egui::Rect::from_min_size(
                                egui::pos2(branch_x, row - 3.6),
                                egui::vec2(branch_w * 0.9, 3.4),
                            ),
                            1.5,
                            light,
                        );
                        painter.line_segment(
                            [
                                egui::pos2(branch_x, row + 2.4),
                                egui::pos2(branch_x + branch_w * 0.9, row + 2.4),
                            ],
                            egui::Stroke::new(1.7, theme.accent),
                        );
                    }
                    BracketStyle::Sketch => {}
                }
                // 分支到子主题的小花括号。
                let spine2 = branch_x + branch_w + 4.0;
                brace(spine2, row - sub_off, row, row + sub_off, 3.2, ink);
                for (k, dy) in [-sub_off, sub_off].into_iter().enumerate() {
                    let w = if k == 0 { 9.0 } else { 11.0 };
                    painter.rect_filled(
                        egui::Rect::from_min_size(
                            egui::pos2(child_x, row + dy - 1.2),
                            egui::vec2(w, 2.4),
                        ),
                        1.2,
                        light,
                    );
                }
            }
        }
        MindSkeleton::ArcFan => {
            // 中心 + 每侧三个方框，中心到方框画弧线；同一水平线上自然成直线。
            let both = dir == MindDir::Both;
            let left = dir == MindDir::Left;
            let root = if both {
                c
            } else {
                egui::pos2(
                    if left {
                        area.right() - 12.0
                    } else {
                        area.left() + 12.0
                    },
                    c.y,
                )
            };
            node(root, 22.0, 8.0, theme.accent);
            let sides: &[f32] = if both {
                &[-1.0, 1.0]
            } else {
                &[if left { -1.0 } else { 1.0 }]
            };
            for &sx in sides {
                for dy in [-12.0, 0.0, 12.0] {
                    let p = egui::pos2(root.x + sx * 32.0, c.y + dy);
                    let start = egui::pos2(root.x + sx * 11.0, c.y);
                    let end = egui::pos2(p.x - sx * 8.0, p.y);
                    curve(painter, start, end, ink);
                    node(p, 16.0, 6.0, theme.dim);
                }
            }
        }
        MindSkeleton::Logic | MindSkeleton::LogicLine | MindSkeleton::CenterMap
            if dir == MindDir::Both || skeleton == MindSkeleton::CenterMap =>
        {
            node(c, 22.0, 8.0, theme.accent);
            for dy in [-10.0, 10.0] {
                for sx in [-1.0, 1.0] {
                    let p = egui::pos2(c.x + sx * 29.0, c.y + dy);
                    painter.line_segment([c, p], ink);
                    node(p, 16.0, 6.0, theme.dim);
                }
            }
        }
        MindSkeleton::Logic
        | MindSkeleton::LogicLine
        | MindSkeleton::CenterMap
        | MindSkeleton::OrgRight
        | MindSkeleton::OrgLeft => {
            let left = dir == MindDir::Left || skeleton == MindSkeleton::OrgLeft;
            let root = egui::pos2(
                if left {
                    area.right() - 12.0
                } else {
                    area.left() + 12.0
                },
                c.y,
            );
            node(root, 22.0, 8.0, theme.accent);
            for dy in [-10.0, 10.0] {
                let p = egui::pos2(
                    if left {
                        area.left() + 12.0
                    } else {
                        area.right() - 12.0
                    },
                    c.y + dy,
                );
                painter.line_segment([root, p], ink);
                node(p, 16.0, 6.0, theme.dim);
            }
        }
        MindSkeleton::OrgDown => {
            // 经典三层：根在顶部，两个分支各带两个子节点。
            let root = egui::pos2(c.x, area.top() + 7.0);
            node(root, 26.0, 8.0, theme.accent);
            let row1 = egui::pos2(c.x, area.top() + 19.0);
            painter.line_segment([egui::pos2(root.x, root.y + 4.0), row1], ink);
            for dx in [-22.0_f32, 22.0] {
                let child = egui::pos2(c.x + dx, area.top() + 26.0);
                painter.line_segment([row1, egui::pos2(child.x, row1.y)], ink);
                painter.line_segment(
                    [
                        egui::pos2(child.x, row1.y),
                        egui::pos2(child.x, child.y - 3.0),
                    ],
                    ink,
                );
                node(child, 18.0, 6.0, theme.dim);
                let row2 = egui::pos2(child.x, area.top() + 39.0);
                painter.line_segment([egui::pos2(child.x, child.y + 3.0), row2], ink);
                for gdx in [-8.0_f32, 8.0] {
                    let g = egui::pos2(child.x + gdx, area.bottom() - 4.0);
                    painter.line_segment([row2, egui::pos2(g.x, row2.y)], ink);
                    painter
                        .line_segment([egui::pos2(g.x, row2.y), egui::pos2(g.x, g.y - 2.0)], ink);
                    node(g, 12.0, 4.0, theme.dim);
                }
            }
        }
        MindSkeleton::OrgUp => {
            let root = egui::pos2(c.x, area.bottom() - 6.0);
            node(root, 22.0, 8.0, theme.accent);
            for dx in [-18.0, 18.0] {
                let p = egui::pos2(c.x + dx, area.top() + 6.0);
                painter.line_segment([root, p], ink);
                node(p, 16.0, 6.0, theme.dim);
            }
        }
        MindSkeleton::OrgRound => {
            // 与经典同构，节点改为空心描边，连线走圆角。
            let root = egui::pos2(c.x, area.top() + 7.0);
            outline(root, 26.0, 8.0);
            for dx in [-22.0_f32, 22.0] {
                let child = egui::pos2(c.x + dx, area.top() + 26.0);
                rounded_elbow(
                    egui::pos2(root.x, root.y + 4.0),
                    egui::pos2(child.x, child.y - 3.0),
                    4.0,
                );
                outline(child, 18.0, 6.0);
                for gdx in [-8.0_f32, 8.0] {
                    let g = egui::pos2(child.x + gdx, area.bottom() - 4.0);
                    rounded_elbow(
                        egui::pos2(child.x, child.y + 3.0),
                        egui::pos2(g.x, g.y - 2.0),
                        3.0,
                    );
                    outline(g, 12.0, 4.0);
                }
            }
        }
        MindSkeleton::OrgDouble => {
            // 两个深色顶框并排，各自向下挂两个子框。
            for top_x in [c.x - 20.0_f32, c.x + 20.0] {
                let top = egui::pos2(top_x, area.top() + 8.0);
                node(top, 20.0, 10.0, theme.accent);
                painter.line_segment(
                    [egui::pos2(top.x, top.y + 5.0), egui::pos2(top.x, c.y)],
                    ink,
                );
                for dx in [-12.0_f32, 12.0] {
                    let p = egui::pos2(top.x + dx, area.bottom() - 6.0);
                    painter.line_segment([egui::pos2(top.x, c.y), egui::pos2(p.x, c.y)], ink);
                    painter.line_segment([egui::pos2(p.x, c.y), p], ink);
                    node(p, 14.0, 6.0, theme.dim);
                }
            }
        }
        MindSkeleton::OrgGroup => {
            // 分组：三个分支各自带两个子节点，和经典两分支区分开。
            let root = egui::pos2(c.x, area.top() + 6.0);
            node(root, 22.0, 8.0, theme.accent);
            let mid1 = root.y + 12.0;
            for dx in [-28.0_f32, 0.0, 28.0] {
                let child = egui::pos2(c.x + dx, root.y + 19.0);
                painter.line_segment(
                    [egui::pos2(root.x, root.y + 4.0), egui::pos2(root.x, mid1)],
                    ink,
                );
                painter.line_segment([egui::pos2(root.x, mid1), egui::pos2(child.x, mid1)], ink);
                painter.line_segment(
                    [
                        egui::pos2(child.x, mid1),
                        egui::pos2(child.x, child.y - 3.0),
                    ],
                    ink,
                );
                node(child, 16.0, 6.0, theme.dim);
                let mid2 = child.y + 11.0;
                for gdx in [-6.5_f32, 6.5] {
                    let g = egui::pos2(child.x + gdx, area.bottom() - 4.0);
                    painter.line_segment(
                        [
                            egui::pos2(child.x, child.y + 3.0),
                            egui::pos2(child.x, mid2),
                        ],
                        ink,
                    );
                    painter.line_segment([egui::pos2(child.x, mid2), egui::pos2(g.x, mid2)], ink);
                    painter.line_segment([egui::pos2(g.x, mid2), egui::pos2(g.x, g.y - 2.0)], ink);
                    node(g, 10.0, 4.0, theme.dim);
                }
            }
        }
        MindSkeleton::OrgAlign => {
            // 左对齐列表：根在顶部左侧，子节点沿一条竖脊向下排列。
            let root = egui::pos2(area.left() + 18.0, area.top() + 7.0);
            node(root, 26.0, 8.0, theme.accent);
            let spine_x = root.x;
            painter.line_segment(
                [
                    egui::pos2(spine_x, root.y + 4.0),
                    egui::pos2(spine_x, area.bottom() - 6.0),
                ],
                ink,
            );
            for k in 0..3 {
                let row_y = area.top() + 20.0 + k as f32 * 13.0;
                let p = egui::pos2(spine_x + 32.0, row_y);
                painter.line_segment(
                    [egui::pos2(spine_x, row_y), egui::pos2(p.x - 12.0, row_y)],
                    ink,
                );
                node(p, 24.0, 5.0, theme.dim);
            }
        }
        MindSkeleton::TreeRight
        | MindSkeleton::TreeLeft
        | MindSkeleton::TreeDown
        | MindSkeleton::TreeUp
        | MindSkeleton::TreeBoth
        | MindSkeleton::TreeFan => {
            // 树形图六种骨架共用「中心在上 + 竖直主干 + 分支挂两侧」的缩略图。
            // 用 96×56 的设计画布 + 统一缩放，既能在 74 高的画廊卡片里画，
            // 也能在样式面板入口那个更矮的小盒子里完整放下，不会溢出。
            const DW: f32 = 96.0;
            const DH: f32 = 56.0;
            let scale = (area.width() / DW).min(area.height() / DH) * 0.82;
            let ox = area.center().x - DW * scale / 2.0;
            let oy = area.center().y - DH * scale / 2.0;
            let pt = |x: f32, y: f32| egui::pos2(ox + x * scale, oy + y * scale);
            let sz = |v: f32| v * scale;
            let mode = match skeleton {
                MindSkeleton::TreeDown => -1,
                MindSkeleton::TreeUp | MindSkeleton::TreeBoth => 1,
                _ => 0,
            };
            // 设计坐标：中心在上，主干竖直向下，两级分支分别挂在 y=25 / 40。
            let root = pt(38.0, 9.0);
            let by = [pt(0.0, 25.0).y, pt(0.0, 40.0).y];
            let trunk_x = root.x;
            painter.line_segment(
                [
                    egui::pos2(trunk_x, pt(0.0, 13.0).y),
                    egui::pos2(trunk_x, by[1]),
                ],
                ink,
            );
            let solid = |p: egui::Pos2, w: f32, h: f32, fill: egui::Color32| {
                painter.rect_filled(
                    egui::Rect::from_center_size(p, egui::vec2(sz(w), sz(h))),
                    sz(2.5),
                    fill,
                );
            };
            let hollow = |p: egui::Pos2, w: f32, h: f32| {
                let r = egui::Rect::from_center_size(p, egui::vec2(sz(w), sz(h)));
                painter.rect_filled(r, sz(2.5), egui::Color32::WHITE);
                painter.rect_stroke(
                    r,
                    sz(2.5),
                    egui::Stroke::new(1.0, theme.dim),
                    egui::StrokeKind::Inside,
                );
            };
            let rule = |p: egui::Pos2, w: f32, color: egui::Color32, double: bool| {
                let x0 = p.x - sz(w) / 2.0;
                painter.line_segment(
                    [
                        egui::pos2(x0, p.y + sz(3.0)),
                        egui::pos2(x0 + sz(w), p.y + sz(3.0)),
                    ],
                    egui::Stroke::new((1.4 * scale).max(0.8), color),
                );
                if double {
                    painter.line_segment(
                        [
                            egui::pos2(x0, p.y + sz(6.0)),
                            egui::pos2(x0 + sz(w), p.y + sz(6.0)),
                        ],
                        egui::Stroke::new((1.4 * scale).max(0.8), color),
                    );
                }
            };
            match skeleton {
                MindSkeleton::TreeLeft => rule(root, 22.0, theme.accent, true),
                MindSkeleton::TreeUp => hollow(root, 22.0, 8.0),
                MindSkeleton::TreeDown => {
                    painter.rect_stroke(
                        egui::Rect::from_center_size(
                            root + egui::vec2(sz(3.0), sz(2.0)),
                            egui::vec2(sz(22.0), sz(8.0)),
                        ),
                        sz(2.5),
                        egui::Stroke::new(1.0, theme.accent),
                        egui::StrokeKind::Inside,
                    );
                    solid(root, 22.0, 8.0, theme.accent);
                }
                MindSkeleton::TreeFan => {
                    let pts: Vec<egui::Pos2> = (0..20)
                        .map(|k| {
                            let a = std::f32::consts::TAU * k as f32 / 20.0;
                            let j = ((k as f32 * 3.7).sin() * 0.8).abs();
                            pt(38.0 + a.cos() * (11.0 + j), 9.0 + a.sin() * (4.5 + j * 0.4))
                        })
                        .collect();
                    painter.add(egui::Shape::convex_polygon(
                        pts,
                        theme.accent,
                        egui::Stroke::NONE,
                    ));
                }
                _ => solid(root, 22.0, 8.0, theme.accent),
            }
            for (k, &y) in by.iter().enumerate() {
                let side = if mode == -1 {
                    -1
                } else if mode == 1 {
                    1
                } else if k % 2 == 0 {
                    1
                } else {
                    -1
                };
                let bx = pt(38.0 + side as f32 * 20.0, 0.0).x;
                painter.line_segment([egui::pos2(trunk_x, y), egui::pos2(bx, y)], ink);
                let bp = egui::pos2(bx, y);
                match skeleton {
                    MindSkeleton::TreeLeft => rule(bp, 16.0, theme.dim, false),
                    MindSkeleton::TreeUp => hollow(bp, 16.0, 6.0),
                    MindSkeleton::TreeDown => {
                        painter.rect_stroke(
                            egui::Rect::from_center_size(
                                bp + egui::vec2(sz(2.5), sz(2.0)),
                                egui::vec2(sz(16.0), sz(6.5)),
                            ),
                            sz(2.0),
                            egui::Stroke::new(0.9, theme.dim),
                            egui::StrokeKind::Inside,
                        );
                        solid(bp, 16.0, 6.5, theme.dim);
                    }
                    _ => solid(bp, 16.0, 6.5, theme.dim),
                }
                // 分支下方竖线 + 两个子节点。
                let cx = pt(38.0 + side as f32 * 32.0, 0.0).x;
                painter.line_segment(
                    [
                        egui::pos2(bx, pt(0.0, 25.0).y + sz(3.0)),
                        egui::pos2(bx, y + sz(7.0)),
                    ],
                    ink,
                );
                for (k2, &cy) in [y + sz(4.0), y + sz(7.0)].iter().enumerate() {
                    painter.line_segment(
                        [
                            egui::pos2(bx, cy),
                            egui::pos2(cx - side as f32 * sz(2.0), cy),
                        ],
                        ink,
                    );
                    let cp = egui::pos2(cx + side as f32 * sz(1.0), cy);
                    match skeleton {
                        MindSkeleton::TreeLeft | MindSkeleton::TreeBoth | MindSkeleton::TreeFan => {
                            rule(cp, 9.0, theme.dim, false)
                        }
                        MindSkeleton::TreeUp => hollow(cp, 9.0, 4.0),
                        _ => solid(cp, 10.0, 4.0, theme.dim),
                    }
                    let _ = k2;
                }
            }
        }
        MindSkeleton::TreeTableDown
        | MindSkeleton::TreeTableRight
        | MindSkeleton::TreeTableSketch => {
            // 树形表格：无缝矩形切割网格。三种骨架的切分方向 / 配色不同，
            // 共用一个 80×56 的设计画布 + 自适应缩放，避免在小盒子里溢出。
            const DW: f32 = 80.0;
            const DH: f32 = 56.0;
            let scale = (area.width() / DW).min(area.height() / DH) * 0.86;
            let ox = area.center().x - DW * scale / 2.0;
            let oy = area.center().y - DH * scale / 2.0;
            let pt = |x: f32, y: f32| egui::pos2(ox + x * scale, oy + y * scale);
            let top = skeleton != MindSkeleton::TreeTableRight;
            let sketch = skeleton == MindSkeleton::TreeTableSketch;
            let fill = |x0: f32, y0: f32, x1: f32, y1: f32, c: egui::Color32| {
                painter.rect_filled(egui::Rect::from_min_max(pt(x0, y0), pt(x1, y1)), 0.0, c);
            };
            let frame = |x0: f32, y0: f32, x1: f32, y1: f32| {
                painter.rect_stroke(
                    egui::Rect::from_min_max(pt(x0, y0), pt(x1, y1)),
                    0.0,
                    egui::Stroke::new(1.0 * scale + 0.4, theme.dim),
                    egui::StrokeKind::Inside,
                );
            };
            let line = |xa: f32, ya: f32, xb: f32, yb: f32| {
                painter.line_segment(
                    [pt(xa, ya), pt(xb, yb)],
                    egui::Stroke::new(1.0 * scale + 0.4, theme.dim),
                );
            };
            let pale = egui::Color32::from_rgb(0xE7, 0xEB, 0xF0);
            let dark = egui::Color32::from_rgb(0x8D, 0x9A, 0xAD);
            if top {
                // 中心占顶部整行；手绘版这一行是深色刷条。
                let root_h = if sketch { 14.0 } else { 12.0 };
                fill(0.0, 0.0, DW, root_h, if sketch { dark } else { pale });
                if sketch {
                    for k in 0..5 {
                        let y = 2.0 + k as f32 * 2.6;
                        line(2.0, y, DW - 2.0, y);
                    }
                } else {
                    frame(0.0, 0.0, DW, root_h);
                }
                // 主体三行：第一行左侧大格 + 右侧三小格。
                let body_top = root_h;
                let row = (DH - body_top) / 3.0;
                let split = DW * 0.55;
                for k in 0..3 {
                    let y0 = body_top + row * k as f32;
                    let y1 = y0 + row;
                    if k == 0 {
                        fill(0.0, y0, split, y1, pale);
                        frame(0.0, y0, split, y1);
                        for j in 1..3 {
                            let yy = y0 + row * j as f32 / 3.0;
                            line(split, yy, DW, yy);
                        }
                        frame(split, y0, DW, y1);
                    } else {
                        fill(0.0, y0, DW, y1, pale);
                        frame(0.0, y0, DW, y1);
                    }
                }
                frame(0.0, 0.0, DW, DH);
            } else {
                // 中心占左侧整列，右侧三行，第一行再切三小格。
                let split = DW * 0.42;
                fill(0.0, 0.0, split, DH, pale);
                frame(0.0, 0.0, split, DH);
                let row = DH / 3.0;
                for k in 0..3 {
                    let y0 = row * k as f32;
                    let y1 = y0 + row;
                    if k == 0 {
                        for j in 1..3 {
                            let yy = y0 + row * j as f32 / 3.0;
                            line(split, yy, DW, yy);
                        }
                        let cut = split + (DW - split) * 0.62;
                        line(cut, y0, cut, y1);
                    }
                }
                frame(split, 0.0, DW, DH);
                frame(0.0, 0.0, DW, DH);
            }
        }
        MindSkeleton::FishboneRight
        | MindSkeleton::FishboneLeft
        | MindSkeleton::FishboneRib
        | MindSkeleton::FishboneFish
        | MindSkeleton::FishboneFishRib => {
            let left = skeleton == MindSkeleton::FishboneLeft;
            let fish = skeleton.fishbone_fish();
            let rib = skeleton.fishbone_rib();
            let root = egui::pos2(
                if left {
                    area.right() - 14.0
                } else {
                    area.left() + 14.0
                },
                c.y,
            );
            let head_x = if left {
                area.left() + 14.0
            } else {
                area.right() - 14.0
            };
            let spine_end = egui::pos2(head_x, c.y);
            if fish {
                // 鱼头 / 鱼尾：缩略图里用实心轮廓表示。
                painter.circle_filled(root, 11.0, theme.accent);
                painter.add(egui::Shape::convex_polygon(
                    vec![
                        egui::pos2(root.x + if left { 6.0 } else { -6.0 }, root.y - 11.0),
                        egui::pos2(root.x + if left { 18.0 } else { -18.0 }, root.y),
                        egui::pos2(root.x + if left { 6.0 } else { -6.0 }, root.y + 11.0),
                    ],
                    theme.accent,
                    egui::Stroke::NONE,
                ));
                let tail_dir = if left { -1.0 } else { 1.0 };
                // 鱼尾上下两片三角，中间留出 V 形缺口。
                for sign in [-1.0_f32, 1.0] {
                    painter.add(egui::Shape::convex_polygon(
                        vec![
                            egui::pos2(spine_end.x + tail_dir * 2.0, c.y),
                            egui::pos2(spine_end.x + tail_dir * 2.0, c.y + sign * 11.0),
                            egui::pos2(spine_end.x + tail_dir * 15.0, c.y + sign * 15.0),
                            egui::pos2(spine_end.x + tail_dir * 8.0, c.y + sign * 4.0),
                        ],
                        theme.accent,
                        egui::Stroke::NONE,
                    ));
                }
            } else {
                node(root, 20.0, 8.0, theme.accent);
            }
            painter.line_segment([root, spine_end], ink);
            // 三根主刺：上、下、上，末端挂子节点。
            let bones = [(0.36, -1.0, rib), (0.58, 1.0, false), (0.78, -1.0, rib)];
            for (t, side, extra) in bones {
                let anchor = egui::pos2(root.x + (spine_end.x - root.x) * t, c.y);
                let tip = egui::pos2(anchor.x, c.y + side * 13.0);
                painter.line_segment([anchor, tip], ink);
                node(tip, 15.0, 5.0, theme.dim);
                if extra {
                    for k in 0..2 {
                        let y = c.y + side * (5.0 + k as f32 * 4.0);
                        painter.line_segment(
                            [
                                egui::pos2(anchor.x, y),
                                egui::pos2(anchor.x + if left { -9.0 } else { 9.0 }, y),
                            ],
                            egui::Stroke::new(0.9, theme.dim),
                        );
                    }
                }
            }
        }
        MindSkeleton::FishboneSketch => {
            // 手绘鱼骨：深色中心块 + 水平主干 + 三根斜刺，末端挂浅灰文字条。
            // 参考缩略图没有额外的手绘弧线，刺是斜的、节点是实心浅灰块。
            let root = egui::pos2(area.left() + 14.0, c.y);
            node(root, 22.0, 13.0, theme.accent);
            let spine_start = egui::pos2(root.x + 11.0, c.y);
            let spine_end = egui::pos2(area.right() - 14.0, c.y);
            painter.line_segment([spine_start, spine_end], ink);
            let span = spine_end.x - spine_start.x;
            for (t, side) in [(0.30, -1.0_f32), (0.53, 1.0), (0.78, -1.0)] {
                let anchor_x = spine_start.x + span * t;
                let tip = egui::pos2(anchor_x + 6.0, c.y + side * 12.0);
                painter.line_segment([egui::pos2(anchor_x, c.y), tip], ink);
                node(
                    egui::pos2(tip.x + 2.0, tip.y + side * 4.5),
                    19.0,
                    8.5,
                    theme.dim,
                );
            }
            // 第一根上刺旁的小短横：对应参考图里手绘分支的短刺。
            let stub_x = spine_start.x + span * 0.30 + 6.0;
            painter.line_segment(
                [
                    egui::pos2(stub_x, c.y - 6.0),
                    egui::pos2(stub_x + 7.0, c.y - 6.0),
                ],
                egui::Stroke::new(1.0, theme.dim),
            );
        }
        MindSkeleton::TimelineDown
        | MindSkeleton::TimelineUp
        | MindSkeleton::TimelineRight
        | MindSkeleton::TimelineLeft
        | MindSkeleton::TimelineCenter => {
            let circle = skeleton.timeline_circle();
            let hollow = skeleton.timeline_outline();
            let text = skeleton.timeline_text();
            let y = c.y;
            let x0 = area.left() + 16.0;
            let x1 = area.left() + area.width() * 0.46;
            let x2 = area.left() + area.width() * 0.74;
            painter.line_segment([egui::pos2(x0, y), egui::pos2(area.right() - 10.0, y)], ink);
            // 根节点：极简样式画短横条 + 下划线，其余画卡片 / 空心框。
            if text {
                painter.line_segment(
                    [egui::pos2(x0 - 8.0, y - 2.0), egui::pos2(x0 + 8.0, y - 2.0)],
                    egui::Stroke::new(2.6, theme.accent),
                );
                painter.line_segment(
                    [egui::pos2(x0 - 8.0, y + 5.0), egui::pos2(x0 + 2.0, y + 5.0)],
                    egui::Stroke::new(1.4, theme.dim),
                );
            } else if hollow {
                outline(egui::pos2(x0, y), 20.0, 10.0);
            } else {
                node(egui::pos2(x0, y), 20.0, 10.0, theme.accent);
            }
            // 两个一级节点，子树上下交替。
            for (idx, &x) in [x1, x2].iter().enumerate() {
                let up = idx % 2 == 0;
                let side = if up { -1.0 } else { 1.0 };
                let by = y + side * 11.0;
                if text {
                    painter.line_segment(
                        [egui::pos2(x - 6.0, y - 2.0), egui::pos2(x + 6.0, y - 2.0)],
                        egui::Stroke::new(2.2, theme.accent),
                    );
                    painter.line_segment([egui::pos2(x, y), egui::pos2(x, by)], ink);
                    painter.line_segment([egui::pos2(x, by), egui::pos2(x + 26.0, by)], ink);
                    for k in 0..2 {
                        let ly = by + side * (k as f32 * 5.0);
                        painter.line_segment(
                            [egui::pos2(x + 14.0, ly), egui::pos2(x + 26.0, ly)],
                            egui::Stroke::new(1.4, theme.dim),
                        );
                    }
                } else {
                    if circle {
                        painter.circle_filled(egui::pos2(x, y), 5.5, theme.accent);
                    } else if hollow {
                        painter.circle_filled(egui::pos2(x, y), 5.0, egui::Color32::WHITE);
                        painter.circle_stroke(
                            egui::pos2(x, y),
                            5.0,
                            egui::Stroke::new(1.0, theme.dim),
                        );
                    } else {
                        node(egui::pos2(x, y), 14.0, 7.0, theme.dim);
                    }
                    painter.line_segment([egui::pos2(x, y), egui::pos2(x, by)], ink);
                    painter.line_segment([egui::pos2(x, by), egui::pos2(x + 26.0, by)], ink);
                    for k in 0..2 {
                        let py = by + side * (k as f32 * 7.0);
                        if hollow {
                            outline(egui::pos2(x + 19.0, py), 13.0, 5.0);
                        } else {
                            node(egui::pos2(x + 19.0, py), 13.0, 5.0, theme.dim);
                        }
                    }
                }
            }
            if skeleton.timeline_sketch() {
                // 右上角两笔手绘弧线。
                let sx = area.right() - 12.0;
                let sy = area.top() + 7.0;
                for dy in [0.0_f32, 5.0] {
                    painter.add(egui::epaint::QuadraticBezierShape::from_points_stroke(
                        [
                            egui::pos2(sx - 9.0, sy + dy),
                            egui::pos2(sx - 4.0, sy + dy - 5.0),
                            egui::pos2(sx, sy + dy + 3.0),
                        ],
                        false,
                        egui::Color32::TRANSPARENT,
                        egui::Stroke::new(1.2, theme.accent),
                    ));
                }
            }
        }
        MindSkeleton::Radial | MindSkeleton::Network | MindSkeleton::Star => {
            node(c, 20.0, 8.0, theme.accent);
            let n = if skeleton == MindSkeleton::Star { 4 } else { 6 };
            let radius = if skeleton == MindSkeleton::Network {
                28.0
            } else {
                26.0
            };
            for k in 0..n {
                let a = std::f32::consts::TAU * k as f32 / n as f32 - std::f32::consts::FRAC_PI_2;
                let p = egui::pos2(c.x + a.cos() * radius, c.y + a.sin() * radius);
                painter.line_segment([c, p], ink);
                node(p, 16.0, 6.0, theme.dim);
            }
        }
        MindSkeleton::BracketRight | MindSkeleton::BracketLeft => {
            let left = skeleton == MindSkeleton::BracketLeft;
            let root = egui::pos2(
                if left {
                    area.right() - 12.0
                } else {
                    area.left() + 12.0
                },
                c.y,
            );
            node(root, 22.0, 8.0, theme.accent);
            let spine_x = c.x + if left { -8.0 } else { 8.0 };
            painter.line_segment([root, egui::pos2(spine_x, root.y)], ink);
            let top = c.y - 12.0;
            let bottom = c.y + 12.0;
            painter.line_segment([egui::pos2(spine_x, top), egui::pos2(spine_x, bottom)], ink);
            for y in [top, bottom] {
                let p = egui::pos2(
                    if left {
                        area.left() + 12.0
                    } else {
                        area.right() - 12.0
                    },
                    y,
                );
                painter.line_segment([egui::pos2(spine_x, y), p], ink);
                node(p, 16.0, 6.0, theme.dim);
            }
        }
    }
}
