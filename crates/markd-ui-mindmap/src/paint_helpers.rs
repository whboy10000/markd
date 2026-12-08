use crate::prelude::*;
use super::*;


/// 生成虚线圆角矩形的完整闭合轮廓点序列。
/// 四个圆角按「右上→右下→左下→左上」采样，必须显式闭合（补回左上到右上的顶边），
/// 否则顶边整条缺失，外框看起来只剩左 / 下 / 右三段。
pub fn dashed_round_rect_points(rect: Rect, radius: f32) -> Vec<Pos2> {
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
    // 四个圆角按「右上→右下→左下→左上」采样，首尾之间（左上到右上）
    // 正是矩形的顶边。不闭合的话顶边整条缺失，虚线框看起来只有下半部分。
    if let (Some(first), Some(last)) = (pts.first(), pts.last()) {
        if (*first - *last).length() > f32::EPSILON {
            pts.push(*first);
        }
    }
    pts
}


/// 虚线圆角矩形：沿闭合轮廓采样后按 dash / gap 交替画短段。
pub fn paint_dashed_round_rect(p: &egui::Painter, rect: Rect, radius: f32, stroke: Stroke) {
    let pts = dashed_round_rect_points(rect, radius);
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
pub fn paint_summary_brace(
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

/// 圆角组织图主干：竖直下行 → 圆角 → 水平 → 圆角 → 竖直下行。
pub fn rounded_org_points(start: Pos2, mid_y: f32, end: Pos2, r: f32) -> Vec<Pos2> {
    let dir = (end.x - start.x).signum();
    let r = r.max(0.0).min((end.x - start.x).abs() * 0.45);
    let mut pts = vec![start, Pos2::new(start.x, mid_y - r)];
    let c1 = Pos2::new(start.x, mid_y);
    let e1 = Pos2::new(start.x + dir * r, mid_y);
    for k in 1..=6 {
        let t = k as f32 / 6.0;
        let u = 1.0 - t;
        pts.push(Pos2::new(
            u * u * start.x + 2.0 * u * t * c1.x + t * t * e1.x,
            u * u * (mid_y - r) + 2.0 * u * t * c1.y + t * t * e1.y,
        ));
    }
    let s2 = Pos2::new(end.x - dir * r, mid_y);
    pts.push(s2);
    let c2 = Pos2::new(end.x, mid_y);
    let e2 = Pos2::new(end.x, mid_y + r);
    for k in 1..=6 {
        let t = k as f32 / 6.0;
        let u = 1.0 - t;
        pts.push(Pos2::new(
            u * u * s2.x + 2.0 * u * t * c2.x + t * t * e2.x,
            u * u * s2.y + 2.0 * u * t * c2.y + t * t * e2.y,
        ));
    }
    pts.push(end);
    pts
}

/// 由粗到细的曲线：沿采样点逐段收窄，做出手绘分支的笔锋。
/// `taper` 是过渡占全长的比例，之后的线段保持末端宽度。
pub fn paint_tapered_line(
    p: &egui::Painter,
    pts: &[Pos2],
    start_w: f32,
    end_w: f32,
    taper: f32,
    color: Color32,
) {
    if pts.len() < 2 {
        return;
    }
    let n = (pts.len() - 1) as f32;
    let t_end = taper.clamp(0.01, 1.0);
    let mut prev_w = start_w;
    for (k, seg) in pts.windows(2).enumerate() {
        let t = ((k as f32 + 1.0) / n / t_end).min(1.0);
        let w = start_w + (end_w - start_w) * t;
        p.line_segment([seg[0], seg[1]], Stroke::new(w, color));
        // 段与段之间补一个圆点，宽窄过渡不会有缺口。
        p.circle_filled(seg[0], prev_w * 0.5, color);
        prev_w = w;
    }
    if let Some(last) = pts.last() {
        p.circle_filled(*last, end_w * 0.5, color);
    }
}

/// 分支连线的终点标记；`s` 是标记的基准长度（px）。
pub fn paint_endpoint_marker(
    p: &egui::Painter,
    kind: MindEndpoint,
    tip: Pos2,
    dir: Vec2,
    color: Color32,
    s: f32,
) {
    if kind == MindEndpoint::None {
        return;
    }
    let dir = if dir.length_sq() > 0.0001 {
        dir.normalized()
    } else {
        Vec2::X
    };
    let n = egui::vec2(-dir.y, dir.x);
    let stroke = Stroke::new((s * 0.18).max(1.0), color);
    let tri = |p: &egui::Painter, at: Pos2, len: f32, half: f32| {
        p.add(egui::Shape::convex_polygon(
            vec![at, at - dir * len + n * half, at - dir * len - n * half],
            color,
            Stroke::NONE,
        ));
    };
    let chevron = |p: &egui::Painter, at: Pos2, len: f32, half: f32| {
        let back = at - dir * len;
        p.line_segment([at, back + n * half], stroke);
        p.line_segment([at, back - n * half], stroke);
    };
    match kind {
        MindEndpoint::None => {}
        MindEndpoint::Dot => {
            p.circle_filled(tip - dir * s * 0.28, s * 0.30, color);
        }
        MindEndpoint::ArrowFilled => tri(p, tip, s, s * 0.44),
        MindEndpoint::ArrowOpen => chevron(p, tip, s, s * 0.42),
        MindEndpoint::ArrowChevron => {
            chevron(p, tip - dir * s * 0.2, s * 0.8, s * 0.38);
            p.line_segment([tip - dir * s * 1.2, tip - dir * s * 0.55], stroke);
        }
        MindEndpoint::Square => {
            let c = tip - dir * s * 0.35;
            p.rect_filled(
                Rect::from_center_size(c, egui::vec2(s * 0.62, s * 0.62)),
                (s * 0.06).max(0.5),
                color,
            );
        }
        MindEndpoint::Diamond => {
            let c = tip - dir * s * 0.38;
            let r = s * 0.42;
            p.add(egui::Shape::convex_polygon(
                vec![c + n * r, c + dir * r, c - n * r, c - dir * r],
                color,
                Stroke::NONE,
            ));
        }
        MindEndpoint::ChevronTriple => {
            for k in 0..3 {
                chevron(
                    p,
                    tip - dir * s * 0.55 * k as f32,
                    s * 0.62,
                    s * 0.34,
                );
            }
        }
        MindEndpoint::DoubleArrow => {
            tri(p, tip, s * 0.78, s * 0.36);
            tri(p, tip - dir * s * 0.9, s * 0.78, s * 0.36);
        }
        MindEndpoint::TriLeft => {
            p.add(egui::Shape::convex_polygon(
                vec![
                    tip - dir * s,
                    tip + n * s * 0.42,
                    tip - n * s * 0.42,
                ],
                color,
                Stroke::NONE,
            ));
        }
        MindEndpoint::Bar => {
            let c = tip - dir * s * 0.25;
            p.line_segment([c + n * s * 0.55, c - n * s * 0.55], stroke);
        }
        MindEndpoint::TriSmall => tri(p, tip, s * 0.58, s * 0.28),
    }
}

/// 分支连线的终点标记：tip 为线的末端，dir 指向子节点。
pub fn paint_endpoint(
    p: &egui::Painter,
    kind: MindEndpoint,
    tip: Pos2,
    dir: Vec2,
    color: Color32,
    zoom: f32,
) {
    paint_endpoint_marker(p, kind, tip, dir, color, 8.0 * zoom);
}

/// 绘制入口。`pick` 为真时报告单击/双击命中，供画布编辑器直接改节点。
/// 一级分支在中心节点侧边的起点：按同侧分支的上下顺序均匀铺开，
/// 这样多条线不会全部挤在中心点，而是沿边框扇形展开。
pub fn spread_start_y(layout: &MindLayout, idx: usize, side: i8, a_y: f32, ph: f32) -> f32 {
    let mut same: Vec<usize> = layout
        .metas
        .iter()
        .enumerate()
        .filter(|(k, m)| *k != 0 && m.depth == 1 && m.side == side)
        .map(|(k, _)| k)
        .collect();
    if same.len() < 2 {
        return a_y;
    }
    same.sort_by(|&x, &y| {
        layout.nodes[x]
            .center
            .y
            .total_cmp(&layout.nodes[y].center.y)
    });
    let rank = same
        .iter()
        .position(|&k| k == idx)
        .unwrap_or(same.len() / 2);
    let t = rank as f32 / (same.len() - 1) as f32;
    a_y + (t - 0.5) * 2.0 * ph * 0.9
}
