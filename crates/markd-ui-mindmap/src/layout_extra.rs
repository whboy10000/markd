use crate::prelude::*;
use super::*;


/// 鱼骨图鱼头 / 鱼尾的暖红色；彩虹配色时取配色表第一段。
pub fn fishbone_fish_fill(style: &MindStyle) -> Color32 {
    if style.rainbow {
        rainbow_color(style.rainbow_palette, 0)
    } else {
        Color32::from_rgb(178, 58, 46)
    }
}

/// 鱼骨主刺的金黄色；与鱼头 / 分支拉开层次。
pub fn fishbone_spine_color(style: &MindStyle) -> Color32 {
    if style.rainbow {
        rainbow_color(style.rainbow_palette, 2)
    } else {
        Color32::from_rgb(230, 184, 74)
    }
}

/// 用扇形三角面片填充凹多边形（鱼头嘴部、鱼尾缺口都是凹形）。
pub fn paint_fish_fan(p: &egui::Painter, origin: Pos2, pts: &[Pos2], fill: Color32) {
    if pts.len() < 3 {
        return;
    }
    let mut mesh = egui::Mesh::default();
    let vertex = |pos: Pos2| egui::epaint::Vertex {
        pos,
        uv: egui::epaint::WHITE_UV,
        color: fill,
    };
    mesh.vertices.push(vertex(origin));
    for &pt in pts {
        mesh.vertices.push(vertex(pt));
    }
    let n = pts.len() as u32;
    for i in 0..n {
        mesh.add_triangle(0, 1 + i, 1 + (i + 1) % n);
    }
    p.add(egui::Shape::mesh(mesh));
}

/// 鱼头轮廓（相对头部中心）：左端是带缺口的鱼嘴，右端贴住身体。
pub const FISHBONE_HEAD_REL: [(f32, f32); 11] = [
    (0.55, -0.5),
    (0.10, -0.5),
    (-0.28, -0.42),
    (-0.50, -0.22),
    (-0.58, -0.10),
    (-0.38, 0.0),
    (-0.58, 0.10),
    (-0.50, 0.22),
    (-0.28, 0.42),
    (0.10, 0.5),
    (0.55, 0.5),
];

/// 鱼尾轮廓（相对主刺末端）：左侧连主刺，右侧带 V 形缺口。
pub const FISHBONE_TAIL_REL: [(f32, f32); 5] = [
    (-0.22, -0.6),
    (0.45, -0.45),
    (0.12, 0.0),
    (0.45, 0.45),
    (-0.22, 0.6),
];

/// 鱼骨图专用排布：根在头部，一级分支沿主刺上下交替，子树继续向外伸展。
#[allow(clippy::too_many_arguments)]
pub fn fishbone_positions(
    skeleton: MindSkeleton,
    root: usize,
    children: &[Vec<usize>],
    nodes: &[MindNode],
    sizes: &[egui::Vec2],
    xs: &[f32],
    branch_gap_v: f32,
    child_gap_v: f32,
    keys: &[u64],
    cache: &mut std::collections::HashMap<u64, Arc<SubtreeLayout>>,
    zoom: f32,
) -> Vec<LayoutNode> {
    let mut positions = vec![
        LayoutNode {
            center: Pos2::ZERO,
            size: Vec2::ZERO,
        };
        nodes.len()
    ];
    for (i, size) in sizes.iter().enumerate() {
        positions[i].size = *size;
    }
    if children[root].is_empty() {
        return positions;
    }
    let heights: Vec<f32> = sizes.iter().map(|s| s.y).collect();
    let depths: Vec<usize> = nodes.iter().map(|n| n.depth).collect();
    let dir = if skeleton.fixed_left() { -1.0 } else { 1.0 };
    let root_half = sizes[root].x / 2.0;
    // 默认收得更紧，保证新建鱼骨图时整张图落在画布可视范围内。
    let step = 45.0 * zoom;
    let base_x = root_half + 52.0 * zoom;
    let mut upper_edge = -24.0 * zoom;
    let mut lower_edge = 24.0 * zoom;
    for (k, &child) in children[root].iter().enumerate() {
        let child_x_base = xs.get(1).copied().unwrap_or(0.0) + sizes[child].x / 2.0;
        let sub = layout_subtree(
            child,
            children,
            &heights,
            &depths,
            branch_gap_v,
            child_gap_v,
            keys,
            cache,
        );
        let (mut sub_min, mut sub_max) = sub.contours.iter().fold(
            (0.0_f32, 0.0_f32),
            |(lo, hi), &(a, b)| (lo.min(a), hi.max(b)),
        );
        // 鱼骨主刺只需要包住节点中心附近，不用把整棵子树的轮廓都算进间距。
        sub_min *= 0.15;
        sub_max *= 0.15;
        let gap = child_gap_v.max(8.0 * zoom);
        let upper = k % 2 == 0;
        // 二级及更深的节点向主刺一侧收拢，像参考图那样挂在主刺旁。
        // 收拢后子树范围会变化，先粗排一次，再按收拢后的范围重排，
        // 避免同一侧的相邻主刺互相压住。
        // 收拢量必须限幅：否则 y 越大收拢越多、又推高 y，形成正反馈把鱼骨撑爆。
        let collapse = |y: f32| (-y * 0.4).clamp(-18.0 * zoom, 18.0 * zoom);
        let spread = |y: f32| -> (f32, f32) {
            let shift = collapse(y);
            (
                sub_min.min(sub_min + shift),
                sub_max.max(sub_max + shift),
            )
        };
        let y0 = if upper {
            upper_edge - gap - sub_max
        } else {
            lower_edge + gap - sub_min
        };
        let (lo, hi) = spread(y0);
        let y = if upper {
            let y = upper_edge - gap - hi;
            // 相邻主刺的推进距离限幅，避免子树轮廓把鱼骨越撑越大。
            upper_edge = (y + lo).max(y - 50.0 * zoom);
            y
        } else {
            let y = lower_edge + gap - lo;
            lower_edge = (y + hi).min(y + 50.0 * zoom);
            y
        };
        let x = dir * (base_x + k as f32 * step + y.abs() * 0.10);
        let shift = collapse(y);
        for &(j, rel_y) in &sub.entries {
            let d = nodes[j].depth;
            let dx = (xs.get(d).copied().unwrap_or(0.0) + sizes[j].x / 2.0) - child_x_base;
            let dy = if d >= 2 { shift } else { 0.0 };
            positions[j].center = Pos2::new(x + dir * dx, y + rel_y + dy);
        }
    }
    positions[root].center = Pos2::ZERO;
    positions
}

