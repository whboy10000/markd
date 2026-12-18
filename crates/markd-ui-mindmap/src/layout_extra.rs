use super::*;
use crate::prelude::*;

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

/// 手绘笔刷框：矩形轮廓加确定性抖动，画布与 SVG 共用同一份点集。
/// 种子只由节点中心决定，同一节点每帧形状稳定。
pub fn tree_brush_rect(r: Rect) -> Vec<Pos2> {
    let jitter = |k: usize, seed: f32| -> f32 {
        let v = (seed + k as f32 * 12.9898).sin() * 43758.5453;
        (v - v.floor() - 0.5) * 2.0
    };
    let seed = r.center().x * 0.07 + r.center().y * 0.11;
    let amp = (r.height() * 0.06).min(3.0);
    let steps = 8;
    let mut pts = Vec::with_capacity(steps * 4);
    for side in 0..4 {
        for k in 0..steps {
            let t = k as f32 / steps as f32;
            let pt = match side {
                0 => Pos2::new(r.left() + r.width() * t, r.top() + jitter(k, seed) * amp),
                1 => Pos2::new(
                    r.right() + jitter(k, seed + 7.0) * amp,
                    r.top() + r.height() * t,
                ),
                2 => Pos2::new(
                    r.right() - r.width() * t,
                    r.bottom() + jitter(k, seed + 13.0) * amp,
                ),
                _ => Pos2::new(
                    r.left() + jitter(k, seed + 19.0) * amp,
                    r.bottom() - r.height() * t,
                ),
            };
            pts.push(pt);
        }
    }
    pts
}

/// 树形表格的手绘格子边框：抖动幅度更小且整体内收，避免锯齿伸出格子外
/// 看起来像文字溢出。画布与 SVG 共用同一份点集。
pub fn tree_table_brush_rect(r: Rect) -> Vec<Pos2> {
    let jitter = |k: usize, seed: f32| -> f32 {
        let v = (seed + k as f32 * 12.9898).sin() * 43758.5453;
        (v - v.floor() - 0.5) * 2.0
    };
    let seed = r.center().x * 0.07 + r.center().y * 0.11;
    let amp = (r.height() * 0.02).min(1.2);
    let inset = amp + 0.5;
    let inner = r.shrink(inset);
    let steps = 8;
    let mut pts = Vec::with_capacity(steps * 4);
    for side in 0..4 {
        for k in 0..steps {
            let t = k as f32 / steps as f32;
            let pt = match side {
                0 => Pos2::new(
                    inner.left() + inner.width() * t,
                    inner.top() + jitter(k, seed) * amp,
                ),
                1 => Pos2::new(
                    inner.right() + jitter(k, seed + 7.0) * amp,
                    inner.top() + inner.height() * t,
                ),
                2 => Pos2::new(
                    inner.right() - inner.width() * t,
                    inner.bottom() + jitter(k, seed + 13.0) * amp,
                ),
                _ => Pos2::new(
                    inner.left() + jitter(k, seed + 19.0) * amp,
                    inner.bottom() - inner.height() * t,
                ),
            };
            pts.push(pt);
        }
    }
    pts
}

/// 树形图一级分支的挂法：交替左右、全部靠左、全部靠右。
/// 参考 MindMaster 的六种树形骨架：前两种交替，第三/五/四种按图固定一侧。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TreeSideMode {
    /// 第一个分支在右，随后左右交替。
    AlternateRight,
    /// 所有一级分支都挂在主干左侧。
    Left,
    /// 所有一级分支都挂在主干右侧。
    Right,
}

impl MindSkeleton {
    /// 树形骨架的一级分支挂法。
    pub fn tree_side_mode(self) -> TreeSideMode {
        match self {
            Self::TreeDown => TreeSideMode::Left,
            Self::TreeUp | Self::TreeBoth => TreeSideMode::Right,
            _ => TreeSideMode::AlternateRight,
        }
    }

