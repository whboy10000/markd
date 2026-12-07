use super::*;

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
        MindSkeleton::Basic(kind) => {
            // 基础思维导图：12 种迷你示意图，尽量贴近参考图的连线与节点形态。
            let rule = |p: egui::Pos2, w: f32| {
                painter.line_segment(
                    [
                        egui::pos2(p.x - w * 0.5, p.y),
                        egui::pos2(p.x + w * 0.5, p.y),
                    ],
                    egui::Stroke::new(2.0, theme.accent),
                );
            };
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
                                curve(painter, egui::pos2(c.x + sx * 6.0, c.y + dy.signum() * 4.0), end, ink);
                            }
                            node(p, 13.0, 6.0, theme.dim);
                        }
                    }
                }
                BasicStyle::TaperLine => {
                    // 1:1 参考缩略图：空心中心 + 每侧三条线，上下两条由粗到细再压平，
                    // 中间一条水平细线，线端上方是浅灰文字条。
                    let ink = egui::Color32::from_rgb(0x9D, 0xA7, 0xB9);
                    let bar = egui::Color32::from_rgb(0xE7, 0xE7, 0xE7);
                    let cc = egui::pos2(c.x, c.y + 2.0);
                    let root = egui::Rect::from_center_size(cc, egui::vec2(25.0, 12.0));
                    painter.rect_filled(root, 3.5, egui::Color32::WHITE);
                    painter.rect_stroke(
                        root,
                        3.5,
                        egui::Stroke::new(1.2, ink),
                        egui::StrokeKind::Inside,
                    );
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
                        for dy in [-13.0_f32, -1.0, 11.0] {
                            let y = cc.y + dy;
                            // 起点按纵向距离内缩，和主画布的 Mind Elixir 算法一致。
                            let pct = (dy.abs() / 14.0).min(1.0);
                            let start_x = cc.x + sx * (11.0 + (1.0 - pct) * 2.0);
                            let start = egui::pos2(start_x, cc.y);
                            let flat = egui::pos2(cc.x + sx * 17.5, y);
                            let end = egui::pos2(cc.x + sx * 34.0, y);
                            if dy.abs() < 2.0 {
                                painter.line_segment([start, end], egui::Stroke::new(1.8, ink));
                            } else {
                                let control = egui::pos2(start.x, y);
                                let mut pts = vec![start];
                                for k in 1..=8 {
                                    let t = k as f32 / 8.0;
                                    let u = 1.0 - t;
                                    pts.push(egui::pos2(
                                        u * u * start.x + 2.0 * u * t * control.x + t * t * flat.x,
                                        u * u * start.y + 2.0 * u * t * control.y + t * t * flat.y,
                                    ));
                                }
                                taper(&pts, 4.5, 1.2);
                                painter.line_segment([flat, end], egui::Stroke::new(1.2, ink));
                            }
                            painter.rect_filled(
                                egui::Rect::from_center_size(
                                    egui::pos2(cc.x + sx * 29.0, y - 5.0),
                                    egui::vec2(10.0, 3.0),
                                ),
                                1.0,
                                bar,
                            );
                        }
                    }
                }
                BasicStyle::RoundRule => {
                    node(c, 24.0, 10.0, theme.accent);
                    for sx in [-1.0_f32, 1.0] {
                        for dy in [-10.0_f32, 10.0] {
                            let y = c.y + dy;
                            let p = egui::pos2(c.x + sx * 30.0, y);
                            painter.line_segment(
                                [
                                    egui::pos2(c.x + sx * 12.0, c.y),
                                    egui::pos2(c.x + sx * 12.0, y),
                                ],
                                ink,
                            );
                            line(egui::pos2(c.x + sx * 12.0, y), p);
                            rule(p, 14.0);
                            dot_bar(egui::pos2(p.x + sx * 10.0, y), 6.0);
                        }
                    }
                }
                BasicStyle::SharpRule => {
                    node(c, 24.0, 10.0, theme.accent);
                    for sx in [-1.0_f32, 1.0] {
                        for dy in [-10.0_f32, 10.0] {
                            let y = c.y + dy;
                            let p = egui::pos2(c.x + sx * 30.0, y);
                            line(
                                egui::pos2(c.x + sx * 12.0, c.y),
                                egui::pos2(c.x + sx * 20.0, y),
                            );
                            line(egui::pos2(c.x + sx * 20.0, y), p);
                            rule(p, 14.0);
                            dot_bar(egui::pos2(p.x + sx * 10.0, y), 6.0);
                        }
                    }
                }
                BasicStyle::HollowCards => {
                    outline(c, 25.0, 11.0);
                    for sx in [-1.0_f32, 1.0] {
                        for dy in [-10.0_f32, 10.0] {
                            let p = egui::pos2(c.x + sx * 28.0, c.y + dy);
                            curve(
                                painter,
                                egui::pos2(c.x + sx * 13.0, c.y),
                                egui::pos2(p.x - sx * 9.0, p.y),
                                ink,
                            );
                            outline(p, 16.0, 7.0);
                            line(
                                egui::pos2(p.x + sx * 8.0, p.y),
                                egui::pos2(p.x + sx * 11.0, p.y),
                            );
                            outline(egui::pos2(p.x + sx * 16.0, p.y), 8.0, 6.0);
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
                    oval(c, 30.0, 14.0, theme.accent);
                    for sx in [-1.0_f32, 1.0] {
                        for dy in [-10.0_f32, 10.0] {
                            let p = egui::pos2(c.x + sx * 27.0, c.y + dy);
                            curve(
                                painter,
                                egui::pos2(c.x + sx * 15.0, c.y),
                                egui::pos2(p.x - sx * 9.0, p.y),
                                ink,
                            );
                            oval(p, 16.0, 8.0, theme.dim);
                            line(
                                egui::pos2(p.x + sx * 8.0, p.y),
                                egui::pos2(p.x + sx * 13.0, p.y),
                            );
                            rule(egui::pos2(p.x + sx * 17.0, p.y), 7.0);
                        }
                    }
                }
                BasicStyle::SpineRight => {
                    let root = egui::pos2(area.left() + 12.0, c.y);
                    node(root, 18.0, 9.0, theme.accent);
                    let trunk = egui::pos2(area.left() + area.width() * 0.42, c.y);
                    line(egui::pos2(root.x + 9.0, root.y), trunk);
                    line(
                        egui::pos2(trunk.x, c.y - 13.0),
                        egui::pos2(trunk.x, c.y + 13.0),
                    );
                    for dy in [-13.0_f32, -4.5, 4.5, 13.0] {
                        let p = egui::pos2(area.right() - 24.0, c.y + dy);
                        line(egui::pos2(trunk.x, p.y), egui::pos2(p.x - 8.0, p.y));
                        node(p, 16.0, 5.0, theme.dim);
                        line(egui::pos2(p.x + 8.0, p.y), egui::pos2(p.x + 14.0, p.y));
                        dot_bar(egui::pos2(p.x + 18.0, p.y), 6.0);
                    }
                }
                BasicStyle::LongLine => {
                    let root = egui::pos2(area.left() + 12.0, c.y);
                    node(root, 18.0, 9.0, theme.accent);
                    for dy in [-13.0_f32, -4.5, 4.5, 13.0] {
                        let y = c.y + dy;
                        let p = egui::pos2(area.right() - 8.0, y);
                        curve(painter, egui::pos2(root.x + 9.0, root.y), egui::pos2(p.x - 28.0, y), ink);
                        soft(egui::pos2(p.x - 28.0, y), p);
                        dot_bar(egui::pos2(p.x - 18.0, y - 4.0), 12.0);
                    }
                }
                BasicStyle::CapsuleRight => {
                    let root = egui::pos2(area.left() + 16.0, c.y);
                    let rr = egui::Rect::from_center_size(root, egui::vec2(26.0, 11.0));
                    painter.rect_filled(rr, 5.5, egui::Color32::WHITE);
                    painter.rect_stroke(
                        rr,
                        5.5,
                        egui::Stroke::new(1.1, theme.accent),
                        egui::StrokeKind::Inside,
                    );
                    for dy in [-13.0_f32, -4.5, 4.5, 13.0] {
                        let y = c.y + dy;
                        let p = egui::pos2(area.right() - 28.0, y);
                        curve(painter, egui::pos2(rr.right(), c.y), p, ink);
                        dot_bar(egui::pos2(p.x + 8.0, y), 12.0);
                        line(egui::pos2(p.x + 14.0, y), egui::pos2(p.x + 19.0, y));
                        dot_bar(egui::pos2(p.x + 22.0, y), 6.0);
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
                        curve(painter, egui::pos2(rr.right(), sy), egui::pos2(p.x - 10.0, y), ink);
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
                        curve(painter, egui::pos2(root.x + 11.0, root.y), egui::pos2(p.x - 10.0, y), ink);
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
                        curve(painter, egui::pos2(root.x + 11.0, root.y), egui::pos2(p.x - 10.0, y), ink);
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
            // 根节点：卡片 / 双横线 / 手绘圆。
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
                BracketStyle::Sketch => {
                    let pts: Vec<egui::Pos2> = (0..28)
                        .map(|k| {
                            let a = std::f32::consts::TAU * k as f32 / 28.0;
                            let r = 8.5 + ((k as f32 * 2.1).sin() * 0.7);
                            egui::pos2(root_x + r * a.cos(), cy + r * a.sin())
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
                                egui::pos2(root_x - 6.0, cy + dy),
                                egui::pos2(root_x + 6.0, cy + dy - 3.0),
                            ],
                            egui::Stroke::new(1.0, egui::Color32::from_white_alpha(150)),
                        );
                    }
                }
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
                    BracketStyle::Sketch => {
                        painter.rect_filled(
                            egui::Rect::from_min_size(
                                egui::pos2(branch_x, row - 3.4),
                                egui::vec2(branch_w, 6.8),
                            ),
                            3.2,
                            theme.dim,
                        );
                        painter.line_segment(
                            [
                                egui::pos2(branch_x + 3.0, row + 2.0),
                                egui::pos2(branch_x + branch_w - 3.0, row - 1.0),
                            ],
                            egui::Stroke::new(1.0, egui::Color32::from_white_alpha(140)),
                        );
                    }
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
            if kind.sketch() {
                // 右上角的纸张小角标，呼应手绘样式的白方框。
                let sq = egui::Rect::from_min_size(
                    egui::pos2(area.right() - 17.0, area.top() + 3.0),
                    egui::vec2(13.0, 13.0),
                );
                painter.rect_filled(sq, 2.0, egui::Color32::WHITE);
                painter.rect_stroke(
                    sq,
                    2.0,
                    egui::Stroke::new(1.0, egui::Color32::from_rgb(0xED, 0xF1, 0xF6)),
                    egui::StrokeKind::Inside,
                );
                painter.add(egui::epaint::QuadraticBezierShape::from_points_stroke(
                    [
                        egui::pos2(sq.right() - 3.0, sq.bottom() + 1.0),
                        egui::pos2(sq.right() + 1.5, sq.bottom() - 2.0),
                        egui::pos2(sq.right() + 1.0, sq.bottom() + 3.0),
                    ],
                    false,
                    egui::Color32::TRANSPARENT,
                    egui::Stroke::new(1.0, theme.dim),
                ));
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
        MindSkeleton::TreeDown | MindSkeleton::TreeUp | MindSkeleton::TreeTableDown => {
            let up = skeleton == MindSkeleton::TreeUp;
            let root = egui::pos2(
                c.x,
                if up {
                    area.bottom() - 6.0
                } else {
                    area.top() + 6.0
                },
            );
            node(root, 22.0, 8.0, theme.accent);
            for dx in [-18.0, 18.0] {
                let p = egui::pos2(
                    c.x + dx,
                    if up {
                        area.top() + 6.0
                    } else {
                        area.bottom() - 6.0
                    },
                );
                let mid = (root.y + p.y) / 2.0;
                painter.line_segment([root, egui::pos2(root.x, mid)], ink);
                painter.line_segment([egui::pos2(root.x, mid), egui::pos2(p.x, mid)], ink);
                painter.line_segment([egui::pos2(p.x, mid), p], ink);
                node(p, 16.0, 6.0, theme.dim);
            }
        }
        MindSkeleton::TreeBoth => {
            node(c, 22.0, 8.0, theme.accent);
            for dx in [-26.0, 26.0] {
                for dy in [-10.0, 10.0] {
                    let p = egui::pos2(c.x + dx, c.y + dy);
                    painter.line_segment([c, p], ink);
                    node(p, 16.0, 6.0, theme.dim);
                }
            }
        }
        MindSkeleton::TreeFan => {
            let root = egui::pos2(area.left() + 12.0, c.y);
            node(root, 22.0, 8.0, theme.accent);
            for dy in [-12.0, 0.0, 12.0] {
                let p = egui::pos2(area.right() - 12.0, c.y + dy);
                painter.line_segment([root, p], ink);
                node(p, 16.0, 6.0, theme.dim);
            }
        }
        MindSkeleton::TreeRight | MindSkeleton::TreeLeft | MindSkeleton::TreeTableRight => {
            let left = skeleton == MindSkeleton::TreeLeft;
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
                let mid = (root.x + p.x) / 2.0;
                painter.line_segment([root, egui::pos2(mid, root.y)], ink);
                painter.line_segment([egui::pos2(mid, root.y), egui::pos2(mid, p.y)], ink);
                painter.line_segment([egui::pos2(mid, p.y), p], ink);
                node(p, 16.0, 6.0, theme.dim);
            }
        }
        MindSkeleton::FishboneRight
        | MindSkeleton::FishboneLeft
        | MindSkeleton::FishboneRib
        | MindSkeleton::FishboneFish
        | MindSkeleton::FishboneFishRib
        | MindSkeleton::FishboneSketch => {
            let left = skeleton == MindSkeleton::FishboneLeft;
            let fish = skeleton.fishbone_fish();
            let rib = skeleton.fishbone_rib();
            let sketch = skeleton.fishbone_sketch();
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
            if sketch {
                // 右上角两笔手绘弧线。
                let x = area.right() - 14.0;
                let y = area.top() + 8.0;
                for dy in [0.0, 5.0] {
                    painter.add(egui::epaint::QuadraticBezierShape::from_points_stroke(
                        [
                            egui::pos2(x - 8.0, y + dy),
                            egui::pos2(x - 3.0, y + dy - 4.0),
                            egui::pos2(x, y + dy + 3.0),
                        ],
                        false,
                        egui::Color32::TRANSPARENT,
                        egui::Stroke::new(1.2, theme.accent),
                    ));
                }
            }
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
