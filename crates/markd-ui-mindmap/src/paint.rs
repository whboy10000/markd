use super::*;
use crate::marks::{MARK_SIZE, MarkShape, mark_shapes};
use crate::prelude::*;

/// 折叠徽标文字：有子节点时显示数量，空分支仍显示「+」。
pub(crate) fn collapse_badge_label(count: usize) -> String {
    if count == 0 {
        "+".to_string()
    } else {
        count.to_string()
    }
}

/// 在所有骨架的节点专用绘制之前调用：标记是矢量图形，与骨架无关。
/// 标记位置固定在节点框左侧，文字由各骨架绘制时按 mark_w 右移。
fn paint_node_mark(
    p: &egui::Painter,
    layout: &MindLayout,
    i: usize,
    r: Rect,
    zoom: f32,
    depth: usize,
) -> f32 {
    let Some(glyph) = &layout.marks[i] else {
        return 0.0;
    };
    let mark_w = (MARK_SIZE + 4.0) * zoom;
    let mc = Pos2::new(
        r.left() + (node_padding(depth, zoom).0 * 0.5).max(6.0 * zoom) + MARK_SIZE * 0.5 * zoom,
        r.center().y,
    );
    for shape in mark_shapes(glyph, mc, zoom) {
        match shape {
            MarkShape::Disc(c, rad, col) => {
                p.circle_filled(c, rad, col);
            }
            MarkShape::Ring(c, rad, col, w) => {
                p.circle_stroke(c, rad, Stroke::new(w, col));
            }
            MarkShape::Sector(pts, col) => {
                p.add(egui::Shape::convex_polygon(pts, col, Stroke::NONE));
            }
            MarkShape::Text(c, text, size, col) => {
                p.text(
                    c,
                    egui::Align2::CENTER_CENTER,
                    text,
                    FontId::proportional(size),
                    col,
                );
            }
            MarkShape::Line(pts, col, w) => {
                p.add(egui::Shape::line(pts, Stroke::new(w, col)));
            }
            MarkShape::RiPoly(polys, col) => {
                for poly in polys {
                    if poly.len() >= 3 {
                        p.add(egui::Shape::convex_polygon(poly, col, Stroke::NONE));
                    }
                }
            }
        }
    }
    mark_w
}

