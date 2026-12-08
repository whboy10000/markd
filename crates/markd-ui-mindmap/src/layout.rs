use crate::prelude::*;
use crate::marks::MarkGlyph;


/// 子树布局：条目是 (节点下标, 相对子树根中心的 y)，轮廓是每一层的上下边界。
/// 同一指纹的子树（文字、高度、所有孩子都没变）直接复用，这就是增量布局。
#[derive(Clone, Debug)]
pub struct SubtreeLayout {
    pub entries: Vec<(usize, f32)>,
    pub contours: Vec<(f32, f32)>,
}

#[derive(Clone, Copy, Debug)]
pub struct NodeMeta {
    pub parent: Option<usize>,
    pub branch: usize,
    pub line: usize,
    /// 缩进层级：0 = 中心主题，1 = 一级分支，其余为子节点。
    pub depth: usize,
    /// -1 = 画在根节点左侧，1 = 右侧。
    pub side: i8,
    /// 同一侧一级分支里的序号（0 起），用于逐支取色。
    pub branch_slot: usize,
}

#[derive(Clone, Debug)]
pub struct LayoutNode {
    pub center: Pos2,
    pub size: Vec2,
}

/// 一个摘要气泡的排版结果：挂在哪个节点、气泡尺寸与文字排版。
#[derive(Clone, Debug)]
pub struct SummaryLayout {
    pub node: usize,
    pub size: Vec2,
    pub galley: Arc<egui::Galley>,
}

/// 摘要气泡与节点之间的水平间距（也叫大括号占用的宽度）。
pub fn summary_gap(zoom: f32) -> f32 {
    (28.0 * zoom).max(20.0)
}

/// 摘要气泡矩形：默认在节点右侧；左侧布局的节点放到左侧。
pub fn summary_rect(node: Rect, size: Vec2, side: i8, zoom: f32) -> Rect {
    let gap = summary_gap(zoom);
    let cx = if side >= 0 {
        node.right() + gap + size.x / 2.0
    } else {
        node.left() - gap - size.x / 2.0
    };
    Rect::from_center_size(egui::pos2(cx, node.center().y), size)
}

/// 标注气泡的排版结果：挂在哪个节点、气泡尺寸与文字排版。
#[derive(Clone, Debug)]
pub struct NoteLayout {
    pub node: usize,
    pub size: Vec2,
    pub galley: Arc<egui::Galley>,
}

/// 标注气泡的固定强调色（红色），和主题里的分支配色区分开。
pub fn annotation_fill() -> Color32 {
    Color32::from_rgb(0xEE, 0x4B, 0x5B)
}

/// 标注气泡与节点顶部之间的间距，也作为小尾巴的高度。
pub fn annotation_gap(zoom: f32) -> f32 {
    (10.0 * zoom).max(6.0)
}

/// 标注气泡矩形：水平居中在节点正上方，尾巴指向节点顶部。
pub fn mind_annotation_rect(node: Rect, size: Vec2, zoom: f32) -> Rect {
    let gap = annotation_gap(zoom);
    Rect::from_center_size(
        egui::pos2(node.center().x, node.top() - gap - size.y / 2.0),
        size,
    )
}

/// 一个节点下方的一组标签 chip。
#[derive(Clone, Debug)]
pub struct TagLayout {
    pub node: usize,
    pub rects: Vec<Rect>,
    pub galleys: Vec<Arc<egui::Galley>>,
}

#[derive(Clone, Debug)]
pub struct MindLayout {
    pub nodes: Vec<LayoutNode>,
    /// 画图需要的拓扑信息也跟着缓存，每帧不再重新 parse 源码。
    pub metas: Vec<NodeMeta>,
    /// 摘要气泡（挂在 metas 的节点下标上）。
    pub summaries: Vec<SummaryLayout>,
    /// 标注气泡（挂在 metas 的节点下标上）。
    pub annotations: Vec<NoteLayout>,
    /// 节点下方的标签 chip（挂在 metas 的节点下标上）。
    pub tags: Vec<TagLayout>,
    /// 节点文字开头的标记图形（已从文字里剥离，避免 emoji 走字体渲染）。
    pub marks: Vec<Option<MarkGlyph>>,
    /// 文本排版结果跟着布局一起缓存；每帧画字只是 Arc 克隆，不再走 fonts.layout。
    pub galleys: Vec<Arc<egui::Galley>>,
    pub size: Vec2,
}

#[derive(Clone, Default)]
pub struct MindMapCache {
    /// 整图布局对应的源码/字体/主题指纹。
    pub source_hash: u64,
    pub layout: Option<Arc<MindLayout>>,
    /// 跨源码变更保留：只改一个叶子时，其它子树仍能命中。
    pub subtrees: std::collections::HashMap<u64, Arc<SubtreeLayout>>,
}

pub const CACHE_ID: &str = "markd::mindmap::layout::v3";
/// 指纹缓存上限；超过就整体淘汰，避免长期编辑后无限增长。
pub const SUBTREE_CACHE_LIMIT: usize = 1024;

pub fn hash_of<T: Hash>(value: &T) -> u64 {
    let mut h = DefaultHasher::new();
    value.hash(&mut h);
    h.finish()
}

