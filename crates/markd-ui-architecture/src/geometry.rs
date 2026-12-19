//! 纯几何工具：锚点、命中检测、二次贝塞尔控制点与箭头。
//! 这里全部是确定性函数，便于单测；画布只负责把它们画出来。

use crate::{ArchEdge, ArchNode, ArchitectureGraph, EdgeStyle, NodeId};
use egui::{Pos2, Rect, Vec2, emath::TSTransform, pos2, vec2};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnchorSide {
    Left,
    Right,
    Top,
    Bottom,
}

impl AnchorSide {
    pub fn all() -> [Self; 4] {
        [Self::Right, Self::Bottom, Self::Left, Self::Top]
    }
}

/// 世界点是否落在给定节点集合某条锚边附近。
/// 自由箭头从连接点（锚边中点）拖出，起点仍贴着锚边即视为「附着于该节点」，
/// 拖动该节点时整条箭头应跟随平移；用户若把起点拖离锚边则自然不再跟随。
pub fn point_attached_to_nodes(
    graph: &ArchitectureGraph,
    node_ids: &[NodeId],
    point: Vec2,
    tolerance: f32,
) -> bool {
    node_ids.iter().any(|id| {
        graph.node(*id).is_some_and(|n| {
            let r = n.rect();
            AnchorSide::all().iter().any(|side| {
                // 旋转后的锚点（未旋转节点与未旋转版重合）。
                if (anchor_pos(n, *side) - point).length() <= tolerance {
                    return true;
                }
                // 旋转前的外接矩形锚边中点：箭头起点可能在节点被旋转前就贴上了。
                let unrotated = match side {
                    AnchorSide::Left => vec2(r.left(), r.center().y),
                    AnchorSide::Right => vec2(r.right(), r.center().y),
                    AnchorSide::Top => vec2(r.center().x, r.top()),
                    AnchorSide::Bottom => vec2(r.center().x, r.bottom()),
                };
                (unrotated - point).length() <= tolerance
            })
        })
    })
}

/// 节点锚点的世界坐标。菱形/椭圆也用外接矩形四边中点，视觉上仍落在边缘。
pub fn anchor_pos(node: &ArchNode, side: AnchorSide) -> Vec2 {
    let r = node.rect();
    let base = match side {
        AnchorSide::Left => vec2(r.left(), r.center().y),
        AnchorSide::Right => vec2(r.right(), r.center().y),
        AnchorSide::Top => vec2(r.center().x, r.top()),
        AnchorSide::Bottom => vec2(r.center().x, r.bottom()),
    };
    // 旋转节点的锚点随节点一起转：连线连到旋转后的边缘。
    if let Some(rot) = node.style.rotation
        && rot.abs() > 1e-6
    {
        let c = node.center();
        return c + egui::emath::Rot2::from_angle(rot) * (base - c);
    }
    base
}

/// 基础形状的多边形轮廓；矩形/圆角/椭圆/便签/柱形不走这里。
pub fn shape_polygon(shape: crate::NodeShape, rect: Rect) -> Vec<Pos2> {
    let c = rect.center();
    let r = rect.size() * 0.5;
    match shape {
        crate::NodeShape::Diamond => vec![
            pos2(c.x, rect.top()),
            pos2(rect.right(), c.y),
            pos2(c.x, rect.bottom()),
            pos2(rect.left(), c.y),
        ],
        crate::NodeShape::Triangle => vec![
            pos2(c.x, rect.top()),
            pos2(rect.right(), rect.bottom()),
            pos2(rect.left(), rect.bottom()),
        ],
        crate::NodeShape::RightTriangle => vec![
            pos2(rect.left(), rect.top()),
            pos2(rect.right(), rect.top()),
            pos2(rect.left(), rect.bottom()),
        ],
        crate::NodeShape::Pentagon => regular_polygon(c, r, 5, -90.0),
        crate::NodeShape::Hexagon => regular_polygon(c, r, 6, 0.0),
        crate::NodeShape::Octagon => regular_polygon(c, r, 8, 22.5),
        crate::NodeShape::Star => star_polygon(c, r, 5),
        crate::NodeShape::Pyramid => vec![
            pos2(c.x, rect.top()),
            pos2(rect.right(), rect.bottom()),
            pos2(rect.left(), rect.bottom()),
        ],
        crate::NodeShape::HexagonLock => regular_polygon(c, r, 6, 0.0),
        crate::NodeShape::Cloud => vec![
            pos2(rect.left() + r.x * 0.10, c.y + r.y * 0.10),
            pos2(rect.left() + r.x * 0.22, c.y - r.y * 0.48),
            pos2(rect.left() + r.x * 0.62, c.y - r.y * 0.72),
            pos2(rect.left() + r.x * 0.98, c.y - r.y * 0.36),
            pos2(rect.right(), c.y + r.y * 0.24),
            pos2(rect.left() + r.x * 1.55, c.y + r.y * 0.70),
            pos2(rect.left() + r.x * 0.65, c.y + r.y * 0.78),
            pos2(rect.left() + r.x * 0.22, c.y + r.y * 0.70),
        ],
        _ => Vec::new(),
    }
}