pub fn paint_mindmap(
    ui: &mut egui::Ui,
    code: &str,
    theme: &Theme,
    style: &MindStyle,
    selected_line: Option<usize>,
    select_all: bool,
    pick: bool,
    zoom: f32,
    viewport_h: Option<f32>,
    editing_line: Option<usize>,
) -> MindCanvasOut {
    let layout = cached_layout(ui, code, theme, style, zoom);
    if layout.nodes.is_empty() {
        return MindCanvasOut::empty(raw_code(ui, code, theme));
    }
    let avail = ui.available_size();
    let avail_h = viewport_h.unwrap_or(avail.y);
    let editing = viewport_h.is_some();
    // 编辑画布：内容四周留出固定边距，保证上下左右都有滚动空间，
    // 中心主题也能通过纵向平移真正上下拖动。
    const EDITOR_PAD: f32 = 400.0;
    let tree_w = layout.size.x.max(280.0);
    let tree_h = layout.size.y.max(160.0);
    let (w, h, tree_pad_x, tree_pad_y, pad_x, tree_shift_x) = if editing {
        // 内容始终比视口大一圈：左右可滚动，中心主题也有上下拖动空间。
        let w = (tree_w + EDITOR_PAD * 2.0).max(avail.x + EDITOR_PAD * 2.0);
        let h = (tree_h + EDITOR_PAD * 2.0).max(avail_h + EDITOR_PAD * 2.0);
        (w, h, (w - tree_w) * 0.5, (h - tree_h) * 0.5, 0.0, 0.0)
    } else {
        let w = tree_w.min(avail.x.max(280.0));
        let h = tree_h;
        // 文档里的思维导图块只做水平居中，不再按剩余高度做垂直居中。
        // 之前把 pad_x/pad_y 都当成垂直留白塞进上方，导致图被推到页面下方一大截。
        let pad_x = (avail.x - w).max(0.0) * 0.5;
        // 布局框是以中心主题为原点对称撑开的：单侧布局时内容会整体偏在右（或左）半边。
        // 内容能完整放下时，按内容包围盒把绘制原点回正，让整张图在块里真正居中。
        let (cx_min, cx_max) = layout.nodes.iter().filter(|n| n.size.x > 0.0).fold(
            (f32::INFINITY, f32::NEG_INFINITY),
            |(lo, hi), n| {
                (
                    (n.center.x - n.size.x / 2.0).min(lo),
                    (n.center.x + n.size.x / 2.0).max(hi),
                )
            },
        );
        let tree_shift_x = if w + 0.5 >= tree_w && cx_min.is_finite() {
            (cx_min + cx_max) * 0.5 - w * 0.5
        } else {
            0.0
        };
        (w, h, 0.0, 0.0, pad_x, tree_shift_x)
    };
    let sense = if pick {
        Sense::click_and_drag()
    } else {
        Sense::click()
    };
    let (rect, resp) = if pad_x > 0.0 {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.add_space(pad_x);
            ui.allocate_exact_size(Vec2::new(w, h), sense)
        })
        .inner
    } else {
        ui.allocate_exact_size(Vec2::new(w, h), sense)
    };
    let origin = rect.min + egui::vec2(tree_pad_x + tree_shift_x, tree_pad_y);
    // 编辑器的拖动/命中都以树所在区域为坐标原点，留白只用于滚动，不参与节点坐标。
    let tree_rect = Rect::from_min_size(
        origin,
        egui::vec2(w - tree_pad_x * 2.0, h - tree_pad_y * 2.0),
    );
    let watermark = {
        let text = style.watermark.trim();
        if text.is_empty() {
            None
        } else {
            let size = (style.font_size as f32 * 3.0 * zoom).clamp(24.0, 160.0);
            let color = style
                .text_color
                .unwrap_or_else(|| mind_text_color(style.bg, theme.dim));
            let galley = ui.ctx().fonts_mut(|f| {
                f.layout(
                    text.to_string(),
                    FontId::proportional(size),
                    Color32::PLACEHOLDER,
                    f32::INFINITY,
                )
            });
            Some((galley, color))
        }
    };
    let p = ui.painter();
    let hidden = hidden_nodes(style, &layout.metas);
    let mut badge_hits: Vec<(usize, Rect)> = Vec::new();
    let bg_tex = style
        .bg_image
        .as_deref()
        .filter(|path| !path.is_empty())
        .and_then(|path| canvas_bg_texture(ui, path));
    if ui.is_rect_visible(rect) {
        if let Some(bg) = style.bg {
            p.rect_filled(rect, egui::CornerRadius::same(6), bg);
        } else if editing {
            // 编辑画布默认白底，和 MindMaster 的页面观感一致。
            p.rect_filled(rect, egui::CornerRadius::same(6), egui::Color32::WHITE);
        }
        if let Some(tex) = &bg_tex {
            paint_cover_image(p, rect, tex);
        }
        let visible = ui.clip_rect().intersect(rect);
        if editing && style.bg_image.is_none() {
            // 细点网格：只画视口内的点，滚动时跟随内容移动，像 WPS 的画布一样安静。
            let step = (22.0 * zoom).max(12.0);
            let dot = if luminance(style.canvas_color()) < 0.45 {
                Color32::from_white_alpha(24)
            } else {
                Color32::from_black_alpha(20)
            };
            let mut x = rect.left() + ((visible.left() - rect.left()) / step).floor() * step;
            while x <= visible.right() {
                let mut y = rect.top() + ((visible.top() - rect.top()) / step).floor() * step;
                while y <= visible.bottom() {
                    p.circle_filled(Pos2::new(x, y), 1.1 * zoom, dot);
                    y += step;
                }
                x += step;
            }
            p.rect_stroke(
                rect,
                egui::CornerRadius::same(6),
                Stroke::new(1.0, Color32::from_black_alpha(14)),
                egui::StrokeKind::Inside,
            );
        }
        let node_rect = |i: usize| -> Rect {
            Rect::from_center_size(
                origin + layout.nodes[i].center.to_vec2(),
                layout.nodes[i].size,
            )
        };

        if style.skeleton.is_fishbone() {
            paint_fishbone_decor(p, style, theme, origin, &layout, &hidden, zoom);
        }
        if style.skeleton.timeline_sketch() {
            paint_timeline_sketch_mark(p, origin, &layout, theme, zoom);
        }

        // 连线先画：不同骨架走不同的连接方式。
        paint_connections(p, style, theme, origin, &layout, &hidden, visible, zoom);

        // 终点标记：再走一遍分支，在子节点边缘画圆点或箭头。
        if style.endpoint != MindEndpoint::None {
            for (i, n) in layout.metas.iter().enumerate() {
                let Some(parent) = n.parent else { continue };
                if hidden[i] || hidden[parent] {
                    continue;
                }
                let a = origin + layout.nodes[parent].center.to_vec2();
                let b = origin + layout.nodes[i].center.to_vec2();
                let cw = layout.nodes[i].size.x / 2.0;
                let ch = layout.nodes[i].size.y / 2.0;
                let color = if style.rainbow {
                    rainbow_color(
                        style.rainbow_palette,
                        org_rainbow_index(style.skeleton, n.branch),
                    )
                } else {
                    style.line.unwrap_or_else(|| {
                        let canvas = style.canvas_color();
                        mix(canvas, theme.text, 0.26)
                    })
                };
                let (end, dir) = if style.skeleton.vertical() {
                    let up = style.skeleton.upward();
                    (
                        Pos2::new(b.x, if up { b.y + ch } else { b.y - ch }),
                        egui::vec2(0.0, if up { -1.0 } else { 1.0 }),
                    )
                } else if matches!(
                    style.skeleton,
                    MindSkeleton::Radial | MindSkeleton::Network | MindSkeleton::Star
                ) {
                    (b, (b - a).normalized())
                } else {
                    (
                        Pos2::new(if n.side >= 0 { b.x - cw } else { b.x + cw }, b.y),
                        egui::vec2(if n.side >= 0 { 1.0 } else { -1.0 }, 0.0),
                    )
                };
                paint_endpoint(p, style.endpoint, end, dir, color, zoom);
            }
        }

        // 关联：不受父子结构约束的虚线箭头，连接任意两个节点。
        let rel_color = theme.accent;
        for rel in &style.relations {
            if rel.from >= layout.nodes.len() || rel.to >= layout.nodes.len() {
                continue;
            }
            if hidden.get(rel.from).copied().unwrap_or(false)
                || hidden.get(rel.to).copied().unwrap_or(false)
            {
                continue;
            }
            let from_r = node_rect(rel.from);
            let to_r = node_rect(rel.to);
            let (ctrl, end, pts) = relation_curve(from_r, to_r, zoom);
            if !Rect::from_two_pos(pts[0], end)
                .expand(50.0 * zoom)
                .intersects(visible)
            {
                continue;
            }
            paint_dash_pattern(
                p,
                &pts,
                false,
                Stroke::new((1.6 * zoom).max(1.0), rel_color),
                (5.0 * zoom).max(2.5),
                (4.0 * zoom).max(2.0),
            );
            // 箭头：终点处沿曲线切线方向画一个小三角。
            let dir = (end - ctrl).normalized();
            let normal = egui::vec2(-dir.y, dir.x);
            let base = end - dir * (9.0 * zoom);
            p.add(egui::Shape::convex_polygon(
                vec![
                    end,
                    base + normal * (4.5 * zoom),
                    base - normal * (4.5 * zoom),
                ],
                rel_color,
                Stroke::NONE,
            ));
            // 说明文字：放在曲线弓起处，加一个小胶囊避免压住虚线。
            let label = rel.label.trim();
            if !label.is_empty() {
                let peak = egui::pos2(
                    0.25 * pts[0].x + 0.5 * ctrl.x + 0.25 * end.x,
                    0.25 * pts[0].y + 0.5 * ctrl.y + 0.25 * end.y,
                );
                let estimate = label
                    .chars()
                    .map(|ch| if ch.is_ascii() { 6.5 } else { 11.0 })
                    .sum::<f32>()
                    * zoom;
                let pill =
                    Rect::from_center_size(peak, egui::vec2(estimate + 12.0 * zoom, 18.0 * zoom));
                let radius = (5.0 * zoom).min(pill.height() / 2.0);
                p.rect_filled(pill, radius, style.canvas_color());
                p.rect_stroke(
                    pill,
                    radius,
                    Stroke::new(1.0 * zoom, rel_color.gamma_multiply(0.6)),
                    egui::StrokeKind::Inside,
                );
                p.text(
                    peak,
                    egui::Align2::CENTER_CENTER,
                    label,
                    FontId::proportional((11.0 * zoom).max(8.0)),
                    rel_color,
                );
            }
        }

        // 外框：虚线圆角矩形，画在节点下面，作为一组主题的分组框。
        for &idx in &style.frames {
            if hidden.get(idx).copied().unwrap_or(false) {
                continue;
            }
            let Some(node) = layout.nodes.get(idx) else {
                continue;
            };
            let r = Rect::from_center_size(origin + node.center.to_vec2(), node.size)
                .expand((10.0 * zoom).max(6.0));
            if !r.intersects(visible) {
                continue;
            }
            let canvas = style.canvas_color();
            let color = style.line.unwrap_or_else(|| mix(canvas, theme.text, 0.30));
            let radius = (12.0 * zoom).min(r.height() / 2.0);
            paint_dashed_round_rect(
                p,
                r,
                radius,
                Stroke::new((style.line_width * 0.9).max(1.0) * zoom, color),
            );
        }

        // 节点：同一个 Painter，不创建任何 Widget；文本用缓存好的 Galley（Arc 克隆）。
        for (i, n) in layout.metas.iter().enumerate() {
            if hidden[i]
                || (style.hide_root && n.depth == 0)
                || (style.skeleton == MindSkeleton::OrgDouble && n.depth == 0)
            {
                continue;
            }
            let r = node_rect(i);
            let hide_text = editing_line == Some(n.line);
            if !r.intersects(visible) {
                continue;
            }
            // 标记与骨架无关，统一在这里画；返回文字需要右移的宽度。
            let mark_w = paint_node_mark(p, &layout, i, r, zoom, n.depth);
            // 鱼形鱼骨图的中心主题直接写在鱼头里，不画节点底框。
            if style.skeleton.fishbone_fish() && n.depth == 0 {
                if hide_text {
                    continue;
                }
                let g = layout.galleys[i].clone();
                p.galley(
                    Pos2::new(
                        r.center().x - g.size().x / 2.0,
                        r.center().y - g.size().y / 2.0,
                    ),
                    g,
                    Color32::WHITE,
                );
                continue;
            }
            let selected = select_all || selected_line == Some(n.line);
            if style.skeleton.is_bracket_style() {
                paint_bracket_node(
                    p,
                    style,
                    theme,
                    n,
                    r,
                    &layout.galleys[i],
                    zoom,
                    selected,
                    hide_text,
                    mark_w,
                );
                continue;
            }
            if style.skeleton.is_basic() {
                paint_basic_node(
                    p,
                    style,
                    theme,
                    n,
                    r,
                    &layout.galleys[i],
                    zoom,
                    selected,
                    hide_text,
                    mark_w,
                );
                continue;
            }
            if style.skeleton.is_circle() {
                paint_circle_node(
                    p,
                    style,
                    n,
                    r,
                    &layout.galleys[i],
                    zoom,
                    selected,
                    hide_text,
                    mark_w,
                );
                continue;
            }
            if style.skeleton.is_matrix() {
                paint_matrix_node(
                    p,
                    style,
                    theme,
                    n,
                    r,
                    &layout.galleys[i],
                    zoom,
                    selected,
                    hide_text,
                    mark_w,
                );
                continue;
            }
            if style.skeleton.is_tree_table() {
                paint_tree_table_node(
                    p,
                    style,
                    theme,
                    n,
                    r,
                    &layout.galleys[i],
                    zoom,
                    selected,
                    hide_text,
                    mark_w,
                );
                continue;
            }
            if style.skeleton.is_tree() {
                paint_tree_node(
                    p,
                    style,
                    theme,
                    n,
                    r,
                    &layout.galleys[i],
                    zoom,
                    selected,
                    hide_text,
                    mark_w,
                );
                continue;
            }
            if style.skeleton.is_timeline() {
                paint_timeline_node(
                    p,
                    style,
                    theme,
                    n,
                    i,
                    r,
                    &layout.galleys[i],
                    zoom,
                    selected,
                    hide_text,
                    mark_w,
                );
                continue;
            }
            let visual = node_paint(style, theme, n, i);
            // 线 / 括号类没有填充，文字要跟画布底色对比，而不是跟分支配色对比。
            let bare = matches!(style.shape.kind(), ShapeKind::Lines | ShapeKind::Brackets);
            let text_color = if bare {
                style
                    .text_color
                    .unwrap_or_else(|| mind_text_color(style.bg, theme.text))
            } else {
                visual.text
            };
            paint_node_shape(p, style, theme, &visual, r, n.depth, zoom, selected);
            // 图片节点：框内画图片 + 底部说明，跳过普通文字绘制。
            if let Some(image) = style.node_style_of(i).and_then(|s| s.image.as_ref()) {
                let caption = layout.galleys[i].text();
                paint_node_image(p.ctx(), p, r.shrink(4.0 * zoom), image, caption, zoom);
                continue;
            }
            if hide_text {
                continue;
            }
            let g = layout.galleys[i].clone();
            // 节点内水平对齐：按字形宽度贴着左 / 中 / 右，留出内边距。
            let inset = (node_padding(n.depth, zoom).0 * 0.5).max(6.0 * zoom);
            let x = match style.align {
                MindTextAlign::Left => r.left() + inset + mark_w,
                MindTextAlign::Center => r.center().x - g.size().x / 2.0 + mark_w * 0.5,
                MindTextAlign::Right => r.right() - inset - g.size().x,
            };
            p.galley(Pos2::new(x, r.center().y - g.size().y / 2.0), g, text_color);
            // 括号类形状：文字两侧直接画分隔符，节点不画背景。
            if let Some((open, close)) = style.shape.brackets() {
                let font = FontId::new(
                    style.font_size as f32 * node_font_scale(n.depth) * zoom * 1.05,
                    node_font_family_at(style, i, n.depth),
                );
                let color = if selected { SELECTION_BLUE } else { text_color };
                p.text(
                    egui::pos2(r.left() + 4.0 * zoom, r.center().y),
                    egui::Align2::LEFT_CENTER,
                    open,
                    font.clone(),
                    color,
                );
                p.text(
                    egui::pos2(r.right() - 4.0 * zoom, r.center().y),
                    egui::Align2::RIGHT_CENTER,
                    close,
                    font,
                    color,
                );
            }
        }

        // 收起节点的「+」徽标：点击展开该节点的子树。
        for (i, meta) in layout.metas.iter().enumerate() {
            if hidden[i] || !style.collapsed.contains(&meta.line) {
                continue;
            }
            let r = node_rect(i);
            let dir = if meta.side >= 0 { 1.0 } else { -1.0 };
            let center = egui::pos2(
                if dir > 0.0 {
                    r.right() + 9.0 * zoom
                } else {
                    r.left() - 9.0 * zoom
                },
                r.center().y,
            );
            let hover_rect = Rect::from_center_size(center, Vec2::splat(18.0 * zoom));
            if !hover_rect.intersects(visible) {
                continue;
            }
            let child_count = layout.metas.iter().filter(|m| m.parent == Some(i)).count();
            let badge_label = collapse_badge_label(child_count);
            let accent = style
                .theme
                .color(meta.branch, mind_palette_color(theme, meta.branch));
            p.circle_filled(
                center + egui::vec2(0.0, 1.0 * zoom),
                8.0 * zoom,
                Color32::from_black_alpha(24),
            );
            p.circle_filled(center, 8.0 * zoom, accent);
            p.circle_stroke(
                center,
                8.0 * zoom,
                Stroke::new(1.0 * zoom, Color32::from_white_alpha(160)),
            );
            p.text(
                center,
                egui::Align2::CENTER_CENTER,
                &badge_label,
                FontId::proportional(11.0 * zoom),
                contrast_text(accent),
            );
            badge_hits.push((meta.line, hover_rect));
        }

        // 摘要：大括号 + 彩色气泡，颜色跟随所属分支，和节点一起绘制。
        for s in &layout.summaries {
            if hidden.get(s.node).copied().unwrap_or(false) {
                continue;
            }
            let node_r = node_rect(s.node);
            let pill_r = summary_rect(node_r, s.size, layout.metas[s.node].side, zoom);
            if !node_r
                .expand(summary_gap(zoom) + s.size.x)
                .intersects(visible)
            {
                continue;
            }
            let meta = &layout.metas[s.node];
            let fill = style
                .theme
                .color(meta.branch, mind_palette_color(theme, meta.branch));
            let text_color = style.text_color.unwrap_or_else(|| contrast_text(fill));
            let canvas = style.canvas_color();
            let brace_color = style.line.unwrap_or_else(|| mix(canvas, theme.text, 0.26));
            paint_summary_brace(
                p,
                node_r,
                pill_r,
                meta.side,
                Stroke::new((style.line_width * 1.2).max(0.8) * zoom, brace_color),
                zoom,
            );
            let radius = (7.0 * zoom).min(pill_r.height() / 2.0);
            p.rect_filled(
                pill_r.translate(egui::vec2(0.0, 1.6 * zoom)),
                radius,
                Color32::from_black_alpha(22),
            );
            p.rect_filled(pill_r, radius, fill);
            if fill.r() > 225 && fill.g() > 225 && fill.b() > 225 {
                p.rect_stroke(
                    pill_r,
                    radius,
                    Stroke::new(1.0, mix(fill, theme.text, 0.35)),
                    egui::StrokeKind::Inside,
                );
            }
            let g = s.galley.clone();
            p.galley(
                Pos2::new(
                    pill_r.center().x - g.size().x / 2.0,
                    pill_r.center().y - g.size().y / 2.0,
                ),
                g,
                text_color,
            );
        }

        // 标注：节点上方的红色气泡 + 指向节点的小尾巴。
        for note in &layout.annotations {
            if hidden.get(note.node).copied().unwrap_or(false) {
                continue;
            }
            let node_r = node_rect(note.node);
            let bubble = mind_annotation_rect(node_r, note.size, zoom);
            if !bubble
                .union(node_r)
                .expand(annotation_gap(zoom))
                .intersects(visible)
            {
                continue;
            }
            let fill = annotation_fill();
            let cx = node_r.center().x;
            // 尾巴先画，再盖气泡，接缝处不会露出锯齿。
            p.add(egui::Shape::convex_polygon(
                vec![
                    egui::pos2(cx - 5.0 * zoom, bubble.bottom() - 1.0),
                    egui::pos2(cx + 5.0 * zoom, bubble.bottom() - 1.0),
                    egui::pos2(cx, node_r.top() - 1.0),
                ],
                fill,
                Stroke::NONE,
            ));
            let radius = (8.0 * zoom).min(bubble.height() / 2.0);
            p.rect_filled(
                bubble.translate(egui::vec2(0.0, 1.4 * zoom)),
                radius,
                Color32::from_black_alpha(26),
            );
            p.rect_filled(bubble, radius, fill);
            let g = note.galley.clone();
            p.galley(
                Pos2::new(
                    bubble.center().x - g.size().x / 2.0,
                    bubble.center().y - g.size().y / 2.0,
                ),
                g,
                Color32::WHITE,
            );
        }

        // 标签：节点下方一排浅灰 chip，可多选，由 @tag 数据驱动。
        for tag in &layout.tags {
            if hidden.get(tag.node).copied().unwrap_or(false) {
                continue;
            }
            for (r, g) in tag.rects.iter().zip(&tag.galleys) {
                let r = r.translate(origin.to_vec2());
                if !r.intersects(visible) {
                    continue;
                }
                let radius = (5.0 * zoom).min(r.height() / 2.0);
                p.rect_filled(r, radius, Color32::from_rgb(0xF2, 0xF2, 0xF2));
                p.rect_stroke(
                    r,
                    radius,
                    Stroke::new((1.0 * zoom).max(0.6), Color32::from_rgb(0xD8, 0xD8, 0xD8)),
                    egui::StrokeKind::Inside,
                );
                p.galley(
                    Pos2::new(
                        r.center().x - g.size().x / 2.0,
                        r.center().y - g.size().y / 2.0,
                    ),
                    g.clone(),
                    Color32::from_rgb(0x66, 0x66, 0x66),
                );
            }
        }

        if let Some((galley, color)) = watermark {
            let mut shape =
                egui::epaint::TextShape::new(rect.center() - galley.size() / 2.0, galley, color);
            shape.angle = -0.45;
            shape.override_text_color = Some(color.gamma_multiply(0.16));
            p.add(shape);
        }
    }

    let mut out = MindCanvasOut::empty(resp);
    out.rect = tree_rect;
    out.content_size = Vec2::new(w, h);
    if !pick {
        return out;
    }
    out.nodes = layout
        .metas
        .iter()
        .enumerate()
        .filter(|(i, _)| !hidden[*i])
        .map(|(i, n)| MindHit {
            line: n.line,
            rect: Rect::from_center_size(
                origin + layout.nodes[i].center.to_vec2(),
                layout.nodes[i].size,
            ),
        })
        .collect();
    // 收起徽标优先响应点击：点在「+」上时展开，而不是选中节点。
    for (line, badge) in badge_hits {
        let resp = ui.interact(
            badge,
            out.response.id.with(("mind-collapse", line)),
            egui::Sense::click(),
        );
        if resp.clicked() {
            out.collapse_clicked = Some(line);
        }
    }
    let hit_at = |pos: Pos2| -> Option<MindHit> {
        layout
            .metas
            .iter()
            .enumerate()
            .rev()
            .find(|(i, _)| {
                !hidden[*i] && {
                    let r = Rect::from_center_size(
                        origin + layout.nodes[*i].center.to_vec2(),
                        layout.nodes[*i].size,
                    );
                    r.contains(pos)
                }
            })
            .map(|(i, n)| MindHit {
                line: n.line,
                rect: Rect::from_center_size(
                    origin + layout.nodes[i].center.to_vec2(),
                    layout.nodes[i].size,
                ),
            })
    };
    if out.response.clicked() {
        out.clicked = ui.ctx().pointer_latest_pos().and_then(hit_at);
    }
    if out.response.double_clicked() {
        out.double_clicked = ui.ctx().pointer_latest_pos().and_then(hit_at);
    }
    if out.response.secondary_clicked() {
        out.secondary_clicked = ui.ctx().pointer_latest_pos().and_then(hit_at);
    }
    if out.response.drag_started() {
        out.drag_started = ui.input(|i| i.pointer.press_origin()).and_then(hit_at);
    }
    out.hovered = out.response.hover_pos().and_then(hit_at);
    out
}