    /// 是否属于共享同一套「竖直主干 + 挂两侧分支」布局的树形家族。
    pub fn is_tree(self) -> bool {
        matches!(
            self,
            Self::TreeRight
                | Self::TreeLeft
                | Self::TreeDown
                | Self::TreeUp
                | Self::TreeBoth
                | Self::TreeFan
        )
    }

    /// 是否属于无缝矩形切割的树形表格家族。
    pub fn is_tree_table(self) -> bool {
        matches!(
            self,
            Self::TreeTableDown | Self::TreeTableRight | Self::TreeTableSketch
        )
    }

    /// 树形表格的中心主题占顶部整行（向下 / 手绘）还是左侧整列（向右）。
    pub fn tree_table_top(self) -> bool {
        matches!(self, Self::TreeTableDown | Self::TreeTableSketch)
    }

    /// 树形表格是否用黑板手绘笔触样式。
    pub fn tree_table_sketch(self) -> bool {
        matches!(self, Self::TreeTableSketch)
    }
}

/// 树形图专用排布：中心在顶部，竖直主干向下，一级分支沿主干依次挂左 / 右，
/// 每个一级分支的子树在其外侧沿竖直方向排开。六种树形骨架共享这套布局，
/// 只通过 `tree_side_mode` 区分分支挂法。
#[allow(clippy::too_many_arguments)]
pub fn tree_positions(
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
        positions[root].center = Pos2::ZERO;
        return positions;
    }
    let heights: Vec<f32> = sizes.iter().map(|s| s.y).collect();
    let depths: Vec<usize> = nodes.iter().map(|n| n.depth).collect();
    let mode = skeleton.tree_side_mode();
    let root_half = sizes[root].x / 2.0;
    // 主干紧贴中心下缘，分支横向离开主干一小段，留出折线的水平段。
    // 整体间距按「紧凑树形」收紧：参考图里分支与子节点都贴得比较近。
    let trunk_x = root_half * 0.58;
    let branch_gap_x = (18.0 * zoom).max(10.0);
    let step = (branch_gap_v * 0.42).max(16.0 * zoom);
    // 子节点的垂直步长要大于节点自身高度，否则分支与第一个子节点会重叠。
    let child_step = child_gap_v.max(8.0 * zoom);
    let row_pitch = |h: f32| h + child_step + 4.0 * zoom;
    // 子树横向层级差也收紧，否则孙子节点会被 branch_gap_h 拉得很远。
    let child_depth_x = |d: usize| -> f32 {
        (xs.get(d).copied().unwrap_or(0.0) - xs.get(1).copied().unwrap_or(0.0)).max(0.0) * 0.55
    };
    let alternating = mode == TreeSideMode::AlternateRight;
    // 一级分支沿主干自上而下按全局顺序排列：第一个离中心一段距离，
    // 之后每个的 y 都大于上一个，左右只决定分支挂在主干哪一侧。
    let mut next_y = sizes[root].y / 2.0 + step * 0.85;
    for (k, &child) in children[root].iter().enumerate() {
        let side = match mode {
            TreeSideMode::Left => -1_i8,
            TreeSideMode::Right => 1,
            TreeSideMode::AlternateRight => {
                if k % 2 == 0 {
                    1
                } else {
                    -1
                }
            }
        };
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
        let (sub_min, sub_max) = sub
            .contours
            .iter()
            .fold((0.0_f32, 0.0_f32), |(lo, hi), &(a, b)| {
                (lo.min(a), hi.max(b))
            });
        // 交替左右时两侧子树错开，无需按整棵子树高度完整避让；
        // 全部挂同一侧时才用完整 span，避免相邻分支的子树叠在一起。
        let span = sub_max - sub_min;
        let avoid = if alternating { 0.42 } else { 1.0 };
        let y = next_y + sizes[child].y / 2.0;
        next_y = y + sizes[child].y / 2.0 + span.max(sizes[child].y) * avoid + step * 0.25;
        let branch_x = trunk_x + side as f32 * (branch_gap_x + sizes[child].x / 2.0);
        // 分支节点本身也要显式落位：它不在 sub.entries 的「孩子」循环里。
        positions[child].center = Pos2::new(branch_x, y);
        // 参考图的子树：一级分支的孩子全部在分支下方自上而下排列，
        // 更深一层继续向外错开。用 entries 的遍历顺序（先序）逐层推进 y，
        // 不再用 layout_subtree 的居中相对 y（那个会把孩子放到分支上方）。
        let mut descend_y = y + row_pitch(sizes[child].y);
        let mut level_bottom = descend_y;
        let mut last_depth = 2_usize;
        for &(j, _) in &sub.entries {
            if nodes[j].depth == 1 {
                continue;
            }
            let d = nodes[j].depth;
            if d > last_depth {
                // 进入更深一层：从上一层下缘继续往下。
                descend_y = level_bottom + row_pitch(sizes[j].y);
                level_bottom = descend_y;
                last_depth = d;
            }
            let dx = side as f32 * (child_depth_x(d) + sizes[j].x / 2.0);
            positions[j].center = Pos2::new(branch_x + dx, descend_y);
            descend_y += row_pitch(sizes[j].y);
            level_bottom = level_bottom.max(descend_y);
        }
        next_y = next_y.max(level_bottom + step * 0.15);
    }
    positions[root].center = Pos2::ZERO;
    positions
}