/// 金字塔节点的三层色带轮廓。
pub fn pyramid_bands(rect: Rect) -> [Vec<Pos2>; 3] {
    let c = rect.center();
    let apex = pos2(c.x, rect.top());
    let left = rect.left();
    let right = rect.right();
    let y1 = rect.top() + rect.height() / 3.0;
    let y2 = rect.top() + rect.height() * 2.0 / 3.0;
    let s1 = (y1 - rect.top()) / rect.height();
    let s2 = (y2 - rect.top()) / rect.height();
    [
        vec![
            apex,
            pos2(c.x + (right - c.x) * s1, y1),
            pos2(c.x - (c.x - left) * s1, y1),
        ],
        vec![
            pos2(c.x - (c.x - left) * s1, y1),
            pos2(c.x + (right - c.x) * s1, y1),
            pos2(c.x + (right - c.x) * s2, y2),
            pos2(c.x - (c.x - left) * s2, y2),
        ],
        vec![
            pos2(c.x - (c.x - left) * s2, y2),
            pos2(c.x + (right - c.x) * s2, y2),
            pos2(right, rect.bottom()),
            pos2(left, rect.bottom()),
        ],
    ]
}

fn regular_polygon(center: Pos2, radius: Vec2, sides: usize, offset_deg: f32) -> Vec<Pos2> {
    (0..sides)
        .map(|i| {
            let angle = (offset_deg + i as f32 * 360.0 / sides as f32).to_radians();
            pos2(
                center.x + angle.cos() * radius.x,
                center.y + angle.sin() * radius.y,
            )
        })
        .collect()
}

fn star_polygon(center: Pos2, radius: Vec2, points: usize) -> Vec<Pos2> {
    (0..points * 2)
        .map(|i| {
            let angle = (-90.0 + i as f32 * 180.0 / points as f32).to_radians();
            let k = if i % 2 == 0 { 1.0 } else { 0.48 };
            pos2(
                center.x + angle.cos() * radius.x * k,
                center.y + angle.sin() * radius.y * k,
            )
        })
        .collect()
}

/// 射线法判断点是否在多边形内。
pub fn point_in_polygon(point: Pos2, pts: &[Pos2]) -> bool {
    let mut inside = false;
    for i in 0..pts.len() {
        let a = pts[i];
        let b = pts[(i + 1) % pts.len()];
        let intersects = (a.y > point.y) != (b.y > point.y)
            && point.x < (b.x - a.x) * (point.y - a.y) / (b.y - a.y) + a.x;
        if intersects {
            inside = !inside;
        }
    }
    inside
}

/// 在屏幕坐标里找最近锚点。`transform` 是世界 → 屏幕（未加 canvas_min）的变换。
pub fn hit_anchor(
    graph: &ArchitectureGraph,
    screen: Pos2,
    canvas_min: Pos2,
    transform: &TSTransform,
    radius: f32,
) -> Option<(NodeId, AnchorSide)> {
    for (id, node) in graph.nodes() {
        // 纯文本节点不提供连接锚点，点它不会拉出连线。
        if node.shape == crate::NodeShape::Text {
            continue;
        }
        for side in AnchorSide::all() {
            let anchor = anchor_pos(node, side);
            let p = canvas_min + transform.mul_pos(pos2(anchor.x, anchor.y)).to_vec2();
            if p.distance(screen) <= radius {
                return Some((id, side));
            }
        }
    }
    None
}

