use crate::prelude::*;
use super::*;

/// 绘制父子节点之间的连线。按骨架类型选择走线方式，并做视口裁剪。
pub fn paint_connections(
    p: &egui::Painter,
    style: &MindStyle,
    theme: &Theme,
    origin: Pos2,
    layout: &MindLayout,
    hidden: &[bool],
    visible: Rect,
    zoom: f32,
) {
    let node_rect = |i: usize| -> Rect {
        Rect::from_center_size(origin + layout.nodes[i].center.to_vec2(), layout.nodes[i].size)
    };
    // 括号图：每个父节点只画一条分组花括号，上下两段按最外侧分支上色。
    if style.skeleton.is_bracket_style() {
        paint_bracket_connections(p, style, theme, origin, layout, hidden, visible, zoom);
        return;
    }
    // 基础思维导图：12 种预设各有整套节点 / 连线几何。
    if style.skeleton.is_basic() {
        paint_basic_connections(p, style, theme, origin, layout, hidden, visible, zoom);
        return;
    }
    // 树形表格：节点拼成无缝格子，不需要任何连线。
    if style.skeleton.is_tree_table() {
        return;
    }
    // 圆形图：扇形 / 圆点 / 气泡 + 放射直线，全部由共享几何生成。
    if style.skeleton.is_circle() {
        for shape in circle_shapes(style, origin, layout, hidden, zoom) {
            match shape {
                CircleShape::Disc(center, r, fill, stroke) => {
                    p.circle_filled(center, r, fill);
                    if let Some((c, w)) = stroke {
                        p.circle_stroke(center, r, Stroke::new(w, c));
                    }
                }
                CircleShape::Ring(center, r, color, w) => {
                    p.circle_stroke(center, r, Stroke::new(w, color));
                }
                CircleShape::Sector(pts, fill) => {
                    p.add(egui::Shape::convex_polygon(pts, fill, Stroke::NONE));
                }
                CircleShape::Line(a, b, color, w) => {
                    p.line_segment([a, b], Stroke::new(w, color));
                }
            }
        }
        return;
    }
    // 矩阵图：表格边框 + 花括号 / 方框树形细分连线。
    if style.skeleton.is_matrix() {
        for shape in matrix_shapes(style, theme, origin, layout, hidden, zoom) {
            match shape {
                MatrixShape::Filled(r, color) => {
                    p.rect_filled(r, 0.0, color);
                }
                MatrixShape::Rect(r, color, w) => {
                    p.rect_stroke(r, 0.0, Stroke::new(w, color), egui::StrokeKind::Inside);
                }
                MatrixShape::Line(pts, color, w) => {
                    if pts.len() >= 2 && Rect::from_points(&pts).expand(w).intersects(visible) {
                        p.add(egui::Shape::line(pts, Stroke::new(w, color)));
                    }
                }
            }
        }
        return;
    }
    // 树形图：竖直主干 + 主干到分支的水平折线 + 分支到子树的折线，全部是直线。
    if style.skeleton.is_tree() {
        for seg in tree_segments(style, theme, origin, layout, hidden, zoom) {
            if seg.points.len() < 2 {
                continue;
            }
            let bound = Rect::from_points(&seg.points).expand(seg.width);
            if !bound.intersects(visible) {
                continue;
            }
            p.add(egui::Shape::line(
                seg.points,
                Stroke::new(seg.width, seg.color),
            ));
        }
        return;
    }
        for (i, n) in layout.metas.iter().enumerate() {
            let Some(parent) = n.parent else { continue };
            if hidden[i] || hidden[parent] {
                continue;
            }
            let a = origin + layout.nodes[parent].center.to_vec2();
            let b = origin + layout.nodes[i].center.to_vec2();
            let pw = layout.nodes[parent].size.x / 2.0;
            let cw = layout.nodes[i].size.x / 2.0;
            // XMind 惯例：连线跟随分支色，彩虹开关优先。
            let color = if style.rainbow {
                rainbow_color(style.rainbow_palette, org_rainbow_index(style.skeleton, n.branch))
            } else {
                style
                    .line
                    .unwrap_or_else(|| style.theme.color(n.branch, mind_palette_color(theme, n.branch)))
            };
            // 统一细线，只在根到一级分支略微加粗。
            let width = if n.depth <= 1 {
                style.line_width * 1.15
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
                // 组织结构图：圆角主干（分组图也用圆角，和左对齐区分）。
                MindSkeleton::OrgRound | MindSkeleton::OrgGroup => {
                    let ph = layout.nodes[parent].size.y / 2.0;
                    let ch = layout.nodes[i].size.y / 2.0;
                    let start = Pos2::new(a.x, a.y + ph);
                    let end = Pos2::new(b.x, b.y - ch);
                    if !Rect::from_two_pos(start, end)
                        .expand(2.0)
                        .intersects(visible)
                    {
                        continue;
                    }
                    let mid = (start.y + end.y) / 2.0;
                    let r = (12.0 * zoom).min((end.x - start.x).abs() * 0.4);
                    let pts = rounded_org_points(start, mid, end, r);
                    for stroke in strokes {
                        p.add(egui::Shape::line(pts.clone(), stroke));
                    }
                }
                // 组织结构图（经典）：每个父节点整体绘制一条加粗横梁 + 细分垂线，
                // 横梁按子分支分段着色，与效果图一致。
                MindSkeleton::OrgDown => {
                    // 同一父节点只在它的第一个未隐藏子节点处绘制一次。
                    if layout.metas[..i]
                        .iter()
                        .enumerate()
                        .any(|(j, m)| m.parent == Some(parent) && !hidden[j])
                    {
                        continue;
                    }
                    let mut kids: Vec<usize> = (0..layout.metas.len())
                        .filter(|&j| layout.metas[j].parent == Some(parent) && !hidden[j])
                        .collect();
                    if kids.is_empty() {
                        continue;
                    }
                    kids.sort_by(|&l, &r| {
                        layout.nodes[l]
                            .center
                            .x
                            .partial_cmp(&layout.nodes[r].center.x)
                            .unwrap_or(std::cmp::Ordering::Equal)
                    });
                    let pr = node_rect(parent);
                    let top = kids
                        .iter()
                        .fold(f32::INFINITY, |m, &k| m.min(node_rect(k).top()));
                    let mut min_x = pr.center().x;
                    let mut max_x = pr.center().x;
                    for &k in &kids {
                        let x = node_rect(k).center().x;
                        min_x = min_x.min(x);
                        max_x = max_x.max(x);
                    }
                    if !Rect::from_min_max(
                        Pos2::new(min_x, pr.bottom()),
                        Pos2::new(max_x, top),
                    )
                    .expand(2.0)
                    .intersects(visible)
                    {
                        continue;
                    }
                    let color_of = |branch: usize| {
                        if style.rainbow {
                            rainbow_color(style.rainbow_palette, org_rainbow_index(style.skeleton, branch))
                        } else {
                            style.line.unwrap_or_else(|| {
                                let canvas = style.canvas_color();
                                mix(canvas, theme.text, 0.26)
                            })
                        }
                    };
                    let bus_w = (style.line_width * 2.2).max(1.8) * zoom;
                    let drop_w = (style.line_width * 0.9).max(0.9) * zoom;
                    let mid = (pr.bottom() + top) / 2.0;
                    let px = pr.center().x;
                    let seg = |a: Pos2, b: Pos2, color: Color32, w: f32| {
                        p.line_segment([a, b], Stroke::new(w, color));
                    };
                    if kids.len() == 1 {
                        let k = kids[0];
                        seg(
                            Pos2::new(px, pr.bottom()),
                            Pos2::new(px, node_rect(k).top()),
                            color_of(layout.metas[k].branch),
                            bus_w,
                        );
                        continue;
                    }
                    seg(
                        Pos2::new(px, pr.bottom()),
                        Pos2::new(px, mid),
                        color_of(layout.metas[parent].branch),
                        bus_w,
                    );
                    let xs: Vec<f32> = kids.iter().map(|&k| node_rect(k).center().x).collect();
                    let r = (10.0 * zoom).min((xs[xs.len() - 1] - xs[0]).abs() * 0.15);
                    for k in 0..xs.len() - 1 {
                        let x0 = if k == 0 { xs[0] + r } else { xs[k] };
                        let x1 = if k + 1 == xs.len() - 1 {
                            xs[k + 1] - r
                        } else {
                            xs[k + 1]
                        };
                        if x1 > x0 {
                            seg(
                                Pos2::new(x0, mid),
                                Pos2::new(x1, mid),
                                color_of(layout.metas[kids[k]].branch),
                                bus_w,
                            );
                        }
                    }
                    // 两端用圆角弯折，横梁自然过渡到最外侧子节点。
                    let last = kids.len() - 1;
                    for (x, color) in [
                        (xs[0], color_of(layout.metas[kids[0]].branch)),
                        (xs[last], color_of(layout.metas[kids[last]].branch)),
                    ] {
                        let dir = if x == xs[0] { 1.0 } else { -1.0 };
                        p.add(egui::epaint::QuadraticBezierShape::from_points_stroke(
                            [
                                Pos2::new(x + dir * r, mid),
                                Pos2::new(x, mid),
                                Pos2::new(x, mid + r),
                            ],
                            false,
                            Color32::TRANSPARENT,
                            Stroke::new(bus_w, color),
                        ));
                    }
                    for (idx, &k) in kids.iter().enumerate() {
                        let kr = node_rect(k);
                        let start = if idx == 0 || idx == last { mid + r } else { mid };
                        if kr.top() > start {
                            seg(
                                Pos2::new(xs[idx], start),
                                Pos2::new(xs[idx], kr.top()),
                                color_of(layout.metas[k].branch),
                                drop_w,
                            );
                        }
                    }
                }
                // 竖直层级图：组织结构 / 树形向下 / 树形表格。
                MindSkeleton::OrgUp
                | MindSkeleton::OrgDouble
                | MindSkeleton::OrgAlign
                | MindSkeleton::TreeDown
                | MindSkeleton::TreeUp
                | MindSkeleton::TreeTableDown => {
                    // 双列组织图不画中心主题到一级分支的连线。
                    if style.skeleton == MindSkeleton::OrgDouble && n.depth == 1 {
                        continue;
                    }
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
                // 时间轴：一级主题沿水平轴线串联；子树从一级主题上下折出。
                MindSkeleton::TimelineDown
                | MindSkeleton::TimelineUp
                | MindSkeleton::TimelineRight
                | MindSkeleton::TimelineLeft
                | MindSkeleton::TimelineCenter => {
                    let ph = layout.nodes[parent].size.y / 2.0;
                    if n.depth == 1 {
                        // 轴线：根 → 一级主题。
                        let start = Pos2::new(a.x + pw, a.y);
                        let end = Pos2::new(b.x - cw, b.y);
                        if !Rect::from_two_pos(start, end)
                            .expand(2.0)
                            .intersects(visible)
                        {
                            continue;
                        }
                        for stroke in strokes {
                            p.line_segment([start, end], stroke);
                        }
                    } else if n.depth == 2 {
                        // 一级主题的上下边缘折到二级主题。
                        let down = b.y > a.y;
                        let start = Pos2::new(a.x, if down { a.y + ph } else { a.y - ph });
                        let end = Pos2::new(b.x - cw, b.y);
                        if !Rect::from_two_pos(start, end)
                            .expand(2.0)
                            .intersects(visible)
                        {
                            continue;
                        }
                        for stroke in strokes {
                            p.line_segment([start, Pos2::new(start.x, end.y)], stroke);
                            p.line_segment([Pos2::new(start.x, end.y), end], stroke);
                        }
                    } else {
                        // 更深层：横向折线。
                        let start = Pos2::new(a.x + pw, a.y);
                        let end = Pos2::new(b.x - cw, b.y);
                        if !Rect::from_two_pos(start, end)
                            .expand(2.0)
                            .intersects(visible)
                        {
                            continue;
                        }
                        let mid = (start.x + end.x) / 2.0;
                        for stroke in strokes {
                            p.line_segment([start, Pos2::new(mid, start.y)], stroke);
                            p.line_segment(
                                [Pos2::new(mid, start.y), Pos2::new(mid, end.y)],
                                stroke,
                            );
                            p.line_segment([Pos2::new(mid, end.y), end], stroke);
                        }
                    }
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
                // 鱼骨图：一级分支是斜向主刺，二级及更深走横向折线。
                MindSkeleton::FishboneRight
                | MindSkeleton::FishboneLeft
                | MindSkeleton::FishboneRib
                | MindSkeleton::FishboneFish
                | MindSkeleton::FishboneFishRib
                | MindSkeleton::FishboneSketch => {
                    let dir = if style.skeleton.fixed_left() { -1.0 } else { 1.0 };
                    if n.depth == 1 {
                        let dy = (b.y - a.y).abs();
                        let anchor = Pos2::new(b.x - dir * dy * 0.55, a.y);
                        let ch = layout.nodes[i].size.y / 2.0;
                        let end = Pos2::new(
                            b.x,
                            if b.y < a.y { b.y + ch } else { b.y - ch },
                        );
                        let bound = Rect::from_two_pos(anchor, end).expand(4.0);
                        if !bound.intersects(visible) {
                            continue;
                        }
                        for stroke in strokes {
                            p.line_segment([anchor, end], stroke);
                        }
                    } else if n.depth == 2 {
                        // 二级主题挂在主刺上：从主刺上的对应高度横向连到节点。
                        let spine_y = layout
                            .metas
                            .iter()
                            .position(|m| m.parent.is_none())
                            .map(|ri| origin.y + layout.nodes[ri].center.y)
                            .unwrap_or(a.y);
                        let dy = (a.y - spine_y).abs();
                        let anchor_x = a.x - dir * dy * 0.55;
                        let denom = a.y - spine_y;
                        let t = if denom.abs() > 0.01 {
                            ((b.y - spine_y) / denom).clamp(0.0, 1.0)
                        } else {
                            0.5
                        };
                        let bone_x = anchor_x + (a.x - anchor_x) * t;
                        let start = Pos2::new(bone_x, b.y);
                        let end = Pos2::new(b.x - dir * cw, b.y);
                        if !Rect::from_two_pos(start, end)
                            .expand(2.0)
                            .intersects(visible)
                        {
                            continue;
                        }
                        for stroke in strokes {
                            p.line_segment([start, end], stroke);
                        }
                    } else {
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
                            p.line_segment(
                                [Pos2::new(mid, start.y), Pos2::new(mid, end.y)],
                                stroke,
                            );
                            p.line_segment([Pos2::new(mid, end.y), end], stroke);
                        }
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
                // 弧形分支：中心到一级子节点用弧线，同高时自然退化成直线。
                MindSkeleton::ArcFan => {
                    let (start_x, end_x) = if n.side >= 0 {
                        (a.x + pw, b.x - cw)
                    } else {
                        (a.x - pw, b.x + cw)
                    };
                    let ph = layout.nodes[parent].size.y / 2.0;
                    let start_y = if n.depth == 1 {
                        spread_start_y(&layout, i, n.side, a.y, ph)
                    } else {
                        a.y
                    };
                    let start = Pos2::new(start_x, start_y);
                    let end = Pos2::new(end_x, b.y);
                    if !Rect::from_two_pos(start, end)
                        .expand(2.0)
                        .intersects(visible)
                    {
                        continue;
                    }
                    let pts = connector_points(MindConnector::Curve, start, end, zoom);
                    let start_w = (width * 3.2).max(2.4);
                    let end_w = (width * 0.9).max(1.1);
                    paint_tapered_line(p, &pts, start_w, end_w, 1.0, color);
                }
                // 逻辑图：按样式里选择的连线类型走线。
                _ => {
                    let (start_x, end_x) = if n.side >= 0 {
                        (a.x + pw, b.x - cw)
                    } else {
                        (a.x - pw, b.x + cw)
                    };
                    let ph = layout.nodes[parent].size.y / 2.0;
                    let start_y = if n.depth == 1 {
                        spread_start_y(&layout, i, n.side, a.y, ph)
                    } else {
                        a.y
                    };
                    let start = Pos2::new(start_x, start_y);
                    let end = Pos2::new(end_x, b.y);
                    let bound = Rect::from_two_pos(start, end).expand(2.0);
                    if !bound.intersects(visible) {
                        continue;
                    }
                    let pts = connector_points(style.connector, start, end, zoom);
                    match style.line_style {
                        MindLineStyle::Dashed => {
                            paint_dash_pattern(
                                p,
                                &pts,
                                false,
                                Stroke::new(width, color),
                                (7.0 * zoom).max(3.0),
                                (4.0 * zoom).max(2.0),
                            );
                        }
                        MindLineStyle::Sketch => {
                            let mut jittered = pts.clone();
                            for (k, q) in jittered.iter_mut().enumerate().skip(1) {
                                q.y += (k as f32 * 1.7).sin() * 0.9 * zoom;
                            }
                            for stroke in strokes {
                                p.add(egui::Shape::line(jittered.clone(), stroke));
                            }
                        }
                        MindLineStyle::Solid => {
                            if matches!(
                                style.connector,
                                MindConnector::Curve | MindConnector::RoundElbow
                            ) && pts.len() > 2
                            {
                                // 曲线分支：根部粗、末端细，配合彩虹色更像手绘导图。
                                let start_w = (width * 3.2).max(2.4);
                                let end_w = (width * 0.9).max(1.1);
                                paint_tapered_line(p, &pts, start_w, end_w, 1.0, color);
                            } else {
                                for stroke in strokes {
                                    p.add(egui::Shape::line(pts.clone(), stroke));
                                }
                            }
                        }
                    }
                }
            }
        }
}
