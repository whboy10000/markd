use super::*;
use crate::prelude::*;

/// 鱼骨图的主刺、鱼头 / 鱼尾与多刺短刺，画在连线和节点下面。
pub fn paint_fishbone_decor(
    p: &egui::Painter,
    style: &MindStyle,
    theme: &Theme,
    origin: Pos2,
    layout: &MindLayout,
    hidden: &[bool],
    zoom: f32,
) {
    let Some(root) = layout.metas.iter().position(|n| n.parent.is_none()) else {
        return;
    };
    if hidden.get(root).copied().unwrap_or(false) || layout.nodes[root].size.x <= 0.0 {
        return;
    }
    let dir = if style.skeleton.fixed_left() {
        -1.0
    } else {
        1.0
    };
    let root_rect = Rect::from_center_size(
        origin + layout.nodes[root].center.to_vec2(),
        layout.nodes[root].size,
    );
    let spine_y = root_rect.center().y;
    let mut far_x = root_rect.center().x;
    for (i, node) in layout.nodes.iter().enumerate() {
        if hidden.get(i).copied().unwrap_or(false) || node.size.x <= 0.0 || i == root {
            continue;
        }
        far_x = if dir > 0.0 {
            far_x.max(node.center.x + node.size.x / 2.0)
        } else {
            far_x.min(node.center.x - node.size.x / 2.0)
        };
    }
    let spine_start = Pos2::new(
        root_rect.center().x + dir * root_rect.width() / 2.0,
        spine_y,
    );
    let spine_end = Pos2::new(far_x + dir * 42.0 * zoom, spine_y);
    let accent = theme.accent;
    let fish_fill = fishbone_fish_fill(style);

    if style.skeleton.fishbone_fish() {
        // 鱼头：带嘴部缺口的圆润鱼头，盖在根节点后面。
        let head_w = (root_rect.width() * 1.35 + 70.0 * zoom).max(150.0 * zoom);
        let head_h = (root_rect.height() * 3.0 + 30.0 * zoom).max(150.0 * zoom);
        let c = root_rect.center();
        let pts: Vec<Pos2> = FISHBONE_HEAD_REL
            .iter()
            .map(|&(x, y)| Pos2::new(c.x + dir * x * head_w, c.y + y * head_h))
            .collect();
        paint_fish_fan(p, c, &pts, fish_fill);

        // 鱼尾：左侧连主刺，右侧带 V 形缺口，和头部同色。
        let tail_w = 96.0 * zoom;
        let tail_h = (root_rect.height() * 2.8 + 24.0 * zoom).max(130.0 * zoom);
        let tail: Vec<Pos2> = FISHBONE_TAIL_REL
            .iter()
            .map(|&(x, y)| Pos2::new(spine_end.x + dir * x * tail_w, spine_end.y + y * tail_h))
            .collect();
        paint_fish_fan(p, spine_end, &tail, fish_fill);
    }

    // 主刺：偏暖的金色，和鱼头 / 分支颜色区分开。
    let spine_color = fishbone_spine_color(style);
    p.line_segment(
        [spine_start, spine_end],
        Stroke::new((style.line_width * 1.6).max(1.2) * zoom, spine_color),
    );

    // 多刺：每根主刺上补两段短横刺，视觉上更接近参考图。
    if style.skeleton.fishbone_rib() {
        let bone_color = mix(spine_color, theme.text, 0.25);
        for (i, node) in layout.nodes.iter().enumerate() {
            if i == root
                || hidden.get(i).copied().unwrap_or(false)
                || node.size.x <= 0.0
                || layout.metas[i].depth != 1
            {
                continue;
            }
            let center = origin + node.center.to_vec2();
            let dy = (center.y - spine_y).abs();
            let anchor = Pos2::new(center.x - dir * dy * 0.55, spine_y);
            let end_y = if center.y < spine_y {
                center.y + node.size.y / 2.0
            } else {
                center.y - node.size.y / 2.0
            };
            let end = Pos2::new(center.x, end_y);
            for t in [0.35_f32, 0.6] {
                let pt = anchor + (end - anchor) * t;
                p.line_segment(
                    [pt, pt + egui::vec2(dir * 14.0 * zoom, 0.0)],
                    Stroke::new(1.1 * zoom, bone_color),
                );
            }
        }
    }

    // 手绘尾：尾部补三笔向外扇开的弧线，像手绘的鱼尾。
    if style.skeleton.fishbone_sketch() {
        let color = mix(accent, theme.text, 0.2);
        let base = Pos2::new(spine_end.x - dir * 6.0 * zoom, spine_y);
        for (fwd, dy) in [(26.0_f32, -24.0_f32), (33.0, 0.0), (26.0, 24.0)] {
            let tip = Pos2::new(spine_end.x + dir * fwd * zoom, spine_y + dy * zoom);
            let mid = Pos2::new(
                spine_end.x + dir * (fwd * 0.45) * zoom,
                spine_y + dy * 0.35 * zoom,
            );
            p.add(egui::epaint::QuadraticBezierShape::from_points_stroke(
                [base, mid, tip],
                false,
                Color32::TRANSPARENT,
                Stroke::new(1.5 * zoom, color),
            ));
        }
    }
}