/// 根据起点锚边生成二次贝塞尔三点。控制点沿起点法线外推，线会先“离开”节点再拐向目标。
pub fn bezier_points(from: Pos2, to: Pos2, side: AnchorSide) -> [Pos2; 3] {
    let span = (to - from).abs();
    let bend = span.x.max(span.y) * 0.35;
    let bend = bend.clamp(26.0, 110.0);
    let control = match side {
        AnchorSide::Left => pos2(from.x - bend, from.y),
        AnchorSide::Right => pos2(from.x + bend, from.y),
        AnchorSide::Top => pos2(from.x, from.y - bend),
        AnchorSide::Bottom => pos2(from.x, from.y + bend),
    };
    [from, control, to]
}

/// 二次贝塞尔末端的箭头三角形；方向取控制点 → 终点的切线。
pub fn arrow_points(tip: Pos2, control: Pos2, size: f32) -> [Pos2; 3] {
    let dir = (tip - control).normalized();
    let base = tip - dir * size;
    let normal = vec2(-dir.y, dir.x) * size * 0.55;
    [tip, base + normal, base - normal]
}

/// 一条边的两侧锚点：横向差大就用左右，否则用上下。绘制与命中检测共用同一口径。
pub fn edge_sides(a: &ArchNode, b: &ArchNode) -> (AnchorSide, AnchorSide) {
    let ac = a.center();
    let bc = b.center();
    if (bc.x - ac.x).abs() >= (bc.y - ac.y).abs() {
        if bc.x >= ac.x {
            (AnchorSide::Right, AnchorSide::Left)
        } else {
            (AnchorSide::Left, AnchorSide::Right)
        }
    } else if bc.y >= ac.y {
        (AnchorSide::Bottom, AnchorSide::Top)
    } else {
        (AnchorSide::Top, AnchorSide::Bottom)
    }
}

/// 边的实际走线：无拐点的贝塞尔是一条曲线，其余样式统一成折线路径。
#[derive(Clone, Debug, PartialEq)]
pub enum EdgeRoute {
    Bezier([Pos2; 3]),
    Polyline(Vec<Pos2>),
}

/// 按边的样式与拐点计算世界坐标路径。
pub fn edge_route(graph: &ArchitectureGraph, edge: &ArchEdge) -> Option<EdgeRoute> {
    let a = graph.node(edge.from)?;
    let b = graph.node(edge.to)?;
    let (side_a, side_b) = edge_sides(a, b);
    let from = anchor_pos(a, side_a);
    let to = anchor_pos(b, side_b);
    let start = pos2(from.x, from.y);
    let end = pos2(to.x, to.y);
    let obstacles = obstacle_rects(graph, edge);

    if edge.avoid_obstacles && !obstacles.is_empty() {
        if edge.style == EdgeStyle::Bezier && edge.waypoints.is_empty() {
            let bezier = EdgeRoute::Bezier(bezier_points(start, end, side_a));
            if !route_hits_obstacle(&sample_bezier(&bezier, 24), &obstacles) {
                return Some(bezier);
            }
            if let Some(detour) = orthogonal_detour(start, end, side_a, side_b, &obstacles) {
                return Some(EdgeRoute::Polyline(detour));
            }
        }

        let mut pts = vec![start];
        let mut prev = start;
        for w in &edge.waypoints {
            let target = pos2(w.x, w.y);
            if edge.style == EdgeStyle::Orthogonal {
                let corner = pos2(target.x, prev.y);
                if (corner - prev).length() > 0.5 {
                    pts.push(corner);
                }
            }
            pts.push(target);
            prev = target;
        }
        if edge.style == EdgeStyle::Orthogonal {
            let corner = pos2(end.x, prev.y);
            if (corner - prev).length() > 0.5 {
                pts.push(corner);
            }
        }
        pts.push(end);
        return Some(avoid_polyline(pts, &obstacles));
    }

    if edge.style == EdgeStyle::Bezier && edge.waypoints.is_empty() {
        return Some(EdgeRoute::Bezier(bezier_points(start, end, side_a)));
    }

    let mut pts = vec![start];
    let mut prev = start;
    for w in &edge.waypoints {
        let target = pos2(w.x, w.y);
        if edge.style == EdgeStyle::Orthogonal {
            let corner = pos2(target.x, prev.y);
            if (corner - prev).length() > 0.5 {
                pts.push(corner);
            }
        }
        pts.push(target);
        prev = target;
    }
    if edge.style == EdgeStyle::Orthogonal {
        let corner = pos2(end.x, prev.y);
        if (corner - prev).length() > 0.5 {
            pts.push(corner);
        }
    }
    pts.push(end);
    Some(EdgeRoute::Polyline(pts))
}