/// 树形表格专用排布：所有节点拼成一张无缝矩形表格。
/// 中心主题占顶部整行（向下/手绘）或左侧整列（向右），
/// 一级分支纵向均分剩余区域，带子节点的分支再横向切出子列。
#[allow(clippy::too_many_arguments)]
pub fn tree_table_cells(
    skeleton: MindSkeleton,
    root: usize,
    children: &[Vec<usize>],
    nodes: &[MindNode],
    zoom: f32,
) -> Vec<LayoutNode> {
    let mut positions = vec![
        LayoutNode {
            center: Pos2::ZERO,
            size: Vec2::ZERO,
        };
        nodes.len()
    ];
    // 表格总尺寸：按一级分支数量撑开，保持参考图的竖长 / 横宽比例。
    let branches: Vec<usize> = children[root].clone();
    let row_h = (86.0 * zoom).max(60.0);
    let col_w = (250.0 * zoom).max(170.0);
    let (total_w, total_h) = if skeleton.tree_table_top() {
        (col_w, row_h * (branches.len().max(1) + 1) as f32)
    } else {
        (col_w * 2.0, row_h * branches.len().max(1) as f32)
    };
    let assign = |i: usize, rect: Rect, positions: &mut Vec<LayoutNode>| {
        positions[i].center = rect.center();
        positions[i].size = rect.size();
    };
    // 根节点：顶部整行 / 左侧整列。
    let root_rect = if skeleton.tree_table_top() {
        Rect::from_min_size(Pos2::ZERO, Vec2::new(total_w, row_h))
    } else {
        Rect::from_min_size(Pos2::ZERO, Vec2::new(col_w, total_h))
    };
    assign(root, root_rect, &mut positions);
    // 一级分支纵向均分剩余区域。
    let body = if skeleton.tree_table_top() {
        Rect::from_min_size(Pos2::new(0.0, row_h), Vec2::new(total_w, total_h - row_h))
    } else {
        Rect::from_min_size(Pos2::new(col_w, 0.0), Vec2::new(total_w - col_w, total_h))
    };
    let n = branches.len().max(1);
    for (k, &b) in branches.iter().enumerate() {
        let y0 = body.min.y + body.height() * k as f32 / n as f32;
        let y1 = body.min.y + body.height() * (k + 1) as f32 / n as f32;
        let kids: Vec<usize> = children[b].clone();
        let rect = if kids.is_empty() {
            Rect::from_min_max(Pos2::new(body.min.x, y0), Pos2::new(body.max.x, y1))
        } else {
            // 带子节点：左侧 2/3 留给分支，右侧 1/3 纵向均分子节点。
            let split = body.min.x + body.width() * 0.62;
            let m = kids.len().max(1);
            for (j, &c) in kids.iter().enumerate() {
                let cy0 = y0 + (y1 - y0) * j as f32 / m as f32;
                let cy1 = y0 + (y1 - y0) * (j + 1) as f32 / m as f32;
                assign(
                    c,
                    Rect::from_min_max(Pos2::new(split, cy0), Pos2::new(body.max.x, cy1)),
                    &mut positions,
                );
            }
            Rect::from_min_max(Pos2::new(body.min.x, y0), Pos2::new(split, y1))
        };
        assign(b, rect, &mut positions);
        // 更深层的节点递归放在各自父格内（沿用同样的横向切分）。
        for &c in &kids {
            if children[c].is_empty() {
                continue;
            }
            let cr = Rect::from_center_size(positions[c].center, positions[c].size);
            let grand: Vec<usize> = children[c].clone();
            let gm = grand.len().max(1);
            let gsplit = cr.min.x + cr.width() * 0.5;
            for (g, &d) in grand.iter().enumerate() {
                let gy0 = cr.min.y + cr.height() * g as f32 / gm as f32;
                let gy1 = cr.min.y + cr.height() * (g + 1) as f32 / gm as f32;
                assign(
                    d,
                    Rect::from_min_max(Pos2::new(gsplit, gy0), Pos2::new(cr.max.x, gy1)),
                    &mut positions,
                );
            }
            positions[c].size.x = gsplit - cr.min.x;
            positions[c].center.x = (cr.min.x + gsplit) / 2.0;
        }
    }
    let _ = nodes;
    positions
}