/// 无法解析时按源码保真显示，与 `markd_ui_chart::diagram::raw_code` 一致。
fn raw_code(ui: &mut egui::Ui, code: &str, theme: &Theme) -> egui::Response {
    let frame = egui::Frame::NONE
        .fill(theme.code_bg)
        .corner_radius(6.0)
        .inner_margin(12.0);
    let r = frame.show(ui, |ui| {
        for line in code.lines() {
            ui.label(
                egui::RichText::new(line)
                    .monospace()
                    .small()
                    .color(theme.dim),
            );
        }
    });
    r.response.interact(Sense::click())
}

/// 解码节点图片来源为 egui ColorImage：本地 data URI（WebP/PNG/SVG）或图床 URL。
fn decode_node_image(source: &str) -> Option<egui::ColorImage> {
    use base64::Engine as _;
    if let Some(b64) = source.strip_prefix("data:image/svg+xml;base64,") {
        let bytes = base64::engine::general_purpose::STANDARD.decode(b64).ok()?;
        let svg = String::from_utf8(bytes).ok()?;
        let tree =
            resvg::usvg::Tree::from_data(svg.as_bytes(), &resvg::usvg::Options::default()).ok()?;
        let size = tree.size();
        let scale = (1024.0_f32 / size.width().max(size.height()).max(1.0)).min(2.0);
        let w = (size.width() * scale).round().max(1.0) as u32;
        let h = (size.height() * scale).round().max(1.0) as u32;
        let mut pixmap = resvg::tiny_skia::Pixmap::new(w, h)?;
        resvg::render(
            &tree,
            resvg::tiny_skia::Transform::from_scale(scale, scale),
            &mut pixmap.as_mut(),
        );
        return Some(egui::ColorImage::from_rgba_premultiplied(
            [w as usize, h as usize],
            pixmap.data(),
        ));
    }
    if let Some(rest) = source.strip_prefix("data:image/") {
        let b64 = rest.split_once(";base64,").map(|(_, b)| b)?;
        let bytes = base64::engine::general_purpose::STANDARD.decode(b64).ok()?;
        let img = image::load_from_memory(&bytes).ok()?.to_rgba8();
        return Some(egui::ColorImage::from_rgba_unmultiplied(
            [img.width() as usize, img.height() as usize],
            img.as_raw(),
        ));
    }
    if source.starts_with("http://") || source.starts_with("https://") {
        return markd_core_media::image_host::fetch_remote_image(source);
    }
    None
}

