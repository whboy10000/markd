use super::*;
use crate::marks::{MARK_SIZE, MarkGlyph, split_leading_mark};
use crate::prelude::*;

/// 括号图的字号比例：中心主题明显更大，子主题更小，和参考图一致。
pub fn bracket_font_scale(depth: usize) -> f32 {
    match depth {
        0 => 1.6,
        1 => 0.95,
        _ => 0.78,
    }
}

/// 括号图的节点内边距：中心主题留白更大，子主题更紧凑。
fn bracket_padding(depth: usize, zoom: f32) -> (f32, f32) {
    let (x, y) = match depth {
        0 => (32.0, 18.0),
        1 => (22.0, 9.0),
        _ => (18.0, 9.0),
    };
    (x * zoom, y * zoom)
}

/// 取得（或重建）当前源码对应的布局。返回 `Arc`，每帧绘制只克隆指针。
pub fn cached_layout(
    ui: &mut egui::Ui,
    code: &str,
    theme: &Theme,
    style: &MindStyle,
    zoom: f32,
) -> Arc<MindLayout> {
    let zoom = zoom.clamp(0.4, 2.5);
    let id = egui::Id::NULL.with(CACHE_ID);
    let theme_key = hash_of(&format!("{:?}", theme.text));
    let style_key_a = (
        style.skeleton,
        style.dir,
        style.theme,
        style.shape,
        style.font_size,
        style.font_family,
        style.bg.map(|c| (c.r(), c.g(), c.b())),
        style.fill.map(|c| (c.r(), c.g(), c.b())),
        style.border.map(|c| (c.r(), c.g(), c.b())),
        style.line.map(|c| (c.r(), c.g(), c.b())),
    );
    let style_key_b = (
        style.border_width.to_bits(),
        style.line_width.to_bits(),
        style.mono,
        style.bold,
        style.italic,
        style.underline,
        style.strike,
        style.font_weight,
        style.rainbow,
        style.rainbow_palette,
        style.endpoint,
    );
    let style_key_c = (
        style.align,
        style.text_color.map(|c| (c.r(), c.g(), c.b())),
        style.dashed,
        style.fixed_width,
        style.width_px.to_bits(),
        (
            style.branch_gap_h.to_bits(),
            style.branch_gap_v.to_bits(),
            style.child_gap_h.to_bits(),
            style.child_gap_v.to_bits(),
        ),
        style.hide_root,
        style.compact,
        style.numbering,
        style.numbering_depth,
        zoom.to_bits(),
    );
    let pos_key = format!("{:?}", style.positions);
    let summary_key = format!("{:?}", style.summaries);
    let frame_key = format!("{:?}", style.frames);
    let annotation_key = format!("{:?}", style.annotations);
    let collapse_key = format!("{:?}", style.collapsed);
    let node_bold_key = format!("{:?}", style.node_bold);
    let source_hash = hash_of(&(
        code,
        theme_key,
        style_key_a,
        style_key_b,
        style_key_c,
        pos_key,
        summary_key,
        frame_key,
        annotation_key,
        collapse_key,
        node_bold_key,
    ));
    let cached = ui.data_mut(|d| {
        let entry = d.get_temp_mut_or_default::<MindMapCache>(id);
        (entry.source_hash == source_hash)
            .then(|| entry.layout.clone())
            .flatten()
    });
    if let Some(layout) = cached {
        return layout;
    }

    let nodes = parse_mindmap(code);
    // 编号：一级及更深节点按兄弟顺序加前缀，中心主题不编号。
    // 标记前缀从文字里剥离：emoji 在正文字体里没有字形，直接当文字画会变黑块。
    let mut marks: Vec<Option<MarkGlyph>> = vec![None; nodes.len()];
    let display_labels: Vec<String> = nodes
        .iter()
        .enumerate()
        .map(|(i, n)| {
            let (mark, _used, rest) = split_leading_mark(&n.label);
            marks[i] = mark;
            let label = rest.to_string();
            let levels = style.numbering_depth.levels();
            if style.numbering == MindNumbering::None || n.depth == 0 || n.depth > levels {
                label
            } else {
                let sib = nodes[..i].iter().filter(|m| m.parent == n.parent).count() + 1;
                format!("{} {}", style.numbering.format(sib), label)
            }
        })
        .collect();
    // 中心主题与一级分支的字号略大、默认加粗，形成 MindMaster 那样的层级观感；
    // 文字颜色留到绘制阶段按节点底色现算（Placeholder = 使用 Painter 的回退色）。
    let galleys: Vec<Arc<egui::Galley>> = nodes
        .iter()
        .enumerate()
        .map(|(idx, n)| {
            let scale = if style.skeleton.is_bracket_style() {
                bracket_font_scale(n.depth)
            } else if style.skeleton.is_basic() {
                basic_font_scale(n.depth)
            } else {
                node_font_scale(n.depth)
            };
            let font = FontId::new(
                style.font_size as f32 * scale * zoom,
                node_font_family_at(style, idx, n.depth),
            );
            let mut job = LayoutJob::default();
            job.append(
                &display_labels[idx],
                0.0,
                TextFormat {
                    font_id: font,
                    color: Color32::PLACEHOLDER,
                    italics: style.italic,
                    underline: if style.underline {
                        Stroke::new(1.0, text_color_for_placeholder(style, theme))
                    } else {
                        Stroke::NONE
                    },
                    strikethrough: if style.strike {
                        Stroke::new(1.0, text_color_for_placeholder(style, theme))
                    } else {
                        Stroke::NONE
                    },
                    ..Default::default()
                },
            );
            ui.fonts_mut(|f| f.layout_job(job))
        })
        .collect();
    let mut sizes: Vec<Vec2> = galleys
        .iter()
        .zip(&nodes)
        .zip(&display_labels)
        .enumerate()
        .map(|(idx, ((g, n), label))| {
            let (pad_x, pad_y) = if style.skeleton.is_bracket_style() {
                bracket_padding(n.depth, zoom)
            } else if let Some(kind) = style.skeleton.basic_style() {
                basic_padding(kind, n.depth, zoom)
            } else {
                node_padding(n.depth, zoom)
            };
            let (sx, sy) = style.shape.size_scale();
            let min_w = if n.depth == 0 { 92.0 } else { 54.0 } * zoom;
            let min_h = if n.depth == 0 { 46.0 } else { 30.0 } * zoom;
            // 基础样式按字号估算文字宽度，字体未就绪时也不会把卡片挤窄。
            let mut text_size = g.size();
            if style.skeleton.is_basic() {
                let font_px = style.font_size as f32 * basic_font_scale(n.depth) * zoom;
                let est = basic_text_estimate(label, font_px);
                text_size.x = text_size.x.max(est.x);
                text_size.y = text_size.y.max(est.y);
            }
            // 有标记时给自绘图形留出位置（20px + 4px 间距），不挤占文字。
            let mark_w = if marks[idx].is_some() {
                (MARK_SIZE + 4.0) * zoom
            } else {
                0.0
            };
            let mut size = Vec2::new(
                ((text_size.x + mark_w + pad_x) * sx + style.shape.bracket_extra() * zoom)
                    .max(min_w),
                ((text_size.y + pad_y) * sy).max(min_h),
            );
            // 图片节点：给图片留固定显示区（缩放比不变，布局按此排布）。
            if style
                .node_style_of(idx)
                .and_then(|s| s.image.as_ref())
                .is_some()
            {
                size.x = size.x.max(MIND_NODE_IMAGE_W * zoom);
                size.y = size.y.max((MIND_NODE_IMAGE_H + 22.0) * zoom); // 22px 留给底部说明文字
            }
            size
        })
        .collect();
    if style.fixed_width {
        let fixed = style.width_px.max(20.0) * zoom;
        for size in sizes.iter_mut() {
            size.x = fixed;
        }
    }
    // 手绘椭圆的中心块参照图固定得较宽，短标题也保持叶片形。
    if style.skeleton.basic_style() == Some(BasicStyle::SketchEllipse) {
        for (i, n) in nodes.iter().enumerate() {
            if n.depth == 0 {
                sizes[i].x = sizes[i].x.max(200.0 * zoom);
                sizes[i].y = sizes[i].y.max(100.0 * zoom);
            }
        }
    }
    // 手绘括号图的中心是一枚大圆：按中心卡片的宽度撑成正方形，
    // 既给圆形留出空间，也让分支整体从圆的右侧展开。
    if style.skeleton.bracket_style().is_some_and(|b| b.sketch()) {
        for (i, n) in nodes.iter().enumerate() {
            if n.depth == 0 {
                let d = (sizes[i].x * 1.4).max(190.0 * zoom);
                sizes[i] = Vec2::new(d, d);
            }
        }
    }
    // 收起节点的整棵子树不参与布局，避免画布留下大片空白。
    let mut hidden = vec![false; nodes.len()];
    for (i, n) in nodes.iter().enumerate() {
        if let Some(p) = n.parent {
            hidden[i] = hidden[p] || style.collapsed.contains(&nodes[p].line);
        }
    }

    // 组织结构图 / 树形向下 / 树形表格把「层级」轴竖起来：
    // 先用交换宽高后的尺寸排版，最后再把坐标转置回来，节点实际尺寸仍是 sizes[i]。
    let vertical = style.skeleton.vertical();
    let upward = style.skeleton.upward();
    let layout_sizes: Vec<Vec2> = if vertical {
        sizes.iter().map(|s| Vec2::new(s.y, s.x)).collect()
    } else {
        sizes.clone()
    };

    let max_depth = nodes
        .iter()
        .enumerate()
        .filter(|(i, _)| !hidden[*i])
        .map(|(_, n)| n.depth)
        .max()
        .unwrap_or(0);
    let mut col_w = vec![0.0_f32; max_depth + 1];
    for (i, n) in nodes.iter().enumerate() {
        if hidden[i] {
            continue;
        }
        col_w[n.depth] = col_w[n.depth].max(layout_sizes[i].x);
    }
    let mut xs = vec![0.0_f32; max_depth + 1];
    // 紧凑布局：所有层级间距按比例收紧，节点内容不变。
    let gap_scale = if style.compact { 0.62 } else { 1.0 };
    for d in 1..=max_depth {
        let gap = if d == 1 {
            style.branch_gap_h * gap_scale
        } else {
            style.child_gap_h * gap_scale
        };
        xs[d] = xs[d - 1] + col_w[d - 1] + gap;
    }

    let depths: Vec<usize> = nodes.iter().map(|n| n.depth).collect();

    let mut children: Vec<Vec<usize>> = vec![Vec::new(); nodes.len()];
    let mut roots: Vec<usize> = Vec::new();
    for (i, n) in nodes.iter().enumerate() {
        match n.parent {
            Some(p) => children[p].push(i),
            None => roots.push(i),
        }
    }
    // 收起节点的孩子不进入布局；再传给各骨架算法。
    let mut layout_children = children.clone();
    for (i, n) in nodes.iter().enumerate() {
        if style.collapsed.contains(&n.line) {
            layout_children[i].clear();
        }
    }
    // 解析保证父节点下标小于孩子，逆序即可算出每棵子树的指纹。
    let mut keys = vec![0_u64; nodes.len()];
    let mut heights = vec![0.0_f32; nodes.len()];
    for i in (0..nodes.len()).rev() {
        if hidden[i] {
            keys[i] = 0;
            heights[i] = 0.0;
            continue;
        }
        let mut h = DefaultHasher::new();
        // 指纹必须带上节点下标：两个内容完全相同的兄弟节点若共用指纹，
        // 第二个会直接复用第一个的 entries（里面存的是第一个节点的下标），
        // 结果两个节点叠在同一个位置。
        i.hash(&mut h);
        nodes[i].label.hash(&mut h);
        layout_sizes[i].y.to_bits().hash(&mut h);
        style.branch_gap_v.to_bits().hash(&mut h);
        style.child_gap_v.to_bits().hash(&mut h);
        for &c in &layout_children[i] {
            keys[c].hash(&mut h);
        }
        keys[i] = h.finish();
        heights[i] = layout_sizes[i].y;
    }

    let mut subtrees = ui
        .data_mut(|d| std::mem::take(&mut d.get_temp_mut_or_default::<MindMapCache>(id).subtrees));
    let mut ys = vec![0.0_f32; nodes.len()];
    let mut sides = vec![1_i8; nodes.len()];
    let logic = matches!(
        style.skeleton,
        MindSkeleton::Logic | MindSkeleton::LogicLine | MindSkeleton::ArcFan
    );
    let both_sides = style.skeleton.both_sides(style.dir);
    if style.skeleton.fixed_left() || (logic && style.dir == MindDir::Left) {
        sides.fill(-1);
    }

    if both_sides && !roots.is_empty() {
        let main = roots[0];
        let mut right_roots = Vec::new();
        let mut left_roots = Vec::new();
        // 实心卡片参考图：三个及以内的一级分支都向右展开，超过三个再左右分摊。
        let card_all_right = style.skeleton.basic_style() == Some(BasicStyle::Card)
            && layout_children[main].len() <= 3;
        for (k, &c) in layout_children[main].iter().enumerate() {
            if k % 2 == 0 || card_all_right {
                right_roots.push(c);
                mark_side(c, 1, &layout_children, &mut sides);
            } else {
                left_roots.push(c);
                mark_side(c, -1, &layout_children, &mut sides);
            }
        }
        right_roots.extend(roots.iter().skip(1).copied());
        let (ys_r, placed_r) = layout_roots(
            &right_roots,
            &layout_children,
            &heights,
            &depths,
            style.branch_gap_v * gap_scale,
            style.child_gap_v * gap_scale,
            &keys,
            &mut subtrees,
        );
        let (ys_l, placed_l) = layout_roots(
            &left_roots,
            &layout_children,
            &heights,
            &depths,
            style.branch_gap_v * gap_scale,
            style.child_gap_v * gap_scale,
            &keys,
            &mut subtrees,
        );
        let center_r = vertical_center(&ys_r, &placed_r, &heights).unwrap_or(0.0);
        let center_l = vertical_center(&ys_l, &placed_l, &heights).unwrap_or(center_r);
        let shift_l = center_r - center_l;
        for &i in &placed_r {
            ys[i] = ys_r[i];
        }
        for &i in &placed_l {
            ys[i] = ys_l[i] + shift_l;
        }
        ys[main] = center_r;
    } else {
        let (placed_ys, _) = layout_roots(
            &roots,
            &layout_children,
            &heights,
            &depths,
            style.branch_gap_v * gap_scale,
            style.child_gap_v * gap_scale,
            &keys,
            &mut subtrees,
        );
        ys = placed_ys;
    }
    if subtrees.len() > SUBTREE_CACHE_LIMIT {
        subtrees.clear();
    }

    let top = nodes.iter().enumerate().fold(f32::INFINITY, |m, (i, _)| {
        m.min(ys[i] - layout_sizes[i].y / 2.0)
    });
    let depth_span = xs[max_depth] + col_w[max_depth];
    let left_span = if sides.iter().any(|&s| s < 0) {
        depth_span
    } else {
        0.0
    };
    let origin_x = 10.0_f32 + left_span;
    let mut positions: Vec<LayoutNode> = nodes
        .iter()
        .enumerate()
        .map(|(i, n)| {
            if hidden[i] {
                return LayoutNode {
                    center: Pos2::ZERO,
                    size: Vec2::ZERO,
                };
            }
            // 先全部按自动布局算；手动坐标在完成居中后再套用，保证和拖动坐标一致。
            let cx = origin_x + sides[i] as f32 * xs[n.depth] + layout_sizes[i].x / 2.0;
            let cy = (ys[i] - top) + 8.0;
            LayoutNode {
                // 组织结构图等竖直布局把层级轴转成纵向；向上版再翻到根的上方。
                center: if vertical {
                    Pos2::new(cy, if upward { -cx } else { cx })
                } else {
                    Pos2::new(cx, cy)
                },
                size: sizes[i],
            }
        })
        .collect();
    let root = nodes.iter().position(|n| n.parent.is_none()).unwrap_or(0);
    // 锥形分支：左右两侧的一级分支以中心主题为轴均匀铺开，
    // 子树跟着分支整体平移，中间那条分支线才能保持水平。
    if style.skeleton.basic_style() == Some(BasicStyle::TaperLine) {
        // 自由布局时保留用户拖动的位置，不能再把一级分支均匀重排回去。
        if !style.free_layout {
            let mut branch_of = vec![usize::MAX; nodes.len()];
            for i in 0..nodes.len() {
                let mut cur = Some(i);
                while let Some(j) = cur {
                    if nodes[j].depth == 1 {
                        branch_of[i] = j;
                        break;
                    }
                    cur = nodes[j].parent;
                }
            }
            let root_y = positions[root].center.y;
            for side in [-1_i8, 1] {
                let mut kids: Vec<usize> = (0..nodes.len())
                    .filter(|&i| !hidden[i] && nodes[i].depth == 1 && sides[i] == side)
                    .collect();
                if kids.len() < 2 {
                    continue;
                }
                kids.sort_by(|&a, &b| {
                    positions[a]
                        .center
                        .y
                        .partial_cmp(&positions[b].center.y)
                        .unwrap_or(std::cmp::Ordering::Equal)
                });
                let first = positions[kids[0]].center.y;
                let last = positions[kids[kids.len() - 1]].center.y;
                let step = (last - first) / (kids.len() - 1) as f32;
                let mid = (kids.len() - 1) as f32 * 0.5;
                let shifts: Vec<f32> = kids
                    .iter()
                    .enumerate()
                    .map(|(k, &b)| root_y + (k as f32 - mid) * step - positions[b].center.y)
                    .collect();
                for (k, &b) in kids.iter().enumerate() {
                    for (i, pos) in positions.iter_mut().enumerate() {
                        if !hidden[i] && branch_of[i] == b {
                            pos.center.y += shifts[k];
                        }
                    }
                }
            }
        }
        // 文字在线上方：把整侧节点上移「半个节点高 + 线外扩」，
        // 让中间那条分支线与中心主题中线重合。
        let line_off = (0..nodes.len())
            .find(|&i| !hidden[i] && nodes[i].depth == 1)
            .map(|i| positions[i].size.y * 0.5 + 6.0 * zoom)
            .unwrap_or(0.0);
        if line_off > 0.0 {
            for (i, pos) in positions.iter_mut().enumerate() {
                if !hidden[i] && nodes[i].depth >= 1 {
                    pos.center.y -= line_off;
                }
            }
        }
    }
    // 鱼骨图：主刺沿水平方向铺开，一级分支上下交替，子树继续向右伸展。
    if style.skeleton.is_fishbone() && !layout_children[root].is_empty() {
        positions = fishbone_positions(
            style.skeleton,
            root,
            &layout_children,
            &nodes,
            &sizes,
            &xs,
            style.branch_gap_v * gap_scale,
            style.child_gap_v * gap_scale,
            &keys,
            &mut subtrees,
            zoom,
        );
    }
    // 时间轴：根与一级主题沿水平轴线排列，一级主题的子树上下交替。
    if style.skeleton.is_timeline() && !layout_children[root].is_empty() {
        positions = timeline_positions(
            style.skeleton,
            root,
            &layout_children,
            &nodes,
            &sizes,
            &xs,
            style.branch_gap_h * gap_scale,
            style.child_gap_v * gap_scale,
            &keys,
            &mut subtrees,
            zoom,
        );
    }
    // 圆形图：扇形放射 / 圆形花瓣 / 中心气泡。
    if style.skeleton.is_circle() {
        positions = circle_positions(style.skeleton, root, &layout_children, &nodes, zoom);
    }
    // 矩阵图：中心跨整行，分支与标签构成二维表格。
    if style.skeleton.is_matrix() {
        positions = matrix_cells(style.skeleton, root, &layout_children, &nodes, zoom);
    }
    // 树形表格：无缝矩形切割，中心占顶部整行或左侧整列。
    if style.skeleton.is_tree_table() {
        positions = tree_table_cells(style.skeleton, root, &layout_children, &nodes, zoom);
    }
    // 树形图：中心在上，竖直主干向下，一级分支沿主干交替挂两侧。
    if style.skeleton.is_tree() && !layout_children[root].is_empty() {
        // 同步 meta.side：连线颜色与水平折线方向都依赖它。
        match style.skeleton.tree_side_mode() {
            TreeSideMode::Left => {
                for (i, n) in nodes.iter().enumerate() {
                    if n.depth >= 1 {
                        sides[i] = -1;
                    }
                }
            }
            TreeSideMode::Right => {
                for (i, n) in nodes.iter().enumerate() {
                    if n.depth >= 1 {
                        sides[i] = 1;
                    }
                }
            }
            TreeSideMode::AlternateRight => {
                for (k, &c) in layout_children[root].iter().enumerate() {
                    let s = if k % 2 == 0 { 1 } else { -1 };
                    mark_side(c, s, &layout_children, &mut sides);
                }
            }
        }
        positions = tree_positions(
            style.skeleton,
            root,
            &layout_children,
            &nodes,
            &sizes,
            &xs,
            style.branch_gap_v * gap_scale,
            style.child_gap_v * gap_scale,
            &keys,
            &mut subtrees,
            zoom,
        );
    }
    let mut size;
    if vertical
        || style.skeleton.is_fishbone()
        || style.skeleton.is_timeline()
        || style.skeleton.is_tree()
        || style.skeleton.is_tree_table()
        || style.skeleton.is_matrix()
        || style.skeleton.is_circle()
    {
        // 组织结构图 / 鱼骨图 / 时间轴按内容包围盒归一化，根不会被放到整块内容的正中。
        let min_x = positions
            .iter()
            .fold(0.0_f32, |m, n| m.min(n.center.x - n.size.x / 2.0));
        let max_x = positions
            .iter()
            .fold(0.0_f32, |m, n| m.max(n.center.x + n.size.x / 2.0));
        let min_y = positions
            .iter()
            .fold(0.0_f32, |m, n| m.min(n.center.y - n.size.y / 2.0));
        let max_y = positions
            .iter()
            .fold(0.0_f32, |m, n| m.max(n.center.y + n.size.y / 2.0));
        // 鱼骨图的鱼头 / 鱼尾、时间轴的手绘符号会伸出节点包围盒，单独留出空间。
        let (pad_l, pad_r, pad_t, pad_b) = if style.skeleton.is_fishbone() {
            if style.skeleton.fishbone_fish() {
                let head_w = (sizes[root].x * 1.35 + 70.0 * zoom).max(150.0 * zoom);
                let tail_w = 96.0 * zoom;
                let head_pad = head_w * 0.6;
                let tail_pad = tail_w * 0.5 + (42.0 + 6.0) * zoom;
                if style.skeleton.fixed_left() {
                    (tail_pad, head_pad, 44.0 * zoom, 44.0 * zoom)
                } else {
                    (head_pad, tail_pad, 44.0 * zoom, 44.0 * zoom)
                }
            } else {
                let tail_pad = if style.skeleton.fishbone_sketch() {
                    82.0 * zoom
                } else {
                    48.0 * zoom
                };
                if style.skeleton.fixed_left() {
                    (tail_pad, 24.0 * zoom, 24.0 * zoom, 32.0 * zoom)
                } else {
                    (24.0 * zoom, tail_pad, 24.0 * zoom, 32.0 * zoom)
                }
            }
        } else if style.skeleton.is_timeline() {
            if style.skeleton.timeline_sketch() {
                (28.0 * zoom, 44.0 * zoom, 40.0 * zoom, 28.0 * zoom)
            } else {
                (24.0 * zoom, 28.0 * zoom, 24.0 * zoom, 24.0 * zoom)
            }
        } else if style.skeleton.is_tree_table()
            || style.skeleton.is_matrix()
            || style.skeleton.is_circle()
        {
            // 表格格子必须无缝贴合，只留一圈统一外边距。
            (16.0, 16.0, 16.0, 16.0)
        } else {
            (16.0, 16.0, 16.0, 16.0)
        };
        for node in &mut positions {
            node.center -= egui::vec2(min_x - pad_l, min_y - pad_t);
        }
        size = Vec2::new(max_x - min_x + pad_l + pad_r, max_y - min_y + pad_t + pad_b);
    } else {
        // 拖到画布更远处时把内容框撑大，否则节点会被裁掉。
        // 以中心主题为原点算四周跨度，再把整棵树平移到画布正中。
        // 这样无论向右 / 向左 / 双侧布局，中心主题都落在正中间。
        let root_center = positions[root].center;
        for node in &mut positions {
            node.center -= root_center.to_vec2();
        }
        let min_x = positions
            .iter()
            .fold(0.0_f32, |m, n| m.min(n.center.x - n.size.x / 2.0));
        let max_x = positions
            .iter()
            .fold(0.0_f32, |m, n| m.max(n.center.x + n.size.x / 2.0));
        let min_y = positions
            .iter()
            .fold(0.0_f32, |m, n| m.min(n.center.y - n.size.y / 2.0));
        let max_y = positions
            .iter()
            .fold(0.0_f32, |m, n| m.max(n.center.y + n.size.y / 2.0));
        let half_w = min_x.abs().max(max_x.abs()) + 16.0;
        let half_h = min_y.abs().max(max_y.abs()) + 16.0;
        size = Vec2::new(half_w * 2.0, half_h * 2.0);
        for node in &mut positions {
            node.center += egui::vec2(half_w, half_h);
        }
    }
    // 双列组织图隐藏中心主题：把一级分支整体上移到画布顶部，去掉根节点的占位高度。
    if vertical && style.skeleton == MindSkeleton::OrgDouble {
        let mut child_top = f32::INFINITY;
        let mut child_bottom = f32::NEG_INFINITY;
        for (i, n) in positions.iter().enumerate() {
            if i == root || n.size.x <= 0.0 {
                continue;
            }
            child_top = child_top.min(n.center.y - n.size.y / 2.0);
            child_bottom = child_bottom.max(n.center.y + n.size.y / 2.0);
        }
        if child_top.is_finite() {
            let shift = child_top - 16.0;
            for node in &mut positions {
                node.center.y -= shift;
            }
            size.y = child_bottom - child_top + 32.0;
        }
    }
    // 左对齐 / 分组组织图：一级分支保持居中，子树改为左对齐的纵向列表。
    if vertical
        && matches!(
            style.skeleton,
            MindSkeleton::OrgAlign | MindSkeleton::OrgGroup
        )
    {
        let first_gap = style.branch_gap_h * gap_scale;
        let row_gap = (style.branch_gap_v * gap_scale).max(10.0);
        let indent = 16.0_f32;
        let level1: Vec<usize> = nodes
            .iter()
            .enumerate()
            .filter(|(i, n)| !hidden[*i] && n.depth == 1)
            .map(|(i, _)| i)
            .collect();
        for p in level1 {
            let mut desc = Vec::new();
            let mut stack = vec![p];
            while let Some(q) = stack.pop() {
                for &c in &layout_children[q] {
                    if hidden[c] {
                        continue;
                    }
                    desc.push(c);
                    stack.push(c);
                }
            }
            if desc.is_empty() {
                continue;
            }
            desc.sort_by_key(|&i| (nodes[i].depth, i));
            let pr = positions[p].clone();
            let left = pr.center.x - pr.size.x / 2.0;
            let mut row_y = pr.center.y + pr.size.y / 2.0 + first_gap;
            for &d in &desc {
                let level = nodes[d].depth.saturating_sub(1) as f32;
                let w = positions[d].size.x;
                let h = positions[d].size.y;
                let cx = left + indent * level + w / 2.0;
                positions[d].center = Pos2::new(cx, row_y + h / 2.0);
                row_y += h + row_gap;
            }
        }
    }
    if style.skeleton.radial() {
        size = radial_layout(style.skeleton, root, &layout_children, &mut positions, zoom);
    }
    // 隐藏节点收拢到中心主题处且不占尺寸，避免影响内容包围盒。
    for (i, hidden_flag) in hidden.iter().enumerate() {
        if *hidden_flag {
            positions[i].center = positions[root].center;
            positions[i].size = Vec2::ZERO;
        }
    }
    // 自动平衡：让每个父节点的孩子重心回到父节点，整体不会偏向一侧。
    let can_balance = style.auto_balance_layout
        && style.skeleton.basic_style().is_some()
        && !style.skeleton.fixed_left()
        && !style.skeleton.is_fishbone()
        && !style.skeleton.is_timeline()
        && !style.skeleton.radial();
    if can_balance {
        let mut parents: Vec<usize> = (0..nodes.len())
            .filter(|&p| !hidden[p] && layout_children[p].iter().any(|&c| !hidden[c]))
            .collect();
        parents.sort_by_key(|&p| std::cmp::Reverse(nodes[p].depth));
        for p in parents {
            let kids: Vec<usize> = layout_children[p]
                .iter()
                .copied()
                .filter(|&c| !hidden[c])
                .collect();
            if kids.len() < 2 {
                continue;
            }
            // 只做纵向平衡：横向层级列由 xs[] 决定，动 x 会把孙子节点拽回
            // 父节点身上，造成重叠。
            let avg_y =
                kids.iter().map(|&c| positions[c].center.y).sum::<f32>() / kids.len() as f32;
            let delta = egui::vec2(0.0, positions[p].center.y - avg_y);
            if delta.length_sq() < 0.01 {
                continue;
            }
            for k in kids {
                let mut stack = vec![k];
                while let Some(i) = stack.pop() {
                    if hidden[i] {
                        continue;
                    }
                    positions[i].center += delta;
                    stack.extend(layout_children[i].iter().copied().filter(|&c| !hidden[c]));
                }
            }
        }
    }
    // 同级主题对齐：同一层、同一侧的节点归到同一列。
    if can_balance && style.align_siblings {
        let max_depth = nodes.iter().map(|n| n.depth).max().unwrap_or(0);
        for depth in 1..=max_depth {
            for side in [-1_i8, 1] {
                let group: Vec<usize> = (0..nodes.len())
                    .filter(|&i| !hidden[i] && nodes[i].depth == depth && sides[i] == side)
                    .collect();
                if group.len() < 2 {
                    continue;
                }
                let target_x =
                    group.iter().map(|&i| positions[i].center.x).sum::<f32>() / group.len() as f32;
                for &i in &group {
                    positions[i].center.x = target_x;
                }
            }
        }
    }
    // 自动布局完成后才套用手动坐标：拖动时记录的坐标就是画布内容坐标。
    // 中心主题始终由布局算法钉在正中间，不接受手动坐标。
    for (i, n) in nodes.iter().enumerate() {
        if hidden[i] {
            continue;
        }
        if style.free_layout
            && let Some(p) = style.position_of(n.line)
        {
            positions[i].center = p.to_pos2();
        }
    }
    // 实心卡片：拖动后一级分支的左右以实际落点为准，连线和颜色跟着换侧。
    if style.skeleton.basic_style() == Some(BasicStyle::Card) && style.free_layout {
        let root_x = positions[root].center.x;
        for i in 0..nodes.len() {
            if hidden[i] || nodes[i].depth != 1 {
                continue;
            }
            if let Some(p) = style.position_of(nodes[i].line) {
                let new_side = if p.x < root_x { -1_i8 } else { 1 };
                if sides[i] != new_side {
                    sides[i] = new_side;
                    mark_side(i, new_side, &layout_children, &mut sides);
                }
            }
        }
    }
    // 拖到自动布局范围外时把内容框撑大，避免节点被裁掉；原点保持不变。
    for node in &positions {
        size.x = size.x.max(node.center.x + node.size.x / 2.0 + 16.0);
        size.y = size.y.max(node.center.y + node.size.y / 2.0 + 16.0);
    }
    // 摘要 / 标注气泡：先排版文字，再按节点当前矩形定位置。
    let mut summaries: Vec<SummaryLayout> = Vec::new();
    for (idx, text) in &style.summaries {
        let Some(node) = nodes.get(*idx) else {
            continue;
        };
        let text = text.trim();
        if text.is_empty() {
            continue;
        }
        let font = FontId::new(
            style.font_size as f32
                * if style.skeleton.is_matrix() {
                    matrix_font_scale(style, node.depth)
                } else {
                    tree_table_font_scale(style, node.depth)
                }
                * zoom,
            node_font_family(style, node.depth),
        );
        let mut job = LayoutJob::default();
        job.append(
            text,
            0.0,
            TextFormat {
                font_id: font,
                color: Color32::PLACEHOLDER,
                italics: style.italic,
                ..Default::default()
            },
        );
        let galley = ui.fonts_mut(|f| f.layout_job(job));
        let (pad_x, pad_y) = (12.0 * zoom, 7.0 * zoom);
        let pill = Vec2::new(
            (galley.size().x + pad_x * 2.0).max(48.0 * zoom),
            (galley.size().y + pad_y * 2.0).max(28.0 * zoom),
        );
        summaries.push(SummaryLayout {
            node: *idx,
            size: pill,
            galley,
        });
    }
    let mut annotations: Vec<NoteLayout> = Vec::new();
    for (idx, text) in &style.annotations {
        let Some(node) = nodes.get(*idx) else {
            continue;
        };
        let text = text.trim();
        if text.is_empty() {
            continue;
        }
        let font = FontId::new(
            style.font_size as f32
                * if style.skeleton.is_matrix() {
                    matrix_font_scale(style, node.depth)
                } else {
                    tree_table_font_scale(style, node.depth)
                }
                * zoom,
            node_font_family(style, node.depth),
        );
        let mut job = LayoutJob::default();
        job.append(
            text,
            0.0,
            TextFormat {
                font_id: font,
                color: Color32::PLACEHOLDER,
                italics: style.italic,
                ..Default::default()
            },
        );
        let galley = ui.fonts_mut(|f| f.layout_job(job));
        let (pad_x, pad_y) = (12.0 * zoom, 6.0 * zoom);
        let bubble = Vec2::new(
            (galley.size().x + pad_x * 2.0).max(44.0 * zoom),
            (galley.size().y + pad_y * 2.0).max(26.0 * zoom),
        );
        annotations.push(NoteLayout {
            node: *idx,
            size: bubble,
            galley,
        });
    }
    // 标签 chip：每个节点的标签横向排在节点下方，尺寸按实际文字排版。
    let mut tags: Vec<TagLayout> = Vec::new();
    for (idx, labels) in &style.tags {
        if labels.is_empty() || hidden.get(*idx).copied().unwrap_or(false) {
            continue;
        }
        let font = FontId::new(
            (style.font_size as f32 * 0.62 * zoom).max(9.0),
            node_font_family(style, 0),
        );
        let mut rects = Vec::with_capacity(labels.len());
        let mut galleys = Vec::with_capacity(labels.len());
        let mut cursor_x = positions[*idx].center.x - positions[*idx].size.x / 2.0;
        let top = positions[*idx].center.y + positions[*idx].size.y / 2.0 + 5.0 * zoom;
        for text in labels {
            let mut job = LayoutJob::default();
            job.append(
                text,
                0.0,
                TextFormat {
                    font_id: font.clone(),
                    color: Color32::PLACEHOLDER,
                    ..Default::default()
                },
            );
            let galley = ui.fonts_mut(|f| f.layout_job(job));
            let w = galley.size().x + 12.0 * zoom;
            let h = galley.size().y + 7.0 * zoom;
            rects.push(Rect::from_min_size(
                Pos2::new(cursor_x, top),
                Vec2::new(w, h),
            ));
            galleys.push(galley);
            cursor_x += w + 4.0 * zoom;
        }
        tags.push(TagLayout {
            node: *idx,
            rects,
            galleys,
        });
    }
    // 汇总所有节点 / 气泡的外接矩形，必要时整体右移 / 下移，避免被画布边缘裁掉。
    let node_rect_at = |i: usize| Rect::from_center_size(positions[i].center, positions[i].size);
    let mut min_x = f32::INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    let mut include = |r: Rect| {
        min_x = min_x.min(r.left());
        min_y = min_y.min(r.top());
        max_x = max_x.max(r.right());
        max_y = max_y.max(r.bottom());
    };
    for node in &positions {
        include(Rect::from_center_size(node.center, node.size));
    }
    for s in &summaries {
        include(summary_rect(
            node_rect_at(s.node),
            s.size,
            sides[s.node],
            zoom,
        ));
    }
    for n in &annotations {
        include(mind_annotation_rect(node_rect_at(n.node), n.size, zoom));
    }
    for t in &tags {
        for r in &t.rects {
            include(*r);
        }
    }
    let dx = (8.0 - min_x).max(0.0);
    let dy = (8.0 - min_y).max(0.0);
    if dx > 0.0 || dy > 0.0 {
        for node in &mut positions {
            node.center += egui::vec2(dx, dy);
        }
        for t in &mut tags {
            for r in &mut t.rects {
                *r = r.translate(egui::vec2(dx, dy));
            }
        }
        max_x += dx;
        max_y += dy;
    }
    size.x = size.x.max(max_x + 16.0);
    size.y = size.y.max(max_y + 16.0);
    let metas = nodes
        .iter()
        .enumerate()
        .map(|(i, n)| {
            // 同侧分支序号沿父链取：一级分支按出现次序，后代继承所属分支。
            let mut branch_slot = 0;
            let mut cur = Some(i);
            while let Some(j) = cur {
                if nodes[j].depth == 1 {
                    branch_slot = (0..j)
                        .filter(|&k| nodes[k].depth == 1 && sides[k] == sides[j])
                        .count();
                    break;
                }
                cur = nodes[j].parent;
            }
            NodeMeta {
                parent: n.parent,
                branch: n.branch,
                line: n.line,
                depth: n.depth,
                side: sides[i],
                branch_slot,
            }
        })
        .collect();
    let layout = Arc::new(MindLayout {
        nodes: positions,
        metas,
        summaries,
        annotations,
        tags,
        marks,
        galleys,
        size,
    });
    ui.data_mut(|d| {
        let entry = d.get_temp_mut_or_default::<MindMapCache>(id);
        entry.source_hash = source_hash;
        entry.layout = Some(layout.clone());
        entry.subtrees = subtrees;
    });
    layout
}