/// 时间轴的 5 种节点样式：经典 / 圆形 / 空心 / 极简 / 手绘。
/// 手绘与经典共用默认节点，只额外画右上角的手绘符号。
#[allow(clippy::too_many_arguments)]
pub fn paint_timeline_node(
    p: &egui::Painter,
    style: &MindStyle,
    theme: &Theme,
    meta: &NodeMeta,
    idx: usize,
    r: Rect,
    galley: &Arc<egui::Galley>,
    zoom: f32,
    selected: bool,
    hide_text: bool,
    mark_w: f32,
) {
    let branch = style
        .theme
        .color(meta.branch, mind_palette_color(theme, meta.branch));
    // 时间轴的中心主题统一用暖色实底，和参考效果图一致。
    let root_color = style.theme.color(1, mind_palette_color(theme, 1));
    let draw_text = |color: Color32| {
        if hide_text {
            return;
        }
        p.galley(
            Pos2::new(
                r.center().x - galley.size().x / 2.0 + mark_w * 0.5,
                r.center().y - galley.size().y / 2.0,
            ),
            galley.clone(),
            color,
        );
    };
    if style.skeleton.timeline_text() {
        // 极简：不画节点底框，中心主题下方补一条短红线。
        if selected {
            p.rect_stroke(
                r.expand(2.0 * zoom),
                4.0 * zoom,
                selection_stroke(zoom),
                egui::StrokeKind::Inside,
            );
        }
        draw_text(style.text_color.unwrap_or(theme.text));
        if meta.depth == 0 {
            let y = r.bottom() - 7.0 * zoom;
            let w = (galley.size().x * 0.62).max(36.0 * zoom);
            p.line_segment(
                [
                    Pos2::new(r.left() + 4.0 * zoom, y),
                    Pos2::new(r.left() + 4.0 * zoom + w, y),
                ],
                Stroke::new(2.6 * zoom, Color32::from_rgb(193, 66, 54)),
            );
        }
        return;
    }
    if style.skeleton.timeline_circle() {
        if meta.depth == 0 {
            p.rect_filled(r, 6.0 * zoom, root_color);
            if selected {
                p.rect_stroke(
                    r.expand(2.0 * zoom),
                    8.0 * zoom,
                    selection_stroke(zoom),
                    egui::StrokeKind::Inside,
                );
            }
            draw_text(contrast_text(root_color));
        } else if meta.depth == 1 {
            let radius = (r.width().max(r.height()) * 0.5).max(28.0 * zoom);
            p.circle_filled(r.center(), radius, branch);
            if selected {
                p.circle_stroke(r.center(), radius + 2.0 * zoom, selection_stroke(zoom));
            }
            draw_text(contrast_text(branch));
        } else {
            if selected {
                p.rect_stroke(
                    r.expand(2.0 * zoom),
                    4.0 * zoom,
                    selection_stroke(zoom),
                    egui::StrokeKind::Inside,
                );
            }
            draw_text(style.text_color.unwrap_or(theme.text));
        }
        return;
    }
    if style.skeleton.timeline_outline() {
        p.rect_filled(r, 6.0 * zoom, style.canvas_color());
        p.rect_stroke(
            r,
            6.0 * zoom,
            Stroke::new(
                (1.6 * zoom).max(1.0),
                if selected {
                    SELECTION_BLUE
                } else if meta.depth == 0 {
                    root_color
                } else {
                    branch
                },
            ),
            egui::StrokeKind::Inside,
        );
        draw_text(
            style
                .text_color
                .unwrap_or_else(|| mix(theme.text, branch, 0.35)),
        );
        return;
    }
    // 经典 / 手绘：中心主题与一级主题用实色卡片，深层沿用默认白卡片。
    if meta.depth <= 1 {
        let fill = if meta.depth == 0 { root_color } else { branch };
        p.rect_filled(r, 6.0 * zoom, fill);
        if selected {
            p.rect_stroke(
                r.expand(2.0 * zoom),
                8.0 * zoom,
                selection_stroke(zoom),
                egui::StrokeKind::Inside,
            );
        }
        draw_text(contrast_text(fill));
        return;
    }
    // 经典 / 手绘：沿用默认卡片节点。
    let visual = node_paint(style, theme, meta, idx);
    paint_node_shape(p, style, theme, &visual, r, meta.depth, zoom, selected);
    draw_text(visual.text);
}