/// 在节点框内画图片 + 底部说明文字。纹理按来源缓存，避免每帧重新解码。
/// 关键：先只读查缓存 → 闭包外解码/load_texture → 再写回，避免在 ctx.data_mut 里
/// 调 load_texture 造成重入死锁（架构图踩过这个坑）。
pub(crate) fn paint_node_image(
    ctx: &egui::Context,
    p: &egui::Painter,
    rect: egui::Rect,
    source: &str,
    caption: &str,
    zoom: f32,
) {
    const CACHE_ID: &str = "markd_mindmap_node_images";
    let id = egui::Id::unique(CACHE_ID);
    let cached = ctx.data(|d| {
        d.get_temp::<std::collections::HashMap<String, egui::TextureHandle>>(id)
            .and_then(|m| m.get(source).cloned())
    });
    let tex = if let Some(h) = cached {
        Some(h)
    } else {
        let color = decode_node_image(source);
        color.map(|color| {
            use std::hash::{Hash, Hasher};
            let mut hasher = std::collections::hash_map::DefaultHasher::new();
            source.hash(&mut hasher);
            let handle = ctx.load_texture(
                format!("mm_node_img_{:x}", hasher.finish()),
                color,
                egui::TextureOptions::LINEAR,
            );
            ctx.data_mut(|d| {
                let map = d
                    .get_temp_mut_or_default::<std::collections::HashMap<String, egui::TextureHandle>>(
                        id,
                    );
                map.insert(source.to_string(), handle.clone());
            });
            handle
        })
    };

    let caption_h = if caption.trim().is_empty() {
        0.0
    } else {
        22.0 * zoom
    };
    let img_rect = egui::Rect::from_min_max(
        rect.min,
        egui::pos2(rect.right(), rect.bottom() - caption_h),
    );
    if let Some(tex) = tex {
        // 保持图片的宽高比，居中放进 img_rect（letterbox）。
        let uv = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
        let tex_size = tex.size_vec2();
        let fit = (img_rect.width() / tex_size.x).min(img_rect.height() / tex_size.y);
        let drawn = egui::Vec2::new(tex_size.x * fit, tex_size.y * fit);
        let centered = egui::Rect::from_center_size(img_rect.center(), drawn);
        p.image(tex.id(), centered, uv, egui::Color32::WHITE);
    } else {
        p.rect_filled(img_rect, 4.0, egui::Color32::from_gray(230));
        p.text(
            img_rect.center(),
            egui::Align2::CENTER_CENTER,
            "图片加载失败",
            egui::FontId::proportional(12.0),
            egui::Color32::from_gray(120),
        );
    }
    if caption_h > 0.0 {
        p.text(
            egui::pos2(rect.center().x, rect.bottom() - caption_h * 0.5),
            egui::Align2::CENTER_CENTER,
            caption,
            egui::FontId::proportional(12.0 * zoom),
            egui::Color32::from_gray(60),
        );
    }
}