/// 树形表格的格子比普通节点窄，细分主题字号适当收缩，避免文字溢出格子。
pub fn tree_table_font_scale(style: &MindStyle, depth: usize) -> f32 {
    let base = node_font_scale(depth);
    if style.skeleton.is_tree_table() {
        if depth >= 2 { base * 0.58 } else { base * 0.92 }
    } else {
        base
    }
}

/// 圆形图专用的 10 色高饱和配色，按顺时针顺序取色。
pub const CIRCLE_PALETTE: [[u8; 3]; 10] = [
    [0, 183, 56],   // 绿
    [23, 78, 255],  // 蓝
    [193, 0, 255],  // 紫
    [255, 82, 11],  // 橙红
    [108, 182, 42], // 草绿
    [0, 186, 255],  // 青
    [118, 0, 240],  // 深紫
    [255, 0, 159],  // 粉
    [255, 0, 33],   // 红
    [252, 172, 0],  // 橙黄
];

/// 圆形图节点颜色：中心为白/灰，分支按 CIRCLE_PALETTE 循环取色。
pub fn circle_color(style: &MindStyle, branch: usize) -> Color32 {
    let _ = style;
    let [r, g, b] = CIRCLE_PALETTE[branch.saturating_sub(1) % CIRCLE_PALETTE.len()];
    Color32::from_rgb(r, g, b)
}