const AVOID_MARGIN: f32 = 14.0;

fn obstacle_rects(graph: &ArchitectureGraph, edge: &ArchEdge) -> Vec<Rect> {
    graph
        .nodes()
        .filter(|(id, _)| *id != edge.from && *id != edge.to)
        .filter(|(id, _)| !graph.is_node_hidden(*id))
        .map(|(_, node)| node.rect().expand(AVOID_MARGIN))
        .collect()
}

fn sample_bezier(route: &EdgeRoute, steps: usize) -> Vec<Pos2> {
    let EdgeRoute::Bezier(pts) = route else {
        return Vec::new();
    };
    (0..=steps)
        .map(|i| quadratic_at(*pts, i as f32 / steps as f32))
        .collect()
}

fn route_hits_obstacle(points: &[Pos2], obstacles: &[Rect]) -> bool {
    points
        .windows(2)
        .any(|w| obstacles.iter().any(|r| segment_hits_rect(w[0], w[1], *r)))
}

fn segment_hits_rect(a: Pos2, b: Pos2, r: Rect) -> bool {
    let dx = b.x - a.x;
    let dy = b.y - a.y;
    let mut t0 = 0.0_f32;
    let mut t1 = 1.0_f32;
    for (p, q) in [
        (-dx, a.x - r.left()),
        (dx, r.right() - a.x),
        (-dy, a.y - r.top()),
        (dy, r.bottom() - a.y),
    ] {
        if p.abs() < 1e-6 {
            if q < 0.0 {
                return false;
            }
        } else {
            let t = q / p;
            if p < 0.0 {
                t0 = t0.max(t);
            } else {
                t1 = t1.min(t);
            }
            if t0 > t1 {
                return false;
            }
        }
    }
    t0 <= t1
}

fn side_normal(side: AnchorSide) -> Vec2 {
    match side {
        AnchorSide::Left => vec2(-1.0, 0.0),
        AnchorSide::Right => vec2(1.0, 0.0),
        AnchorSide::Top => vec2(0.0, -1.0),
        AnchorSide::Bottom => vec2(0.0, 1.0),
    }
}

fn sides_for_segment(a: Pos2, b: Pos2) -> (AnchorSide, AnchorSide) {
    if (b.x - a.x).abs() >= (b.y - a.y).abs() {
        if b.x >= a.x {
            (AnchorSide::Right, AnchorSide::Left)
        } else {
            (AnchorSide::Left, AnchorSide::Right)
        }
    } else if b.y >= a.y {
        (AnchorSide::Bottom, AnchorSide::Top)
    } else {
        (AnchorSide::Top, AnchorSide::Bottom)
    }
}

fn orthogonal_detour(
    start: Pos2,
    end: Pos2,
    side_a: AnchorSide,
    side_b: AnchorSide,
    obstacles: &[Rect],
) -> Option<Vec<Pos2>> {
    let exit = start + side_normal(side_a) * 26.0;
    let entry = end + side_normal(side_b) * 26.0;
    let mut xs = vec![exit.x, entry.x];
    let mut ys = vec![exit.y, entry.y];
    for r in obstacles {
        // 走廊线外推 2px，避免压在障碍边界上被判成相交。
        xs.extend([r.left() - 2.0, r.right() + 2.0, r.center().x]);
        ys.extend([r.top() - 2.0, r.bottom() + 2.0, r.center().y]);
    }
    xs.sort_by(|a, b| a.total_cmp(b));
    ys.sort_by(|a, b| a.total_cmp(b));
    xs.dedup_by(|a, b| (*a - *b).abs() < 1.0);
    ys.dedup_by(|a, b| (*a - *b).abs() < 1.0);
    if xs.len() > 16 || ys.len() > 16 || xs.len() < 2 || ys.len() < 2 {
        return None;
    }
    let path = grid_path(&xs, &ys, exit, entry, obstacles)?;
    let mut out = vec![start];
    out.extend(path);
    out.push(end);
    Some(simplify_route(out))
}