/// 树形图固定用陶土配色（中心深红 #B9503E、分支绿 #608A7B / 橙 #D88561），
/// 与 MindMaster 的树形效果图一致；`raw_color` 保留未经收敛的原始色值。
/// 用户显式选了彩虹或自定义配色时才跟随用户设置。
pub fn tree_branch_color(style: &MindStyle, theme: &Theme, branch: usize) -> Color32 {
    let _ = style;
    // 始终固定陶土原始色，不受 rainbow 默认值影响：树形图的效果图就是这套配色。
    // style.line 由调用方（连线）单独判断，这里只负责节点 / 分支的固定色。
    // 效果图的三个主色是陶土板第 0/1/3 段：中心深红、分支绿、分支橙。
    // 跳过第 2 段姜黄，让第二个分支呈橙色而不是黄色。
    let slot = match branch {
        0 => 0,
        1 => 1,
        n if n >= 2 => 3,
        _ => branch,
    };
    MindThemeKind::Terracotta.raw_color(slot, mind_palette_color(theme, slot))
}

/// 树形图节点颜色：中心取分支 0，其余按分支取色。
pub fn tree_node_color(
    style: &MindStyle,
    theme: &Theme,
    meta: &NodeMeta,
    branch_of: usize,
) -> Color32 {
    let _ = meta;
    tree_branch_color(style, theme, branch_of)
}

/// 六种树形骨架的节点绘制：实色卡片 / 文字横线 / 偏移双框 / 空心框 / 中心实色 / 手绘笔刷。
#[allow(clippy::too_many_arguments)]
pub fn paint_tree_node(
    p: &egui::Painter,
    style: &MindStyle,
    theme: &Theme,
    meta: &NodeMeta,
    r: Rect,
    galley: &Arc<egui::Galley>,
    zoom: f32,
    selected: bool,
    hide_text: bool,
    mark_w: f32,
) {
    let skeleton = style.skeleton;
    let color = tree_node_color(style, theme, meta, meta.branch);
    let canvas = style.canvas_color();
    let light = if canvas.r() > 128 {
        mix(color, Color32::WHITE, 0.82)
    } else {
        mix(color, canvas, 0.55)
    };
    let radius = (6.0 * zoom).min(r.height() / 2.0);
    let draw_text = |color: Color32| {
        if hide_text {
            return;
        }
        p.galley(
            Pos2::new(
                r.center().x - galley.size().x / 2.0 + mark_w * 0.5,
                r.center().y - galley.size().y / 2.0,
            ),
            galley.clone(),
            color,
        );
    };
    let selection = |p: &egui::Painter| {
        if selected {
            p.rect_stroke(
                r.expand(2.0 * zoom),
                radius + 2.0 * zoom,
                selection_stroke(zoom),
                egui::StrokeKind::Inside,
            );
        }
    };
    match skeleton {
        MindSkeleton::TreeRight => {
            // 实色卡片：中心/一级分支实色，二级浅色底 + 深色字。
            let fill = if meta.depth >= 2 { light } else { color };
            p.rect_filled(r, radius, fill);
            selection(p);
            draw_text(basic_text_on(fill));
        }
        MindSkeleton::TreeLeft => {
            // 文字 + 下方横线：没有任何框，中心双横线，分支/子节点单横线。
            selection(p);
            draw_text(style.text_color.unwrap_or(theme.text));
            if !hide_text {
                let w = (galley.size().x * 0.9).max(28.0 * zoom);
                let x0 = r.center().x - w / 2.0;
                let rule_w = (2.0 * zoom).max(1.0);
                let lines: Vec<f32> = if meta.depth == 0 {
                    vec![0.0, 5.0 * zoom]
                } else {
                    vec![0.0]
                };
                for dy in lines {
                    let y = r.bottom() - 5.0 * zoom + dy;
                    p.line_segment(
                        [Pos2::new(x0, y), Pos2::new(x0 + w, y)],
                        Stroke::new(rule_w, color),
                    );
                }
            }
        }
        MindSkeleton::TreeDown => {
            // 中心与一级分支：实色块 + 右下偏移的空心边框；二级只有文字 + 横线。
            if meta.depth <= 1 {
                let shift = (4.0 * zoom).min(6.0);
                p.rect_stroke(
                    r.translate(egui::vec2(shift, shift)),
                    radius,
                    Stroke::new((1.4 * zoom).max(1.0), color),
                    egui::StrokeKind::Inside,
                );
                p.rect_filled(r, radius, color);
            } else {
                // 二级：文字 + 横线，与文字样式一致但横线取自分支色。
                draw_text(style.text_color.unwrap_or(theme.text));
                let w = (galley.size().x * 0.9).max(28.0 * zoom);
                let x0 = r.center().x - w / 2.0;
                let y = r.bottom() - 3.0 * zoom;
                p.line_segment(
                    [Pos2::new(x0, y), Pos2::new(x0 + w, y)],
                    Stroke::new((1.6 * zoom).max(1.0), color),
                );
            }
            selection(p);
            if meta.depth <= 1 {
                draw_text(basic_text_on(color));
            }
        }
        MindSkeleton::TreeUp => {
            // 空心圆角框：中心与分支深描边，子节点稍细。
            let w = if meta.depth == 0 {
                (1.8 * zoom).max(1.0)
            } else {
                (1.4 * zoom).max(1.0)
            };
            p.rect_filled(r, radius, canvas);
            p.rect_stroke(r, radius, Stroke::new(w, color), egui::StrokeKind::Inside);
            selection(p);
            draw_text(
                style
                    .text_color
                    .unwrap_or_else(|| mix(theme.text, color, 0.25)),
            );
        }
        MindSkeleton::TreeBoth => {
            // 中心与一级分支实色，二级文字 + 短横线。
            if meta.depth <= 1 {
                p.rect_filled(r, radius, color);
                selection(p);
                draw_text(basic_text_on(color));
            } else {
                selection(p);
                draw_text(style.text_color.unwrap_or(theme.text));
                let w = (galley.size().x * 0.8).max(24.0 * zoom);
                let x0 = r.center().x - w / 2.0;
                let y = r.bottom() - 3.0 * zoom;
                p.line_segment(
                    [Pos2::new(x0, y), Pos2::new(x0 + w, y)],
                    Stroke::new((1.4 * zoom).max(1.0), color),
                );
            }
        }
        MindSkeleton::TreeFan => {
            // 手绘笔刷块：中心与一级分支用抖动轮廓，二级文字 + 短横线。
            if meta.depth <= 1 {
                let pts = tree_brush_rect(r);
                p.add(egui::Shape::convex_polygon(pts, color, Stroke::NONE));
                selection(p);
                draw_text(basic_text_on(color));
            } else {
                selection(p);
                draw_text(style.text_color.unwrap_or(theme.text));
                let w = (galley.size().x * 0.8).max(24.0 * zoom);
                let x0 = r.center().x - w / 2.0;
                let y = r.bottom() - 3.0 * zoom;
                p.line_segment(
                    [Pos2::new(x0, y), Pos2::new(x0 + w, y)],
                    Stroke::new((1.4 * zoom).max(1.0), color),
                );
            }
        }
        _ => unreachable!("paint_tree_node 只处理树形骨架"),
    }
}