/// 圆形图专用排布：三种样式各有独立几何。
/// - 扇形放射：中心在原点，分支均布在环上（节点框退化为扇区中心的小框）。
/// - 圆形：外圆内 3-4-3 蜂窝排列，无中心节点位置。
/// - 气泡：中心在原点，分支环形均布，节点框即气泡圆的外接矩形。
pub fn circle_positions(
    skeleton: MindSkeleton,
    root: usize,
    children: &[Vec<usize>],
    nodes: &[MindNode],
    zoom: f32,
) -> Vec<LayoutNode> {
    let mut positions = vec![
        LayoutNode {
            center: Pos2::ZERO,
            size: Vec2::ZERO
        };
        nodes.len()
    ];
    let Some(kind) = skeleton.circle_style() else {
        return positions;
    };
    let branches: Vec<usize> = children[root].clone();
    let n = branches.len().max(1);
    match kind {
        CircleStyle::Fan => {
            // 扇形放射：外半径由分支数决定，保证扇区不会太窄。
            let outer = (200.0 * zoom).max(120.0);
            positions[root].center = Pos2::ZERO;
            positions[root].size = Vec2::splat(outer * 1.05);
            for (k, &b) in branches.iter().enumerate() {
                let a = -std::f32::consts::FRAC_PI_2 + std::f32::consts::TAU * k as f32 / n as f32;
                let rad = outer * 0.72;
                positions[b].center = Pos2::new(a.cos() * rad, a.sin() * rad);
                // 扇区文字框：贴合环中点，尺寸随分支数收窄。
                let w = (outer * 0.34).min(64.0 * zoom).max(20.0);
                let h = (outer * 0.20).min(40.0 * zoom).max(16.0);
                positions[b].size = Vec2::new(w, h);
            }
        }
        CircleStyle::Circle => {
            // 圆形：3-4-3 蜂窝排列（10 个），外圆包住全部。
            let r = (54.0 * zoom).max(34.0);
            let step_x = r * 1.82;
            let step_y = r * 1.62;
            let rows = [3usize, 4, 3];
            let mut k = 0;
            for (ri, &cnt) in rows.iter().enumerate() {
                let y = (ri as f32 - 1.0) * step_y;
                for ci in 0..cnt {
                    let x = (ci as f32 - (cnt - 1) as f32 * 0.5) * step_x;
                    if let Some(&b) = branches.get(k) {
                        positions[b].center = Pos2::new(x, y);
                        positions[b].size = Vec2::splat(r * 2.0);
                        k += 1;
                    }
                }
            }
            // 中心节点也当普通圆放在最后（若分支超 10 个），默认隐藏在原点下方。
            positions[root].center = Pos2::ZERO;
            positions[root].size = Vec2::splat(r * 2.0);
        }
        CircleStyle::Bubble => {
            // 气泡：中心白圆 + 环形气泡，气泡半径随分支数调整避免重叠。
            let bubble_r = (66.0 * zoom).max(40.0);
            let ring = bubble_r * 2.15;
            let center_r = ring * 0.42;
            positions[root].center = Pos2::ZERO;
            positions[root].size = Vec2::splat(center_r * 2.0);
            for (k, &b) in branches.iter().enumerate() {
                let a = -std::f32::consts::FRAC_PI_2 + std::f32::consts::TAU * k as f32 / n as f32;
                positions[b].center = Pos2::new(a.cos() * ring, a.sin() * ring);
                positions[b].size = Vec2::splat(bubble_r * 2.0);
            }
        }
    }
    // 更深层的节点贴在父节点附近，避免重叠到画布外。
    for (i, node) in nodes.iter().enumerate() {
        if node.depth < 2 || positions[i].size.x > 0.0 {
            continue;
        }
        if let Some(p) = node.parent {
            positions[i].center = positions[p].center + egui::vec2(0.0, 14.0 * zoom);
            positions[i].size = Vec2::splat(24.0 * zoom);
        }
    }
    positions
}