/// Walker 风格的轮廓合并：把 `sub` 放到已有 `acc` 右边，返回需要下移的距离。
pub fn shift_for(acc: &[(f32, f32)], contours: &[(f32, f32)], gap: f32) -> f32 {
    // 兄弟之间按「整棵子树」的上下界错开，而不只是按节点自身高度。
    // 否则一个有很多孙子的分支会纵向穿过相邻分支所在的区域。
    let prev_hi = acc
        .iter()
        .map(|&(_, hi)| hi)
        .fold(f32::NEG_INFINITY, f32::max);
    let lo = contours
        .iter()
        .map(|&(lo, _)| lo)
        .fold(f32::INFINITY, f32::min);
    (prev_hi + gap - lo).max(0.0)
}

pub fn merge_contours(acc: &mut Vec<(f32, f32)>, contours: &[(f32, f32)], shift: f32) {
    for (d, &(lo, hi)) in contours.iter().enumerate() {
        let (lo, hi) = (lo + shift, hi + shift);
        if d >= acc.len() {
            acc.push((lo, hi));
        } else {
            acc[d].0 = acc[d].0.min(lo);
            acc[d].1 = acc[d].1.max(hi);
        }
    }
}

/// 递归布局一棵子树，命中指纹缓存就直接返回克隆的 `Arc`。
pub fn layout_subtree(
    idx: usize,
    children: &[Vec<usize>],
    heights: &[f32],
    depths: &[usize],
    branch_gap_v: f32,
    child_gap_v: f32,
    keys: &[u64],
    cache: &mut std::collections::HashMap<u64, Arc<SubtreeLayout>>,
) -> Arc<SubtreeLayout> {
    if let Some(hit) = cache.get(&keys[idx]) {
        return hit.clone();
    }
    let own = SubtreeLayout {
        entries: vec![(idx, 0.0)],
        contours: vec![(-heights[idx] / 2.0, heights[idx] / 2.0)],
    };
    if children[idx].is_empty() {
        let arc = Arc::new(own);
        cache.insert(keys[idx], arc.clone());
        return arc;
    }

    let mut acc: Vec<(f32, f32)> = Vec::new();
    // 子树根节点自己也要占一条：否则父节点永远停在 y=0，和兄弟/子节点重叠。
    let mut entries: Vec<(usize, f32)> = vec![(idx, 0.0)];
    let mut first_root = 0.0_f32;
    let mut last_root = 0.0_f32;
    for (n, &child) in children[idx].iter().enumerate() {
        let sub = layout_subtree(
            child,
            children,
            heights,
            depths,
            branch_gap_v,
            child_gap_v,
            keys,
            cache,
        );
        let sibling_gap = if depths[child] == 1 {
            branch_gap_v
        } else {
            child_gap_v
        };
        let shift = shift_for(&acc, &sub.contours, sibling_gap);
        merge_contours(&mut acc, &sub.contours, shift);
        for &(node, y) in &sub.entries {
            entries.push((node, y + shift));
        }
        // 孩子子树的 entries[0] 是它自己的根，取它算父节点的居中位置。
        let root_y = sub.entries[0].1 + shift;
        if n == 0 {
            first_root = root_y;
        }
        last_root = root_y;
    }
    let parent_y = (first_root + last_root) / 2.0;
    // 只把子树往下挪到父节点居中位置，子树根自己始终留在 y=0。
    // 之前连根一起平移，导致根节点和某个子节点对齐、整棵树偏心。
    for (_, y) in entries.iter_mut().skip(1) {
        *y -= parent_y;
    }
    let mut contours = vec![(-heights[idx] / 2.0, heights[idx] / 2.0)];
    contours.extend(
        acc.into_iter()
            .map(|(lo, hi)| (lo - parent_y, hi - parent_y)),
    );
    let arc = Arc::new(SubtreeLayout { entries, contours });
    cache.insert(keys[idx], arc.clone());
    arc
}

/// 给一组根做纵向排布，返回每个节点的 y（中心）以及实际排到的节点下标。
pub fn layout_roots(
    roots: &[usize],
    children: &[Vec<usize>],
    heights: &[f32],
    depths: &[usize],
    branch_gap_v: f32,
    child_gap_v: f32,
    keys: &[u64],
    cache: &mut std::collections::HashMap<u64, Arc<SubtreeLayout>>,
) -> (Vec<f32>, Vec<usize>) {
    let mut ys = vec![0.0_f32; heights.len()];
    let mut placed = Vec::new();
    let mut acc: Vec<(f32, f32)> = Vec::new();
    for &root in roots {
        let sub = layout_subtree(
            root,
            children,
            heights,
            depths,
            branch_gap_v,
            child_gap_v,
            keys,
            cache,
        );
        // 一级分支之间用 branch_gap_v，更深层级用 child_gap_v；
        // 之前这里一律用 child_gap_v，孙子节点变多时一级分支间距不会跟着撑开。
        let gap = if depths[root] == 1 {
            branch_gap_v
        } else {
            child_gap_v
        };
        let shift = shift_for(&acc, &sub.contours, gap);
        merge_contours(&mut acc, &sub.contours, shift);
        for &(i, y) in &sub.entries {
            ys[i] = y + shift;
            placed.push(i);
        }
    }
    (ys, placed)
}