/// 树形表格格子样式：与相邻格子无缝拼接，边框由每个格子自己画一圈。
#[allow(clippy::too_many_arguments)]
pub fn paint_tree_table_node(
    p: &egui::Painter,
    style: &MindStyle,
    theme: &Theme,
    meta: &NodeMeta,
    r: Rect,
    galley: &Arc<egui::Galley>,
    zoom: f32,
    selected: bool,
    hide_text: bool,
    mark_w: f32,
) {
    let sketch = style.skeleton.tree_table_sketch();
    let top = style.skeleton.tree_table_top();
    let color = tree_branch_color(style, theme, meta.branch);
    let red = MindThemeKind::Terracotta.raw_color(0, color);
    let green = MindThemeKind::Terracotta.raw_color(1, color);
    let yellow = MindThemeKind::Terracotta.raw_color(2, color);
    let orange = MindThemeKind::Terracotta.raw_color(3, color);
    let pale_green = MindThemeKind::Terracotta.raw_color(4, color);
    let (fill, border, text) = if sketch {
        if meta.depth == 0 {
            (
                Color32::from_rgb(18, 18, 18),
                Color32::BLACK,
                Color32::WHITE,
            )
        } else {
            (Color32::WHITE, Color32::BLACK, Color32::BLACK)
        }
    } else if top {
        // 彩色实心表格：中心深红，一级分支按序取色，细分主题浅色。
        match meta.depth {
            0 => (red, red, Color32::WHITE),
            1 => (
                match meta.branch {
                    1 => green,
                    2 => yellow,
                    3 => orange,
                    4 => pale_green,
                    _ => color,
                },
                red,
                Color32::WHITE,
            ),
            // 细分主题：白底 + 红字，边框由外层统一画深红。
            _ => (Color32::WHITE, red, red),
        }
    } else {
        // 黑白线框表格：白底黑线，细分主题红字。
        (Color32::WHITE, Color32::BLACK, Color32::BLACK)
    };
    let text_color = if hide_text {
        text
    } else if meta.depth >= 2 && (!top || sketch) {
        // 细分主题统一红字：黑白版和手绘版都如此。
        red
    } else {
        text
    };
    if sketch && meta.depth == 0 {
        // 黑板刷：整格黑底 + 几道横向手绘留白。
        p.rect_filled(r, 0.0, fill);
        for k in 0..9 {
            let y = r.min.y + r.height() * (k as f32 + 0.5) / 9.0;
            let wobble = ((k as f32 * 2.7).sin() * 1.5) * zoom;
            p.line_segment(
                [
                    Pos2::new(r.left() + 2.0 * zoom, y + wobble),
                    Pos2::new(r.right() - 2.0 * zoom, y - wobble),
                ],
                Stroke::new(0.7 * zoom, Color32::from_white_alpha(70)),
            );
        }
    } else {
        p.rect_filled(r, 0.0, fill);
    }
    let stroke_w = (1.2 * zoom).max(1.0);
    if sketch {
        // 手绘边框：每条边轻微抖动。
        let pts = tree_table_brush_rect(r);
        p.add(egui::Shape::line(
            {
                let mut v = pts;
                v.push(v[0]);
                v
            },
            Stroke::new(stroke_w, border),
        ));
    } else {
        p.rect_stroke(
            r,
            0.0,
            Stroke::new(stroke_w, border),
            egui::StrokeKind::Inside,
        );
    }
    if selected {
        p.rect_stroke(
            r.expand(2.0 * zoom),
            0.0,
            selection_stroke(zoom),
            egui::StrokeKind::Inside,
        );
    }
    if hide_text {
        return;
    }
    let g = galley.clone();
    p.galley(
        Pos2::new(
            r.center().x - g.size().x / 2.0 + mark_w * 0.5,
            r.center().y - g.size().y / 2.0,
        ),
        g,
        text_color,
    );
}

