use crate::prelude::*;
use super::*;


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
    let Some(root) = layout
        .metas
        .iter()
        .position(|n| n.parent.is_none())
    else {
        return;
    };
    if hidden.get(root).copied().unwrap_or(false) || layout.nodes[root].size.x <= 0.0 {
        return;
    }
    let dir = if style.skeleton.fixed_left() { -1.0 } else { 1.0 };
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
    let spine_start = Pos2::new(root_rect.center().x + dir * root_rect.width() / 2.0, spine_y);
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
            .map(|&(x, y)| {
                Pos2::new(
                    spine_end.x + dir * x * tail_w,
                    spine_end.y + y * tail_h,
                )
            })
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
            let tip = Pos2::new(
                spine_end.x + dir * fwd * zoom,
                spine_y + dy * zoom,
            );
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
                r.center().x - galley.size().x / 2.0,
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
                p.circle_stroke(
                    r.center(),
                    radius + 2.0 * zoom,
                    selection_stroke(zoom),
                );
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
        p.rect_filled(r, 6.0 * zoom, style.bg.unwrap_or(Color32::WHITE));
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