fn grid_path(
    xs: &[f32],
    ys: &[f32],
    exit: Pos2,
    entry: Pos2,
    obstacles: &[Rect],
) -> Option<Vec<Pos2>> {
    let ix = |p: Pos2| -> Option<usize> { xs.iter().position(|x| (*x - p.x).abs() < 1.0) };
    let iy = |p: Pos2| -> Option<usize> { ys.iter().position(|y| (*y - p.y).abs() < 1.0) };
    let start = (ix(exit)?, iy(exit)?);
    let goal = (ix(entry)?, iy(entry)?);
    let index = |x: usize, y: usize| y * xs.len() + x;
    let total = xs.len() * ys.len();
    let mut dist = vec![f32::INFINITY; total];
    let mut prev = vec![None; total];
    let mut open = vec![(0.0, index(start.0, start.1))];
    dist[index(start.0, start.1)] = 0.0;
    while let Some(best) = open.iter().enumerate().min_by(|a, b| {
        a.1.0
            .partial_cmp(&b.1.0)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.1.1.cmp(&b.1.1))
    }) {
        let (open_idx, (_, cur)) = (best.0, (best.1.0, best.1.1));
        open.remove(open_idx);
        let cost = dist[cur];
        if cur == index(goal.0, goal.1) {
            let mut path = Vec::new();
            let mut at = cur;
            loop {
                path.push(pos2(xs[at % xs.len()], ys[at / xs.len()]));
                let Some(p) = prev[at] else { break };
                at = p;
            }
            path.reverse();
            return Some(path);
        }
        let x = cur % xs.len();
        let y = cur / xs.len();
        for (nx, ny) in [
            (x + 1, y),
            (x.saturating_sub(1), y),
            (x, y + 1),
            (x, y.saturating_sub(1)),
        ] {
            if nx >= xs.len() || ny >= ys.len() {
                continue;
            }
            let a = pos2(xs[x], ys[y]);
            let b = pos2(xs[nx], ys[ny]);
            if (b - a).length() < 0.5 || obstacles.iter().any(|r| segment_hits_rect(a, b, *r)) {
                continue;
            }
            let next = index(nx, ny);
            let step = (b - a).length();
            let heuristic = (xs[nx] - entry.x).abs() + (ys[ny] - entry.y).abs();
            let new_cost = cost + step;
            if new_cost + 1e-3 < dist[next] {
                dist[next] = new_cost;
                prev[next] = Some(cur);
                open.push((new_cost + heuristic, next));
            }
        }
    }
    None
}

fn avoid_polyline(points: Vec<Pos2>, obstacles: &[Rect]) -> EdgeRoute {
    if !route_hits_obstacle(&points, obstacles) {
        return EdgeRoute::Polyline(points);
    }
    let mut out = Vec::new();
    for segment in points.windows(2) {
        let a = segment[0];
        let b = segment[1];
        if out.is_empty() {
            out.push(a);
        }
        if !obstacles.iter().any(|r| segment_hits_rect(a, b, *r)) {
            out.push(b);
            continue;
        }
        let (side_a, side_b) = sides_for_segment(a, b);
        if let Some(detour) = orthogonal_detour(a, b, side_a, side_b, obstacles) {
            out.extend(detour.into_iter().skip(1));
        } else {
            out.push(b);
        }
    }
    EdgeRoute::Polyline(simplify_route(out))
}

fn simplify_route(points: Vec<Pos2>) -> Vec<Pos2> {
    let mut out: Vec<Pos2> = Vec::new();
    for p in points {
        if let Some(last) = out.last() {
            if (*last - p).length() < 0.5 {
                continue;
            }
        }
        out.push(p);
    }
    let mut compact = Vec::new();
    for (i, p) in out.iter().enumerate() {
        if i == 0 || i + 1 == out.len() {
            compact.push(*p);
            continue;
        }
        let a = out[i - 1];
        let c = out[i + 1];
        let cross = (p.x - a.x) * (c.y - p.y) - (p.y - a.y) * (c.x - p.x);
        if cross.abs() > 1e-3 {
            compact.push(*p);
        }
    }
    compact
}