/// 矩阵图的连线/边框几何：表格格子边框 + 细分主题的花括号或方框树形。
/// 画布与 SVG 共用同一份描述，避免两处口径漂移。
#[derive(Clone, Debug)]
pub enum MatrixShape {
    /// 实心矩形块（如彩色版左上角空格）。
    Filled(Rect, Color32),
    /// 矩形边框（格子）。
    Rect(Rect, Color32, f32),
    /// 折线段（花括号 / 树形连线）。
    Line(Vec<Pos2>, Color32, f32),
}

/// 生成矩阵图的所有表格边框与细分连线。
#[allow(clippy::too_many_arguments)]
pub fn matrix_shapes(
    style: &MindStyle,
    _theme: &Theme,
    origin: Pos2,
    layout: &MindLayout,
    hidden: &[bool],
    zoom: f32,
) -> Vec<MatrixShape> {
    let mut out = Vec::new();
    let Some(kind) = style.skeleton.matrix_style() else {
        return out;
    };
    let node_rect = |i: usize| -> Rect {
        Rect::from_center_size(
            origin + layout.nodes[i].center.to_vec2(),
            layout.nodes[i].size,
        )
    };
    let black = Color32::from_rgb(28, 28, 28);
    let red = MindThemeKind::Terracotta.raw_color(0, black);
    let bw = (1.2 * zoom).max(1.0);
    // 1) 表格网格线：中心整行框 + 列头行 + 行头列 + 数据格，全部按节点坐标推导。
    let root_r = node_rect(0);
    if kind.transposed() {
        // 彩色版左上角空格填深色，与参考图一致。
        let first_col = layout
            .metas
            .iter()
            .enumerate()
            .filter(|(_, n)| n.depth == 1)
            .map(|(i, _)| node_rect(i))
            .min_by(|a, b| {
                a.min
                    .x
                    .partial_cmp(&b.min.x)
                    .unwrap_or(std::cmp::Ordering::Equal)
            });
        if let Some(c) = first_col {
            out.push(MatrixShape::Filled(
                Rect::from_min_max(
                    Pos2::new(root_r.min.x, c.min.y),
                    Pos2::new(c.min.x, c.max.y),
                ),
                Color32::from_rgb(28, 28, 28),
            ));
        }
    }
    let total_right = root_r.right();
    let total_bottom = layout
        .metas
        .iter()
        .enumerate()
        .filter(|(_, n)| n.depth == 1)
        .map(|(i, _)| node_rect(i).bottom())
        .fold(f32::NEG_INFINITY, f32::max);
    // 外框 + 中心行下边。
    out.push(MatrixShape::Line(
        vec![root_r.min, Pos2::new(total_right, root_r.min.y)],
        black,
        bw,
    ));
    out.push(MatrixShape::Line(
        vec![
            Pos2::new(root_r.min.x, root_r.bottom()),
            Pos2::new(total_right, root_r.bottom()),
        ],
        black,
        bw,
    ));
    out.push(MatrixShape::Line(
        vec![
            Pos2::new(root_r.min.x, root_r.min.y),
            Pos2::new(root_r.min.x, total_bottom),
        ],
        black,
        bw,
    ));
    out.push(MatrixShape::Line(
        vec![
            Pos2::new(total_right, root_r.min.y),
            Pos2::new(total_right, total_bottom),
        ],
        black,
        bw,
    ));
    out.push(MatrixShape::Line(
        vec![
            Pos2::new(root_r.min.x, total_bottom),
            Pos2::new(total_right, total_bottom),
        ],
        black,
        bw,
    ));
    // 列头/行头节点的格子边框（depth1 / depth2）。
    for (i, n) in layout.metas.iter().enumerate() {
        if hidden[i] || n.depth > 2 || i == 0 {
            continue;
        }
        let r = node_rect(i);
        if r.width() <= 0.0 || r.height() <= 0.0 {
            continue;
        }
        out.push(MatrixShape::Rect(r, black, bw));
    }
    // 数据格区域：按表头列与行头行推导每个格子的矩形边框。
    let mut cols: Vec<(f32, f32)> = layout
        .metas
        .iter()
        .enumerate()
        .filter(|(_, n)| n.depth == 1 || n.depth == 2)
        .map(|(i, _)| {
            let r = node_rect(i);
            (r.min.x, r.max.x)
        })
        .filter(|(a, b)| *a > root_r.min.x + 1.0 && *b <= total_right + 1.0)
        .collect();
    cols.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    cols.dedup_by(|a, b| (a.0 - b.0).abs() < 1.0);
    let mut rows: Vec<(f32, f32)> = layout
        .metas
        .iter()
        .enumerate()
        .filter(|(_, n)| n.depth == 1 || n.depth == 2)
        .map(|(i, _)| {
            let r = node_rect(i);
            (r.min.y, r.max.y)
        })
        .filter(|(a, b)| *a > root_r.bottom() + 1.0 && *b <= total_bottom + 1.0)
        .collect();
    rows.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    rows.dedup_by(|a, b| (a.0 - b.0).abs() < 1.0);
    for &(x0, x1) in &cols {
        out.push(MatrixShape::Line(
            vec![Pos2::new(x0, root_r.bottom()), Pos2::new(x0, total_bottom)],
            black,
            bw,
        ));
        let _ = x1;
    }
    for &(y0, y1) in &rows {
        out.push(MatrixShape::Line(
            vec![Pos2::new(root_r.min.x, y0), Pos2::new(total_right, y0)],
            black,
            bw,
        ));
        let _ = y1;
    }
    // 方框树形的细分节点画红框。
    for (i, n) in layout.metas.iter().enumerate() {
        if hidden[i] || n.depth < 3 || !kind.card_subnodes() {
            continue;
        }
        let r = node_rect(i);
        if r.width() > 0.0 {
            out.push(MatrixShape::Rect(r, red, bw));
        }
    }
    // 2) 细分连线：每个深度3的细分组，连到它的深度4叶子。
    for (i, n) in layout.metas.iter().enumerate() {
        if hidden[i] || n.depth != 3 {
            continue;
        }
        let leaves: Vec<usize> = (0..layout.metas.len())
            .filter(|&j| !hidden[j] && layout.metas[j].parent == Some(i))
            .collect();
        if leaves.is_empty() {
            continue;
        }
        let group_r = node_rect(i);
        if kind.card_subnodes() {
            // 方框树形：父框底边中点 → 竖直 → 水平横梁 → 各子框顶边中点。
            let top = group_r.bottom();
            let bottom = leaves
                .iter()
                .map(|&j| node_rect(j).top())
                .fold(f32::NEG_INFINITY, f32::max);
            let mid = (top + bottom) / 2.0;
            let x = group_r.center().x;
            out.push(MatrixShape::Line(
                vec![Pos2::new(x, top), Pos2::new(x, mid)],
                red,
                bw,
            ));
            let first_x = node_rect(leaves[0]).center().x;
            let last_x = node_rect(leaves[leaves.len() - 1]).center().x;
            out.push(MatrixShape::Line(
                vec![Pos2::new(first_x, mid), Pos2::new(last_x, mid)],
                red,
                bw,
            ));
            for &j in &leaves {
                let jr = node_rect(j);
                out.push(MatrixShape::Line(
                    vec![
                        Pos2::new(jr.center().x, mid),
                        Pos2::new(jr.center().x, jr.top()),
                    ],
                    red,
                    bw,
                ));
            }
        } else {
            // 花括号「{」：尖贴在细分组右侧，上下两条弧向右张开到叶子。
            let tip = group_r.right();
            let mut ys: Vec<f32> = leaves.iter().map(|&j| node_rect(j).center().y).collect();
            ys.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
            let top = ys[0];
            let bot = ys[ys.len() - 1];
            let cusp = (top + bot) / 2.0;
            let leaf_left = leaves
                .iter()
                .map(|&j| node_rect(j).left())
                .fold(f32::INFINITY, f32::min);
            // 弧线最左点（尖）在 tip，最右端在叶子左缘：中间向右鼓出。
            let arm_x = leaf_left - 4.0 * zoom;
            let bend = (tip + arm_x) / 2.0;
            let bezier = |from: Pos2, ctrl: Pos2, to: Pos2| -> Vec<Pos2> {
                (0..=14)
                    .map(|k| {
                        let t = k as f32 / 14.0;
                        let u = 1.0 - t;
                        Pos2::new(
                            u * u * from.x + 2.0 * u * t * ctrl.x + t * t * to.x,
                            u * u * from.y + 2.0 * u * t * ctrl.y + t * t * to.y,
                        )
                    })
                    .collect()
            };
            out.push(MatrixShape::Line(
                bezier(
                    Pos2::new(arm_x, top),
                    Pos2::new(bend, top),
                    Pos2::new(tip, cusp),
                ),
                red,
                bw,
            ));
            out.push(MatrixShape::Line(
                bezier(
                    Pos2::new(tip, cusp),
                    Pos2::new(bend, bot),
                    Pos2::new(arm_x, bot),
                ),
                red,
                bw,
            ));
            // 组名到花括号尖的短横线。
            out.push(MatrixShape::Line(
                vec![Pos2::new(group_r.right(), cusp), Pos2::new(tip, cusp)],
                red,
                bw,
            ));
        }
    }
    out
}

