use super::*;
use crate::prelude::*;

/// 圆角矩形轮廓采样点（顺时针，从右上角开始）。
pub fn round_rect_points(rect: Rect, radius: f32) -> Vec<Pos2> {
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
pub fn ellipse_points(rect: Rect, steps: usize) -> Vec<Pos2> {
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
pub fn quad_samples(p0: Pos2, p1: Pos2, p2: Pos2, n: usize, out: &mut Vec<Pos2>) {
    for i in 1..=n {
        let t = i as f32 / n as f32;
        let u = 1.0 - t;
        out.push(egui::pos2(
            u * u * p0.x + 2.0 * u * t * p1.x + t * t * p2.x,
            u * u * p0.y + 2.0 * u * t * p1.y + t * t * p2.y,
        ));
    }
}

/// 三次贝塞尔采样：返回除起点外的 n 个点。
pub fn cubic_samples(p0: Pos2, p1: Pos2, p2: Pos2, p3: Pos2, n: usize) -> Vec<Pos2> {
    (1..=n)
        .map(|i| {
            let t = i as f32 / n as f32;
            let u = 1.0 - t;
            egui::pos2(
                u * u * u * p0.x
                    + 3.0 * u * u * t * p1.x
                    + 3.0 * u * t * t * p2.x
                    + t * t * t * p3.x,
                u * u * u * p0.y
                    + 3.0 * u * u * t * p1.y
                    + 3.0 * u * t * t * p2.y
                    + t * t * t * p3.y,
            )
        })
        .collect()
}

/// 圆角折线：先横移到 trunk_x，再竖移到子节点高度，最后横移到子节点。
/// 两个拐角用小圆弧过渡，半径随纵向落差收口，短连线也不会画出卷曲。
pub fn rounded_elbow_points(start: Pos2, trunk_x: f32, end: Pos2, radius: f32) -> Vec<Pos2> {
    let dy = (end.y - start.y).abs();
    let horizontal = (trunk_x - start.x).abs().min((end.x - trunk_x).abs());
    let r = radius.min(dy * 0.5).min(horizontal * 0.8);
    if r < 0.5 || dy < 1.0 {
        return vec![
            start,
            Pos2::new(trunk_x, start.y),
            Pos2::new(trunk_x, end.y),
            end,
        ];
    }
    let dir = if end.x >= start.x { 1.0 } else { -1.0 };
    let vy = if end.y >= start.y { 1.0 } else { -1.0 };
    let mut pts = vec![start];
    let c1_end = Pos2::new(trunk_x, start.y + vy * r);
    pts.push(Pos2::new(trunk_x - dir * r, start.y));
    quad_samples(
        Pos2::new(trunk_x - dir * r, start.y),
        Pos2::new(trunk_x, start.y),
        c1_end,
        6,
        &mut pts,
    );
    let c2_start = Pos2::new(trunk_x, end.y - vy * r);
    pts.push(c2_start);
    quad_samples(
        c2_start,
        Pos2::new(trunk_x, end.y),
        Pos2::new(trunk_x + dir * r, end.y),
        6,
        &mut pts,
    );
    pts.push(end);
    pts
}

/// 父子连线的一条完整走线（从父节点边缘到子节点边缘）。
pub fn connector_points(kind: MindConnector, start: Pos2, end: Pos2, zoom: f32) -> Vec<Pos2> {
    let dx = end.x - start.x;
    let mid_x = start.x + dx * 0.5;
    // 分支类型在靠近父节点处就分叉，多条连线更容易叠出「主干 + 分叉」的观感。
    let fork_x = start.x + dx * 0.34;
    match kind {
        MindConnector::Curve | MindConnector::CurveBranch => {
            // 与主画布一致：起点竖直起笔、终点水平收尾的二次贝塞尔。
            let cx = if kind == MindConnector::Curve {
                start.x + dx * 0.12
            } else {
                fork_x
            };
            let mut pts = vec![start];
            quad_samples(start, Pos2::new(cx, end.y), end, 18, &mut pts);
            pts
        }
        MindConnector::SharpElbow => vec![
            start,
            Pos2::new(mid_x, start.y),
            Pos2::new(mid_x, end.y),
            end,
        ],
        MindConnector::LineBranch => vec![start, Pos2::new(fork_x, start.y), end],
        MindConnector::RoundElbow => rounded_elbow_points(start, mid_x, end, 10.0 * zoom),
        MindConnector::RoundBranch => rounded_elbow_points(start, fork_x, end, 12.0 * zoom),
    }
}

/// 连线类型选择器里的迷你图标路径，形状与项目里的连线算法一一对应。
pub(crate) fn connector_icon_paths(kind: MindConnector, rect: Rect) -> Vec<Vec<Pos2>> {
    let w = rect.width();
    let h = rect.height();
    let mid_y = rect.center().y;
    let stub = Pos2::new(rect.left() + w * 0.08, mid_y);
    let fork = Pos2::new(rect.left() + w * 0.34, mid_y);
    let end_x = rect.right() - w * 0.08;
    let ys = [rect.top() + h * 0.18, rect.bottom() - h * 0.18];
    let mut out = Vec::new();
    match kind {
        MindConnector::Curve => {
            for y in ys {
                let mut pts = vec![stub];
                quad_samples(
                    stub,
                    Pos2::new(stub.x, y),
                    Pos2::new(end_x, y),
                    18,
                    &mut pts,
                );
                out.push(pts);
            }
        }
        MindConnector::RoundElbow => {
            out.push(vec![stub, fork]);
            for y in ys {
                let sign = if y < mid_y { -1.0 } else { 1.0 };
                let r = (h * 0.16).min((y - mid_y).abs() * 0.55);
                let mut pts = vec![fork, Pos2::new(fork.x, y - sign * r)];
                quad_samples(
                    Pos2::new(fork.x, y - sign * r),
                    Pos2::new(fork.x, y),
                    Pos2::new(fork.x + r, y),
                    8,
                    &mut pts,
                );
                pts.push(Pos2::new(end_x, y));
                out.push(pts);
            }
        }
        MindConnector::SharpElbow => {
            out.push(vec![stub, fork]);
            for y in ys {
                out.push(vec![fork, Pos2::new(fork.x, y), Pos2::new(end_x, y)]);
            }
        }
        MindConnector::RoundBranch => {
            out.push(vec![stub, fork]);
            for y in ys {
                let mut pts = Vec::new();
                quad_samples(
                    fork,
                    Pos2::new(fork.x + w * 0.10, mid_y),
                    Pos2::new(end_x - w * 0.12, y),
                    12,
                    &mut pts,
                );
                pts.push(Pos2::new(end_x, y));
                out.push(pts);
            }
        }
        MindConnector::CurveBranch => {
            out.push(vec![stub, fork]);
            for y in ys {
                let mut pts = Vec::new();
                quad_samples(
                    fork,
                    Pos2::new(fork.x, y),
                    Pos2::new(end_x, y),
                    14,
                    &mut pts,
                );
                out.push(pts);
            }
        }
        MindConnector::LineBranch => {
            out.push(vec![stub, fork]);
            for y in ys {
                out.push(vec![fork, Pos2::new(end_x, y)]);
            }
        }
    }
    out
}

/// 连线类型选择器里的迷你图标。
pub fn paint_connector_icon(
    p: &egui::Painter,
    kind: MindConnector,
    rect: Rect,
    color: Color32,
    stroke_width: f32,
) {
    let stroke = Stroke::new(stroke_width, color);
    for pts in connector_icon_paths(kind, rect) {
        p.add(egui::Shape::line(pts, stroke));
    }
}

/// 云朵：带明显起伏的闭合轮廓，底部略压平。
pub fn cloud_points(rect: Rect) -> Vec<Pos2> {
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
pub fn drop_points(rect: Rect) -> Vec<Pos2> {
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
pub fn heart_points(rect: Rect) -> Vec<Pos2> {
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
pub fn star_points(rect: Rect) -> Vec<Pos2> {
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
/// 按指定的线段/间隔长度沿折线画虚线。
pub fn paint_dash_pattern(
    p: &egui::Painter,
    pts: &[Pos2],
    closed: bool,
    stroke: Stroke,
    dash: f32,
    gap: f32,
) {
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

/// 手绘线：把折线采样成带轻微抖动的折线，观感更像手画的边框。
pub fn sketch_points(pts: &[Pos2], closed: bool, amp: f32) -> Vec<Pos2> {
    if pts.len() < 2 {
        return pts.to_vec();
    }
    let mut edges: Vec<(Pos2, Pos2)> = pts.windows(2).map(|w| (w[0], w[1])).collect();
    if closed && pts.len() > 2 {
        edges.push((pts[pts.len() - 1], pts[0]));
    }
    let mut out = Vec::new();
    for (ei, &(a, b)) in edges.iter().enumerate() {
        let total = (b - a).length();
        if total <= f32::EPSILON {
            continue;
        }
        let dir = (b - a) / total;
        let normal = egui::vec2(-dir.y, dir.x);
        let steps = ((total / 7.0).ceil() as usize).max(1);
        for i in 0..steps {
            let t = i as f32 / steps as f32;
            let wobble = (((ei * 5 + i * 3) as f32) * 1.9).sin() * amp;
            out.push(a + (b - a) * t + normal * wobble);
        }
    }
    if let Some(last) = pts.last() {
        out.push(if closed { pts[0] } else { *last });
    }
    out
}

/// 从矩形中心指向 `toward` 的射线与矩形边框的交点。
pub fn rect_edge_point(rect: Rect, toward: Pos2) -> Pos2 {
    let c = rect.center();
    let d = toward - c;
    if d.length() <= f32::EPSILON {
        return c;
    }
    let sx = if d.x.abs() > 1e-3 {
        rect.width() / 2.0 / d.x.abs()
    } else {
        f32::INFINITY
    };
    let sy = if d.y.abs() > 1e-3 {
        rect.height() / 2.0 / d.y.abs()
    } else {
        f32::INFINITY
    };
    let s = sx.min(sy);
    egui::pos2(c.x + d.x * s, c.y + d.y * s)
}

/// 关联线的几何：起点 / 终点贴在两个节点边框上，中间向一侧弓起，
/// 返回控制点、终点与采样后的曲线点。
pub fn relation_curve(from: Rect, to: Rect, zoom: f32) -> (Pos2, Pos2, Vec<Pos2>) {
    let start = rect_edge_point(from, to.center());
    let end = rect_edge_point(to, from.center());
    let d = end - start;
    let len = d.length();
    let dir = if len > 1e-3 {
        d / len
    } else {
        egui::vec2(1.0, 0.0)
    };
    let normal = egui::vec2(-dir.y, dir.x);
    let bend = (len * 0.22).clamp(10.0 * zoom, 46.0 * zoom);
    let ctrl = start + d * 0.5 + normal * bend;
    let mut pts = Vec::with_capacity(25);
    pts.push(start);
    for i in 1..=24 {
        let t = i as f32 / 24.0;
        let u = 1.0 - t;
        pts.push(egui::pos2(
            u * u * start.x + 2.0 * u * t * ctrl.x + t * t * end.x,
            u * u * start.y + 2.0 * u * t * ctrl.y + t * t * end.y,
        ));
    }
    (ctrl, end, pts)
}

/// 按边框类型画一条路径（闭合或开放）。
pub fn paint_border_pattern(
    p: &egui::Painter,
    pts: &[Pos2],
    closed: bool,
    stroke: Stroke,
    kind: MindBorderStyle,
) {
    match kind {
        MindBorderStyle::Solid => {
            p.add(egui::epaint::PathShape {
                points: pts.to_vec(),
                closed,
                fill: Color32::TRANSPARENT,
                stroke: stroke.into(),
            });
        }
        MindBorderStyle::Dashed => paint_dash_pattern(p, pts, closed, stroke, 6.0, 3.5),
        MindBorderStyle::Dotted => paint_dash_pattern(
            p,
            pts,
            closed,
            Stroke::new(stroke.width.max(1.0), stroke.color),
            1.0,
            3.0 + stroke.width,
        ),
        MindBorderStyle::SolidSketch => {
            let sketched = sketch_points(pts, closed, (1.1 * stroke.width).max(0.8));
            p.add(egui::epaint::PathShape {
                points: sketched,
                closed: false,
                fill: Color32::TRANSPARENT,
                stroke: stroke.into(),
            });
        }
        MindBorderStyle::DashedSketch => {
            let sketched = sketch_points(pts, closed, (1.1 * stroke.width).max(0.8));
            paint_dash_pattern(p, &sketched, false, stroke, 5.0, 3.5);
        }
    }
}

/// 边框类型选择器里的预览：一条水平线段，按对应线型绘制。
pub fn paint_border_style_sample(
    p: &egui::Painter,
    kind: MindBorderStyle,
    rect: Rect,
    color: Color32,
) {
    let y = rect.center().y;
    let pts = vec![Pos2::new(rect.left(), y), Pos2::new(rect.right(), y)];
    paint_border_pattern(p, &pts, false, Stroke::new(1.5, color), kind);
}

/// 凹形状用「质心三角形网格」填充，避免把质心插进路径后，质心到首尾点的
/// 两条连线被当成边界羽毛化，在节点上擦出一个白色三角形。
pub fn filled_polygon(points: &[Pos2], color: Color32, convex: bool) -> egui::Shape {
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

/// 形状选择器里的迷你图标：只描边不填充，括号类直接画分隔符。
pub fn paint_shape_icon(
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
pub fn paint_node_shape(
    p: &egui::Painter,
    style: &MindStyle,
    theme: &Theme,
    visual: &NodePaint,
    r: Rect,
    depth: usize,
    zoom: f32,
    selected: bool,
) {
    let mut r = r;
    // 实心卡片的子主题文字画在横线上方，选中框也跟着抬升，避免框线压在横线上。
    if selected && style.skeleton.basic_style() == Some(BasicStyle::Card) && depth >= 2 {
        r = r.translate(egui::vec2(0.0, -18.0 * zoom));
    }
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
                if selected {
                    p.add(egui::epaint::PathShape {
                        points: pts.clone(),
                        closed: true,
                        fill: Color32::TRANSPARENT,
                        stroke: accent.into(),
                    });
                } else {
                    paint_border_pattern(p, &pts, true, border, visual.border_style);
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