/// 标签放在线条中点：贝塞尔取 t=0.5，折线按累计长度取中点。
pub fn route_midpoint(route: &EdgeRoute) -> Pos2 {
    match route {
        EdgeRoute::Bezier(pts) => quadratic_at(*pts, 0.5),
        EdgeRoute::Polyline(pts) => {
            if pts.len() < 2 {
                return pts.first().copied().unwrap_or_default();
            }
            let total: f32 = pts.windows(2).map(|w| w[0].distance(w[1])).sum();
            let mut walked = 0.0;
            for w in pts.windows(2) {
                let len = w[0].distance(w[1]);
                if walked + len >= total * 0.5 {
                    let t = ((total * 0.5 - walked) / len.max(1e-6)).clamp(0.0, 1.0);
                    return w[0].lerp(w[1], t);
                }
                walked += len;
            }
            *pts.last().unwrap()
        }
    }
}

/// 选中边的「折叠手柄」位置：无拐点时取路径中点，有拐点时取第一个拐点。
/// 拖动它会把边折成直角折线（见 `fold_waypoints`）。
pub fn edge_fold_handle(graph: &ArchitectureGraph, edge: &ArchEdge) -> Option<Pos2> {
    if let Some(w) = edge.waypoints.first() {
        return Some(pos2(w.x, w.y));
    }
    edge_route(graph, edge).map(|r| route_midpoint(&r))
}

/// 按折叠手柄的拖动位置生成直角折线的两个拐点。
/// 走向与 `edge_sides` 一致：横向为主用竖直折线（x 固定），竖向为主用水平折线（y 固定）。
/// 这样 start→w1→w2→end 连起来就是标准直角折线，且能继续被 waypoint 拖动微调。
pub fn fold_waypoints(start: Pos2, end: Pos2, handle: Vec2) -> Vec<Vec2> {
    let horizontal = (end.x - start.x).abs() >= (end.y - start.y).abs();
    if horizontal {
        let x = handle.x.clamp(start.x.min(end.x), start.x.max(end.x));
        vec![vec2(x, start.y), vec2(x, end.y)]
    } else {
        let y = handle.y.clamp(start.y.min(end.y), start.y.max(end.y));
        vec![vec2(start.x, y), vec2(end.x, y)]
    }
}

/// 起点/终点的单位切向，用来画双向箭头。
pub fn route_tangents(route: &EdgeRoute) -> (Vec2, Vec2) {
    match route {
        EdgeRoute::Bezier(pts) => (
            (pts[1] - pts[0]).normalized(),
            (pts[2] - pts[1]).normalized(),
        ),
        EdgeRoute::Polyline(pts) => {
            if pts.len() < 2 {
                return (vec2(1.0, 0.0), vec2(-1.0, 0.0));
            }
            let start = (pts[1] - pts[0]).normalized();
            let end = (pts[pts.len() - 1] - pts[pts.len() - 2]).normalized();
            (start, end)
        }
    }
}

fn map_screen(route: &EdgeRoute, canvas_min: Pos2, transform: &TSTransform) -> EdgeRoute {
    let map = |p: Pos2| canvas_min + transform.mul_pos(p).to_vec2();
    match route {
        EdgeRoute::Bezier(pts) => EdgeRoute::Bezier([map(pts[0]), map(pts[1]), map(pts[2])]),
        EdgeRoute::Polyline(pts) => EdgeRoute::Polyline(pts.iter().map(|p| map(*p)).collect()),
    }
}

/// 屏幕坐标下的边命中：贝塞尔按 24 段采样，折线直接逐段算距离。
pub fn hit_edge(
    graph: &ArchitectureGraph,
    screen: Pos2,
    canvas_min: Pos2,
    transform: &TSTransform,
    radius: f32,
) -> Option<ArchEdge> {
    for edge in graph.edges() {
        let route = edge_route(graph, edge)?;
        let route = map_screen(&route, canvas_min, transform);
        let hit = match &route {
            EdgeRoute::Bezier(pts) => {
                let mut prev = pts[0];
                let mut found = false;
                for i in 1..=24 {
                    let p = quadratic_at(*pts, i as f32 / 24.0);
                    if distance_to_segment(screen, prev, p) <= radius {
                        found = true;
                        break;
                    }
                    prev = p;
                }
                found
            }
            EdgeRoute::Polyline(pts) => pts
                .windows(2)
                .any(|w| distance_to_segment(screen, w[0], w[1]) <= radius),
        };
        if hit {
            return Some(edge.clone());
        }
    }
    None
}