/// 时间轴专用排布：根与一级主题沿水平轴线依次排列，一级主题的子树上下交替。
#[allow(clippy::too_many_arguments)]
pub fn timeline_positions(
    skeleton: MindSkeleton,
    root: usize,
    children: &[Vec<usize>],
    nodes: &[MindNode],
    sizes: &[egui::Vec2],
    xs: &[f32],
    branch_gap_h: f32,
    child_gap_v: f32,
    keys: &[u64],
    cache: &mut std::collections::HashMap<u64, Arc<SubtreeLayout>>,
    zoom: f32,
) -> Vec<LayoutNode> {
    let mut positions = vec![
        LayoutNode {
            center: Pos2::ZERO,
            size: Vec2::ZERO,
        };
        nodes.len()
    ];
    for (i, size) in sizes.iter().enumerate() {
        positions[i].size = *size;
    }
    if children[root].is_empty() {
        return positions;
    }
    let heights: Vec<f32> = sizes.iter().map(|s| s.y).collect();
    let depths: Vec<usize> = nodes.iter().map(|n| n.depth).collect();
    // 轴线节点之间留出固定步距；圆形样式需要更大的上下留白。
    let axis_gap = (branch_gap_h * 0.75).max(108.0 * zoom);
    let sub_gap = if skeleton.timeline_circle() {
        92.0 * zoom
    } else {
        56.0 * zoom
    };
    let mut cursor = sizes[root].x / 2.0 + axis_gap;
    for (k, &child) in children[root].iter().enumerate() {
        let half = sizes[child].x / 2.0;
        let x = cursor + half;
        positions[child].center = Pos2::new(x, 0.0);
        cursor = x + half + axis_gap;
        let sub = layout_subtree(
            child,
            children,
            &heights,
            &depths,
            child_gap_v,
            child_gap_v,
            keys,
            cache,
        );
        let (sub_min, sub_max) = sub.contours.iter().fold(
            (0.0_f32, 0.0_f32),
            |(lo, hi), &(a, b)| (lo.min(a), hi.max(b)),
        );
        let upper = k % 2 == 0;
        let shift = if upper {
            -sub_gap - sub_max
        } else {
            sub_gap - sub_min
        };
        let child_x_base = xs.get(1).copied().unwrap_or(0.0) + sizes[child].x / 2.0;
        for &(j, rel_y) in &sub.entries {
            if j == child {
                continue;
            }
            let d = nodes[j].depth;
            let dx = (xs.get(d).copied().unwrap_or(0.0) + sizes[j].x / 2.0) - child_x_base;
            positions[j].center = Pos2::new(x + dx, shift + rel_y);
        }
    }
    positions[root].center = Pos2::ZERO;
    positions
}

pub fn vertical_center(ys: &[f32], placed: &[usize], heights: &[f32]) -> Option<f32> {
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

pub fn mark_side(idx: usize, side: i8, children: &[Vec<usize>], sides: &mut [i8]) {
    sides[idx] = side;
    for &c in &children[idx] {
        mark_side(c, side, children, sides);
    }
}

/// 放射 / 网络 / 星形：中心主题居中，第一层均分在圆周上，更深层围绕父节点展开。
pub fn radial_layout(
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