/// 矩阵图专用排布：中心跨整行，分支与标签构成二维表格。
/// Markdown 层级：中心(0) → 分支(1) → 标签(2) → 细分组(3) → 叶子(4)。
/// 彩色版把分支放列头、标签放行头；其余版把标签放列头、分支放行头。
#[allow(clippy::too_many_arguments)]
pub fn matrix_cells(
    skeleton: MindSkeleton,
    root: usize,
    children: &[Vec<usize>],
    nodes: &[MindNode],
    zoom: f32,
) -> Vec<LayoutNode> {
    let mut positions = vec![
        LayoutNode {
            center: Pos2::ZERO,
            size: Vec2::ZERO
        };
        nodes.len()
    ];
    let Some(kind) = skeleton.matrix_style() else {
        return positions;
    };
    let assign = |i: usize, rect: Rect, positions: &mut Vec<LayoutNode>| {
        positions[i].center = rect.center();
        positions[i].size = rect.size();
    };
    // 收集各层：分支=中心的孩子；标签=第一个分支的孩子（按位置索引）。
    let branches: Vec<usize> = children[root].clone();
    let labels: Vec<usize> = branches
        .first()
        .map(|&b| children[b].clone())
        .unwrap_or_default();
    let col_n = if kind.transposed() {
        branches.len().max(1)
    } else {
        labels.len().max(1)
    };
    let row_n = if kind.transposed() {
        labels.len().max(1)
    } else {
        branches.len().max(1)
    };
    let head = (76.0 * zoom).max(52.0);
    let cell_w = (120.0 * zoom).max(92.0);
    let cell_h = (82.0 * zoom).max(66.0);
    let header_h = (46.0 * zoom).max(34.0);
    let root_h = (62.0 * zoom).max(44.0);
    let total_w = head + cell_w * col_n as f32;
    let _total_h = root_h + header_h + cell_h * row_n as f32;
    // 中心跨整行。
    assign(
        0,
        Rect::from_min_size(Pos2::ZERO, Vec2::new(total_w, root_h)),
        &mut positions,
    );
    // 列头 / 行头（按转置决定谁作列）。
    let col_heads: Vec<usize> = if kind.transposed() {
        branches.clone()
    } else {
        labels.clone()
    };
    let row_heads: Vec<usize> = if kind.transposed() {
        labels.clone()
    } else {
        branches.clone()
    };
    for (c, &h) in col_heads.iter().enumerate() {
        assign(
            h,
            Rect::from_min_size(
                Pos2::new(head + cell_w * c as f32, root_h),
                Vec2::new(cell_w, header_h),
            ),
            &mut positions,
        );
    }
    for (r, &h) in row_heads.iter().enumerate() {
        assign(
            h,
            Rect::from_min_size(
                Pos2::new(0.0, root_h + header_h + cell_h * r as f32),
                Vec2::new(head, cell_h),
            ),
            &mut positions,
        );
    }
    // 数据格：按位置索引取 (分支, 标签) 对应的细分组，再取其孩子作叶子。
    for (r, &rh) in row_heads.iter().enumerate() {
        for (c, &ch) in col_heads.iter().enumerate() {
            let (b, l_pos) = if kind.transposed() { (ch, r) } else { (rh, c) };
            // 分支 → 标签 → 细分组(depth3)：取第一个孩子作为该格的细分组。
            let Some(&label_node) = children[b].get(l_pos) else {
                continue;
            };
            let Some(&group) = children[label_node].first() else {
                continue;
            };
            let rect = Rect::from_min_size(
                Pos2::new(
                    head + cell_w * c as f32,
                    root_h + header_h + cell_h * r as f32,
                ),
                Vec2::new(cell_w, cell_h),
            );
            // 细分组：占格子左侧 40%，居中。
            let group_r = Rect::from_min_size(
                Pos2::new(rect.min.x + 4.0 * zoom, rect.center().y - 10.0 * zoom),
                Vec2::new(rect.width() * 0.44, 18.0 * zoom),
            );
            assign(group, group_r, &mut positions);
            // 叶子：格子右侧纵向均分。
            let leaves: Vec<usize> = children[group].clone();
            let m = leaves.len().max(1);
            for (j, &leaf) in leaves.iter().enumerate() {
                let y0 = rect.min.y + rect.height() * j as f32 / m as f32;
                let y1 = rect.min.y + rect.height() * (j + 1) as f32 / m as f32;
                assign(
                    leaf,
                    Rect::from_min_size(
                        Pos2::new(rect.min.x + rect.width() * 0.62, y0),
                        Vec2::new(rect.width() * 0.35, y1 - y0),
                    ),
                    &mut positions,
                );
            }
        }
    }
    // 兜底：未分配节点塞到中心（避免越界）。
    for (i, n) in nodes.iter().enumerate() {
        if positions[i].size.x <= 0.0 && i != root {
            assign(
                i,
                Rect::from_center_size(positions[root].center, Vec2::new(6.0, 6.0)),
                &mut positions,
            );
            let _ = n;
        }
    }
    positions
}