/// 找选中的拐点手柄，返回 (边下标, 拐点下标)。
pub fn hit_waypoint(
    graph: &ArchitectureGraph,
    screen: Pos2,
    canvas_min: Pos2,
    transform: &TSTransform,
    radius: f32,
) -> Option<(usize, usize)> {
    for (edge_idx, edge) in graph.edges().iter().enumerate() {
        for (i, w) in edge.waypoints.iter().enumerate() {
            let p = canvas_min + transform.mul_pos(pos2(w.x, w.y)).to_vec2();
            if p.distance(screen) <= radius {
                return Some((edge_idx, i));
            }
        }
    }
    None
}

fn quadratic_at(pts: [Pos2; 3], t: f32) -> Pos2 {
    let u = 1.0 - t;
    pos2(
        u * u * pts[0].x + 2.0 * u * t * pts[1].x + t * t * pts[2].x,
        u * u * pts[0].y + 2.0 * u * t * pts[1].y + t * t * pts[2].y,
    )
}

fn distance_to_segment(p: Pos2, a: Pos2, b: Pos2) -> f32 {
    let ab = b - a;
    let len2 = ab.length_sq();
    if len2 <= 1e-6 {
        return p.distance(a);
    }
    let t = ((p - a).dot(ab) / len2).clamp(0.0, 1.0);
    p.distance(a + ab * t)
}

/// 拖动时的对齐参考线：vertical=true 表示 X 对齐（竖线），否则是 Y 对齐（横线）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AlignGuide {
    pub vertical: bool,
    pub value: f32,
    pub from: f32,
    pub to: f32,
}

#[derive(Clone, Copy)]
struct SnapX {
    delta: f32,
    value: f32,
    span: (f32, f32),
}

#[derive(Clone, Copy)]
struct SnapY {
    delta: f32,
    value: f32,
    span: (f32, f32),
}

/// 节点拖动智能吸附：同时找 X 轴（左/中/右）和 Y 轴（上/中/下）最接近的一条对齐线。
/// `threshold` 是世界坐标容差，调用方用「8 屏幕像素 / zoom」换算。
pub fn snap_node_position(
    graph: &ArchitectureGraph,
    moving: NodeId,
    desired: Vec2,
    threshold: f32,
) -> (Vec2, Vec<AlignGuide>) {
    let Some(node) = graph.node(moving) else {
        return (desired, Vec::new());
    };
    if threshold <= 0.0 {
        return (desired, Vec::new());
    }
    let moving_rect = Rect::from_min_size(pos2(desired.x, desired.y), node.size);
    let mut best_x: Option<SnapX> = None;
    let mut best_y: Option<SnapY> = None;

    for (id, other) in graph.nodes() {
        if id == moving {
            continue;
        }
        let r = other.rect();
        for value in [
            moving_rect.left(),
            moving_rect.center().x,
            moving_rect.right(),
        ] {
            for target in [r.left(), r.center().x, r.right()] {
                let delta = target - value;
                if delta.abs() <= threshold && best_x.is_none_or(|b| delta.abs() < b.delta.abs()) {
                    best_x = Some(SnapX {
                        delta,
                        value: target,
                        span: (
                            moving_rect.top().min(r.top()) - 16.0,
                            moving_rect.bottom().max(r.bottom()) + 16.0,
                        ),
                    });
                }
            }
        }
        for value in [
            moving_rect.top(),
            moving_rect.center().y,
            moving_rect.bottom(),
        ] {
            for target in [r.top(), r.center().y, r.bottom()] {
                let delta = target - value;
                if delta.abs() <= threshold && best_y.is_none_or(|b| delta.abs() < b.delta.abs()) {
                    best_y = Some(SnapY {
                        delta,
                        value: target,
                        span: (
                            moving_rect.left().min(r.left()) - 16.0,
                            moving_rect.right().max(r.right()) + 16.0,
                        ),
                    });
                }
            }
        }
    }

    let mut out = desired;
    let mut guides = Vec::new();
    if let Some(sx) = best_x {
        out.x += sx.delta;
        guides.push(AlignGuide {
            vertical: true,
            value: sx.value,
            from: sx.span.0,
            to: sx.span.1,
        });
    }
    if let Some(sy) = best_y {
        out.y += sy.delta;
        guides.push(AlignGuide {
            vertical: false,
            value: sy.value,
            from: sy.span.0,
            to: sy.span.1,
        });
    }
    (out, guides)
}