/// 矩阵图节点样式：彩色版中心黑底白字、表头彩色块；其余白底黑字。
pub fn paint_matrix_node(
    p: &egui::Painter,
    style: &MindStyle,
    _theme: &Theme,
    meta: &NodeMeta,
    r: Rect,
    galley: &Arc<egui::Galley>,
    zoom: f32,
    selected: bool,
    hide_text: bool,
    mark_w: f32,
) {
    let Some(kind) = style.skeleton.matrix_style() else {
        return;
    };
    let red = MindThemeKind::Terracotta.raw_color(0, Color32::WHITE);
    let green = MindThemeKind::Terracotta.raw_color(1, Color32::WHITE);
    let yellow = MindThemeKind::Terracotta.raw_color(2, Color32::WHITE);
    let orange = MindThemeKind::Terracotta.raw_color(3, Color32::WHITE);
    let (fill, text) = if kind.transposed() {
        match meta.depth {
            0 => (Color32::from_rgb(12, 12, 12), Color32::WHITE),
            1 => (
                match meta.branch {
                    1 => red,
                    2 => orange,
                    3 => green,
                    _ => yellow,
                },
                Color32::BLACK,
            ),
            2 => (Color32::from_rgb(28, 28, 28), Color32::WHITE),
            _ => (Color32::WHITE, red),
        }
    } else if meta.depth >= 3 {
        (Color32::WHITE, red)
    } else {
        (Color32::WHITE, Color32::BLACK)
    };
    // 矩阵格子的边框由 matrix_shapes 统一画，这里只填色 + 写文字。
    p.rect_filled(r, 0.0, fill);
    if selected {
        p.rect_stroke(
            r.expand(2.0 * zoom),
            0.0,
            selection_stroke(zoom),
            egui::StrokeKind::Inside,
        );
    }
    if !hide_text {
        let g = galley.clone();
        p.galley(
            Pos2::new(
                r.center().x - g.size().x / 2.0 + mark_w * 0.5,
                r.center().y - g.size().y / 2.0,
            ),
            g,
            text,
        );
    }
}