/// 矩阵图格子较窄，字号按层级收缩，防止文字溢出格子。
pub fn matrix_font_scale(style: &MindStyle, depth: usize) -> f32 {
    let base = node_font_scale(depth);
    if style.skeleton.is_matrix() {
        match depth {
            0 => base,
            1 | 2 => base * 0.78,
            _ => base * 0.48,
        }
    } else {
        base
    }
}

/// 树形图连线的一段：若干点连成的折线 + 颜色。
/// 画布与 SVG 共用同一份几何，避免两处口径漂移。
#[derive(Clone, Debug)]
pub struct TreeSegment {
    pub points: Vec<Pos2>,
    pub color: Color32,
    pub width: f32,
}

/// 生成树形图的全部连线：竖直主干 + 主干到分支的水平折线 + 分支到子树的折线。
/// `origin` 是画布偏移（SVG 传 0），`zoom` 用于线宽。
#[allow(clippy::too_many_arguments)]
pub fn tree_segments(
    style: &MindStyle,
    theme: &Theme,
    origin: Pos2,
    layout: &MindLayout,
    hidden: &[bool],
    zoom: f32,
) -> Vec<TreeSegment> {
    let mut out = Vec::new();
    let Some(root) = layout.metas.iter().position(|n| n.parent.is_none()) else {
        return out;
    };
    if hidden[root] {
        return out;
    }
    let node_rect = |i: usize| -> Rect {
        Rect::from_center_size(
            origin + layout.nodes[i].center.to_vec2(),
            layout.nodes[i].size,
        )
    };
    let color_of = |branch: usize| -> Color32 {
        style
            .line
            .unwrap_or_else(|| tree_branch_color(style, theme, branch))
    };
    let width = (style.line_width * 1.15 * zoom).max(0.8);
    let mut branches: Vec<usize> = (0..layout.metas.len())
        .filter(|&i| !hidden[i] && layout.metas[i].parent == Some(root))
        .collect();
    if branches.is_empty() {
        return out;
    }
    branches.sort_by(|&a, &b| {
        node_rect(a)
            .center()
            .y
            .partial_cmp(&node_rect(b).center().y)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let root_r = node_rect(root);
    let start_y = root_r.bottom();
    let end_y = branches
        .iter()
        .map(|&b| node_rect(b).center().y)
        .fold(f32::NEG_INFINITY, f32::max);
    // 主干：中心正下方竖直向下。参考图里主干是偏暖的橙色（陶土第 3 段），
    // 而中心框才是深红，两者刻意区分。
    if end_y > start_y {
        out.push(TreeSegment {
            points: vec![
                Pos2::new(root_r.center().x, start_y),
                Pos2::new(root_r.center().x, end_y),
            ],
            color: style
                .line
                .unwrap_or_else(|| tree_branch_color(style, theme, 3)),
            width,
        });
    }
    // 分支：主干引水平线到分支靠近主干一侧的边。
    for &b in &branches {
        let br = node_rect(b);
        let side = layout.metas[b].side;
        let edge_x = if side >= 0 { br.left() } else { br.right() };
        let y = br.center().y;
        out.push(TreeSegment {
            points: vec![Pos2::new(root_r.center().x, y), Pos2::new(edge_x, y)],
            color: color_of(layout.metas[b].branch),
            width,
        });
        // 分支到子树：从分支底边竖直向下，再水平折到每个直接子节点。
        let mut kids: Vec<usize> = (0..layout.metas.len())
            .filter(|&i| !hidden[i] && layout.metas[i].parent == Some(b))
            .collect();
        if kids.is_empty() {
            continue;
        }
        kids.sort_by(|&a, &c| {
            node_rect(a)
                .center()
                .y
                .partial_cmp(&node_rect(c).center().y)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        let drop_x = br.center().x;
        let top = br.bottom();
        let bottom = kids
            .iter()
            .map(|&k| node_rect(k).center().y)
            .fold(f32::NEG_INFINITY, f32::max);
        if bottom > top {
            out.push(TreeSegment {
                points: vec![Pos2::new(drop_x, top), Pos2::new(drop_x, bottom)],
                color: color_of(layout.metas[b].branch),
                width,
            });
        }
        for &k in &kids {
            let kr = node_rect(k);
            let edge = if side >= 0 { kr.left() } else { kr.right() };
            out.push(TreeSegment {
                points: vec![
                    Pos2::new(drop_x, kr.center().y),
                    Pos2::new(edge, kr.center().y),
                ],
                color: color_of(layout.metas[k].branch),
                width,
            });
            // 更深层：递归用同样的「竖线 + 水平」折法。
            emit_tree_children(&mut out, k, side, origin, layout, hidden, color_of, width);
        }
    }
    out
}

/// 递归输出某节点到其所有子树的折线（都沿用父节点那一侧的朝向）。
#[allow(clippy::too_many_arguments)]
fn emit_tree_children(
    out: &mut Vec<TreeSegment>,
    parent: usize,
    side: i8,
    origin: Pos2,
    layout: &MindLayout,
    hidden: &[bool],
    color_of: impl Fn(usize) -> Color32 + Copy,
    width: f32,
) {
    let node_rect = |i: usize| -> Rect {
        Rect::from_center_size(
            origin + layout.nodes[i].center.to_vec2(),
            layout.nodes[i].size,
        )
    };
    let mut kids: Vec<usize> = (0..layout.metas.len())
        .filter(|&i| !hidden[i] && layout.metas[i].parent == Some(parent))
        .collect();
    if kids.is_empty() {
        return;
    }
    kids.sort_by(|&a, &b| {
        node_rect(a)
            .center()
            .y
            .partial_cmp(&node_rect(b).center().y)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let pr = node_rect(parent);
    let drop_x = pr.center().x;
    let top = pr.bottom();
    let bottom = kids
        .iter()
        .map(|&k| node_rect(k).center().y)
        .fold(f32::NEG_INFINITY, f32::max);
    if bottom > top {
        out.push(TreeSegment {
            points: vec![Pos2::new(drop_x, top), Pos2::new(drop_x, bottom)],
            color: color_of(layout.metas[parent].branch),
            width,
        });
    }
    for &k in &kids {
        let kr = node_rect(k);
        let edge = if side >= 0 { kr.left() } else { kr.right() };
        out.push(TreeSegment {
            points: vec![
                Pos2::new(drop_x, kr.center().y),
                Pos2::new(edge, kr.center().y),
            ],
            color: color_of(layout.metas[k].branch),
            width,
        });
        emit_tree_children(out, k, side, origin, layout, hidden, color_of, width);
    }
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
        let (mut sub_min, mut sub_max) = sub
            .contours
            .iter()
            .fold((0.0_f32, 0.0_f32), |(lo, hi), &(a, b)| {
                (lo.min(a), hi.max(b))
            });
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
            (sub_min.min(sub_min + shift), sub_max.max(sub_max + shift))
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
        let (sub_min, sub_max) = sub
            .contours
            .iter()
            .fold((0.0_f32, 0.0_f32), |(lo, hi), &(a, b)| {
                (lo.min(a), hi.max(b))
            });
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