/// 圆形图图元：画布与 SVG 共用同一份几何描述。
#[derive(Clone, Debug)]
pub enum CircleShape {
    /// 实心圆（中心、气泡、圆点）。
    Disc(Pos2, f32, Color32, Option<(Color32, f32)>),
    /// 圆环描边（圆形图外框）。
    Ring(Pos2, f32, Color32, f32),
    /// 实心多边形（扇形扇区）。
    Sector(Vec<Pos2>, Color32),
    /// 直线段（气泡连线）。
    Line(Pos2, Pos2, Color32, f32),
}

/// 生成圆形图的全部图元（不含文字，文字由节点绘制流程处理）。
pub fn circle_shapes(
    style: &MindStyle,
    origin: Pos2,
    layout: &MindLayout,
    hidden: &[bool],
    zoom: f32,
) -> Vec<CircleShape> {
    let mut out = Vec::new();
    let Some(kind) = style.skeleton.circle_style() else {
        return out;
    };
    let c = |i: usize| origin + layout.nodes[i].center.to_vec2();
    let branches: Vec<usize> = (0..layout.metas.len())
        .filter(|&i| !hidden[i] && layout.metas[i].parent == Some(0))
        .collect();
    if branches.is_empty() {
        return out;
    }
    let n = branches.len();
    match kind {
        CircleStyle::Fan => {
            let root = c(0);
            let outer = layout.nodes[0].size.x / 2.0 / 1.05;
            let inner = outer * 0.55;
            // 中心白圆（带淡灰描边）。
            out.push(CircleShape::Disc(
                root,
                inner,
                Color32::WHITE,
                Some((Color32::from_rgb(224, 224, 224), (1.5 * zoom).max(1.0))),
            ));
            // 每个扇区：按分支顺序顺时针均分，留 1 度白缝。
            let gap = 0.018_f32;
            for (k, &b) in branches.iter().enumerate() {
                let a0 = -std::f32::consts::FRAC_PI_2
                    + std::f32::consts::TAU * k as f32 / n as f32
                    + gap;
                let a1 = -std::f32::consts::FRAC_PI_2
                    + std::f32::consts::TAU * (k + 1) as f32 / n as f32
                    - gap;
                let steps = 10;
                let mut pts = Vec::with_capacity(steps * 2 + 2);
                for j in 0..=steps {
                    let a = a0 + (a1 - a0) * j as f32 / steps as f32;
                    pts.push(Pos2::new(
                        root.x + a.cos() * outer,
                        root.y + a.sin() * outer,
                    ));
                }
                for j in (0..=steps).rev() {
                    let a = a0 + (a1 - a0) * j as f32 / steps as f32;
                    pts.push(Pos2::new(
                        root.x + a.cos() * inner,
                        root.y + a.sin() * inner,
                    ));
                }
                out.push(CircleShape::Sector(
                    pts,
                    circle_color(style, layout.metas[b].branch),
                ));
            }
        }
        CircleStyle::Circle => {
            // 粉色外圆：半径由节点包围盒决定。
            let mut max_r = 0.0_f32;
            for &b in &branches {
                let cb = c(b);
                let r = (cb - c(0)).length() + layout.nodes[b].size.x / 2.0;
                max_r = max_r.max(r);
            }
            out.push(CircleShape::Ring(
                c(0),
                max_r * 1.08,
                Color32::from_rgb(255, 0, 159),
                (2.0 * zoom).max(1.2),
            ));
            // 各圆点：按索引取色（不受 branch 影响，保证 10 色顺序）。
            for (k, &b) in branches.iter().enumerate() {
                out.push(CircleShape::Disc(
                    c(b),
                    layout.nodes[b].size.x / 2.0,
                    circle_color(style, k + 1),
                    None,
                ));
            }
        }
        CircleStyle::Bubble => {
            let root = c(0);
            let center_r = layout.nodes[0].size.x / 2.0;
            // 中心白圆 + 淡灰描边。
            out.push(CircleShape::Disc(
                root,
                center_r,
                Color32::WHITE,
                Some((Color32::from_rgb(225, 225, 225), (2.0 * zoom).max(1.0))),
            ));
            for (k, &b) in branches.iter().enumerate() {
                let cb = c(b);
                let r = layout.nodes[b].size.x / 2.0;
                let color = circle_color(style, k + 1);
                // 短直线：从中心圆边缘指向气泡边缘。
                let dir = cb - root;
                let len = dir.length();
                if len > 1.0 {
                    let u = dir / len;
                    out.push(CircleShape::Line(
                        root + u * (center_r - 2.0 * zoom),
                        cb - u * (r * 0.82),
                        color,
                        (3.5 * zoom).max(2.0),
                    ));
                }
                out.push(CircleShape::Disc(cb, r, color, None));
            }
        }
    }
    out
}

/// 圆形图节点文字：中心深色，分支白色；圆形图没有中心文字。
pub fn paint_circle_node(
    p: &egui::Painter,
    style: &MindStyle,
    meta: &NodeMeta,
    r: Rect,
    galley: &Arc<egui::Galley>,
    zoom: f32,
    selected: bool,
    hide_text: bool,
    mark_w: f32,
) {
    let Some(kind) = style.skeleton.circle_style() else {
        return;
    };
    if kind == CircleStyle::Circle && meta.depth == 0 {
        return; // 圆形图无中心节点。
    }
    let text = if meta.depth == 0 {
        Color32::from_rgb(60, 60, 60)
    } else {
        Color32::WHITE
    };
    if selected {
        p.circle_stroke(
            r.center(),
            r.width() / 2.0 + 2.0 * zoom,
            selection_stroke(zoom),
        );
    }
    if !hide_text {
        let g = galley.clone();
        p.galley(
            Pos2::new(
                r.center().x - g.size().x / 2.0 + mark_w * 0.5,
                r.center().y - g.size().y / 2.0,
            ),
            g,
            text,
        );
    }
}

/// 圆形图字号：中心稍大，分支随环上可用空间收缩。
pub fn circle_font_scale(style: &MindStyle, depth: usize) -> f32 {
    let base = node_font_scale(depth);
    if style.skeleton.is_circle() {
        if depth == 0 { base } else { base * 0.86 }
    } else {
        base
    }
}
