use crate::prelude::*;
use super::*;

/// 导出 SVG：复用同一套布局，把节点/连线/水印写成矢量文本。
/// 不依赖屏幕截图，因此导出图和编辑器里看到的版式完全一致。
pub fn mindmap_svg(
    ui: &mut egui::Ui,
    code: &str,
    theme: &Theme,
    style: &MindStyle,
    zoom: f32,
) -> String {
    mindmap_svg_with(ui, code, theme, style, zoom, false)
}

/// 与 [`mindmap_svg`] 相同，但可以关闭背景填充，供导出弹窗的「透明背景」使用。
pub fn mindmap_svg_with(
    ui: &mut egui::Ui,
    code: &str,
    theme: &Theme,
    style: &MindStyle,
    zoom: f32,
    transparent: bool,
) -> String {
    fn esc(s: &str) -> String {
        s.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('"', "&quot;")
    }
    fn css(c: Color32) -> String {
        format!("#{:02x}{:02x}{:02x}", c.r(), c.g(), c.b())
    }
    let layout = cached_layout(ui, code, theme, style, zoom);
    let w = layout.size.x.max(1.0);
    let h = layout.size.y.max(1.0);
    let mut out = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w:.0}\" height=\"{h:.0}\" viewBox=\"0 0 {w:.0} {h:.0}\">"
    );
    let bg = style.bg.unwrap_or(Color32::WHITE);
    if !transparent {
        out.push_str(&format!(
            "<rect width=\"100%\" height=\"100%\" fill=\"{}\"/>",
            css(bg)
        ));
        if let Some(path) = &style.bg_image
            && let Some((mime, b64)) = image_data_uri(path)
        {
            out.push_str(&format!(
                "<image x=\"0\" y=\"0\" width=\"{w:.0}\" height=\"{h:.0}\" preserveAspectRatio=\"xMidYMid slice\" href=\"data:{mime};base64,{b64}\"/>"
            ));
        }
    }
    // 鱼骨图的鱼头 / 鱼尾 / 主刺，先画在连线与节点下面。
    if style.skeleton.is_fishbone()
        && let Some(root) = layout.metas.iter().position(|n| n.parent.is_none())
    {
        let dir = if style.skeleton.fixed_left() { -1.0 } else { 1.0 };
        let root_rect =
            Rect::from_center_size(layout.nodes[root].center, layout.nodes[root].size);
        let spine_y = root_rect.center().y;
        let mut far_x = root_rect.center().x;
        let hidden = hidden_nodes(style, &layout.metas);
        for (i, node) in layout.nodes.iter().enumerate() {
            if i == root || node.size.x <= 0.0 || hidden[i] {
                continue;
            }
            far_x = if dir > 0.0 {
                far_x.max(node.center.x + node.size.x / 2.0)
            } else {
                far_x.min(node.center.x - node.size.x / 2.0)
            };
        }
        let start = Pos2::new(root_rect.center().x + dir * root_rect.width() / 2.0, spine_y);
        let end = Pos2::new(far_x + dir * 42.0 * zoom, spine_y);
        if style.skeleton.fishbone_fish() {
            let head_w = (root_rect.width() * 1.35 + 70.0 * zoom).max(150.0 * zoom);
            let head_h = (root_rect.height() * 3.0 + 30.0 * zoom).max(150.0 * zoom);
            let c = root_rect.center();
            let fish_fill = css(fishbone_fish_fill(style));
            let pts: Vec<String> = FISHBONE_HEAD_REL
                .iter()
                .map(|&(x, y)| {
                    format!(
                        "{:.1},{:.1}",
                        c.x + dir * x * head_w,
                        c.y + y * head_h
                    )
                })
                .collect();
            out.push_str(&format!(
                "<polygon points=\"{}\" fill=\"{fish_fill}\"/>",
                pts.join(" ")
            ));
            let tail_w = 96.0 * zoom;
            let tail_h = (root_rect.height() * 2.8 + 24.0 * zoom).max(130.0 * zoom);
            let tail: Vec<String> = FISHBONE_TAIL_REL
                .iter()
                .map(|&(x, y)| {
                    format!(
                        "{:.1},{:.1}",
                        end.x + dir * x * tail_w,
                        end.y + y * tail_h
                    )
                })
                .collect();
            out.push_str(&format!(
                "<polygon points=\"{}\" fill=\"{fish_fill}\"/>",
                tail.join(" ")
            ));
        }
        let spine_color = fishbone_spine_color(style);
        let spine_w = (style.line_width * 1.6).max(1.2) * zoom;
        out.push_str(&format!(
            "<line x1=\"{:.1}\" y1=\"{:.1}\" x2=\"{:.1}\" y2=\"{:.1}\" stroke=\"{}\" stroke-width=\"{spine_w:.1}\" stroke-linecap=\"round\"/>",
            start.x,
            start.y,
            end.x,
            end.y,
            css(spine_color)
        ));

        // 多刺：每根主刺上补两段短横刺，与画布保持一致。
        if style.skeleton.fishbone_rib() {
            let bone = css(mix(spine_color, theme.text, 0.25));
            for (i, node) in layout.nodes.iter().enumerate() {
                if i == root
                    || hidden[i]
                    || node.size.x <= 0.0
                    || layout.metas[i].depth != 1
                {
                    continue;
                }
                let dy = (node.center.y - spine_y).abs();
                let anchor = Pos2::new(node.center.x - dir * dy * 0.55, spine_y);
                let end_y = if node.center.y < spine_y {
                    node.center.y + node.size.y / 2.0
                } else {
                    node.center.y - node.size.y / 2.0
                };
                let end_pt = Pos2::new(node.center.x, end_y);
                for t in [0.35_f32, 0.6] {
                    let pt = anchor + (end_pt - anchor) * t;
                    let tip = pt + egui::vec2(dir * 14.0 * zoom, 0.0);
                    out.push_str(&format!(
                        "<line x1=\"{:.1}\" y1=\"{:.1}\" x2=\"{:.1}\" y2=\"{:.1}\" stroke=\"{bone}\" stroke-width=\"{:.1}\" stroke-linecap=\"round\"/>",
                        pt.x,
                        pt.y,
                        tip.x,
                        tip.y,
                        1.1 * zoom
                    ));
                }
            }
        }

        // 手绘尾：尾部补三笔向外扇开的弧线，与画布保持一致。
        if style.skeleton.fishbone_sketch() {
            let color = css(mix(theme.accent, theme.text, 0.2));
            let base_x = end.x - dir * 6.0 * zoom;
            for (fwd, dy) in [(26.0_f32, -24.0_f32), (33.0, 0.0), (26.0, 24.0)] {
                let tip_x = end.x + dir * fwd * zoom;
                let tip_y = spine_y + dy * zoom;
                let mid_x = end.x + dir * (fwd * 0.45) * zoom;
                let mid_y = spine_y + dy * 0.35 * zoom;
                out.push_str(&format!(
                    "<path d=\"M {base_x:.1} {spine_y:.1} Q {mid_x:.1} {mid_y:.1} {tip_x:.1} {tip_y:.1}\" fill=\"none\" stroke=\"{color}\" stroke-width=\"{:.1}\" stroke-linecap=\"round\"/>",
                    1.5 * zoom
                ));
            }
        }
    }
    // 手绘时间轴：右上角两笔手绘符号。
    if style.skeleton.timeline_sketch() {
        let color = css(theme.accent);
        let x = w - 30.0 * zoom;
        let y = 30.0 * zoom;
        for (x0, y0, cx, cy, x1, y1) in [
            (-14.0, 6.0, -7.0, -10.0, 0.0, 2.0),
            (-4.0, 10.0, 3.0, -6.0, 10.0, 6.0),
        ] {
            out.push_str(&format!(
                "<path d=\"M {:.1} {:.1} Q {:.1} {:.1} {:.1} {:.1}\" fill=\"none\" stroke=\"{color}\" stroke-width=\"{:.1}\" stroke-linecap=\"round\"/>",
                x + x0 * zoom,
                y + y0 * zoom,
                x + cx * zoom,
                y + cy * zoom,
                x + x1 * zoom,
                y + y1 * zoom,
                1.6 * zoom
            ));
        }
    }
    // 基础思维导图的手绘样式：右上角两笔波浪。
    if style
        .skeleton
        .basic_style()
        .is_some_and(|b| b.sketch_mark())
    {
        let color = css(theme.accent);
        let x = w - 30.0 * zoom;
        let y = 30.0 * zoom;
        for (x0, y0, cx, cy, x1, y1) in [
            (-14.0, 6.0, -7.0, -10.0, 0.0, 2.0),
            (-4.0, 10.0, 3.0, -6.0, 10.0, 6.0),
        ] {
            out.push_str(&format!(
                "<path d=\"M {:.1} {:.1} Q {:.1} {:.1} {:.1} {:.1}\" fill=\"none\" stroke=\"{color}\" stroke-width=\"{:.1}\" stroke-linecap=\"round\"/>",
                x + x0 * zoom,
                y + y0 * zoom,
                x + cx * zoom,
                y + cy * zoom,
                x + x1 * zoom,
                y + y1 * zoom,
                1.6 * zoom
            ));
        }
    }
    // 连线
    let hidden = hidden_nodes(style, &layout.metas);

    svg_connections(&mut out, style, theme, &layout, &hidden, zoom);
    // 关联：虚线曲线箭头。
    let rel_color = theme.accent;
    out.push_str(&format!(
        "<defs><marker id=\"markd-rel-arrow\" viewBox=\"0 0 10 10\" refX=\"9\" refY=\"5\" markerWidth=\"7\" markerHeight=\"7\" orient=\"auto\"><path d=\"M0,0 L10,5 L0,10 Z\" fill=\"{}\"/></marker></defs>",
        css(rel_color)
    ));
    for rel in &style.relations {
        if rel.from >= layout.nodes.len() || rel.to >= layout.nodes.len() {
            continue;
        }
        if hidden.get(rel.from).copied().unwrap_or(false)
            || hidden.get(rel.to).copied().unwrap_or(false)
        {
            continue;
        }
        let from = Rect::from_center_size(
            layout.nodes[rel.from].center,
            layout.nodes[rel.from].size,
        );
        let to = Rect::from_center_size(layout.nodes[rel.to].center, layout.nodes[rel.to].size);
        let (ctrl, end, pts) = relation_curve(from, to, zoom);
        out.push_str(&format!(
            "<path d=\"M {:.1} {:.1} Q {:.1} {:.1} {:.1} {:.1}\" fill=\"none\" stroke=\"{}\" stroke-width=\"{:.1}\" stroke-dasharray=\"6 4\" marker-end=\"url(#markd-rel-arrow)\"/>",
            pts[0].x,
            pts[0].y,
            ctrl.x,
            ctrl.y,
            end.x,
            end.y,
            css(rel_color),
            (1.6 * zoom).max(1.0),
        ));
        let label = rel.label.trim();
        if !label.is_empty() {
            let peak = egui::pos2(
                0.25 * pts[0].x + 0.5 * ctrl.x + 0.25 * end.x,
                0.25 * pts[0].y + 0.5 * ctrl.y + 0.25 * end.y,
            );
            out.push_str(&format!(
                "<text x=\"{:.1}\" y=\"{:.1}\" text-anchor=\"middle\" dominant-baseline=\"central\" font-size=\"{:.1}\" fill=\"{}\" stroke=\"{}\" stroke-width=\"3\" paint-order=\"stroke\">{}</text>",
                peak.x,
                peak.y,
                (11.0 * zoom).max(8.0),
                css(rel_color),
                css(bg),
                esc(label),
            ));
        }
    }
    // 外框：虚线圆角矩形
    for &idx in &style.frames {
        let Some(node) = layout.nodes.get(idx) else {
            continue;
        };
        let r = Rect::from_center_size(node.center, node.size).expand((10.0 * zoom).max(6.0));
        let color = style.line.unwrap_or_else(|| mix(bg, theme.text, 0.30));
        out.push_str(&format!(
            "<rect x=\"{:.1}\" y=\"{:.1}\" width=\"{:.1}\" height=\"{:.1}\" rx=\"{:.1}\" fill=\"none\" stroke=\"{}\" stroke-width=\"{:.1}\" stroke-dasharray=\"6 4\"/>",
            r.min.x,
            r.min.y,
            r.width(),
            r.height(),
            (12.0 * zoom).min(r.height() / 2.0),
            css(color),
            (style.line_width * 0.9).max(1.0) * zoom,
        ));
    }
    // 节点
    for (i, n) in layout.metas.iter().enumerate() {
        if hidden[i] || (style.skeleton == MindSkeleton::OrgDouble && n.depth == 0) {
            continue;
        }
        let node = &layout.nodes[i];
        let r = Rect::from_center_size(node.center, node.size);
        // 鱼形鱼骨图的中心主题直接写在鱼头里，不画节点底框。
        if style.skeleton.fishbone_fish() && n.depth == 0 {
            out.push_str(&format!(
                "<text x=\"{:.1}\" y=\"{:.1}\" text-anchor=\"middle\" dominant-baseline=\"central\" font-size=\"{:.1}\" font-family=\"{}\" fill=\"#ffffff\"{}>{}</text>",
                r.center().x,
                r.center().y,
                style.font_size as f32 * node_font_scale(n.depth) * zoom,
                if style.mono { "monospace" } else if style.font_family == MindFont::System { "sans-serif" } else { style.font_family.label() },
                if style.node_is_bold(i, n.depth) {
                    " font-weight=\"bold\""
                } else {
                    ""
                },
                esc(layout.galleys[i].text()),
            ));
            continue;
        }
        // 基础思维导图：9 种预设的节点形状单独导出。
        let basic_text = if style.skeleton.is_basic() {
            Some(emit_basic_node_svg(&mut out, style, theme, n, r, zoom))
        } else {
            None
        };
        // 时间轴的圆形 / 空心 / 极简样式单独绘制，经典与手绘的一二级节点也在这里上色。
        if basic_text.is_none()
            && style.skeleton.is_timeline()
            && (n.depth <= 1
                || style.skeleton.timeline_text()
                || style.skeleton.timeline_circle()
                || style.skeleton.timeline_outline())
        {
            let branch = style
                .theme
                .color(n.branch, mind_palette_color(theme, n.branch));
            let root_color = style.theme.color(1, mind_palette_color(theme, 1));
            let text_color = if style.skeleton.timeline_text() {
                style.text_color.unwrap_or(theme.text)
            } else if style.skeleton.timeline_circle() {
                if n.depth == 0 {
                    out.push_str(&format!(
                        "<rect x=\"{:.1}\" y=\"{:.1}\" width=\"{:.1}\" height=\"{:.1}\" rx=\"{:.1}\" fill=\"{}\" />",
                        r.min.x,
                        r.min.y,
                        r.width(),
                        r.height(),
                        6.0 * zoom,
                        css(root_color)
                    ));
                    contrast_text(root_color)
                } else if n.depth == 1 {
                    out.push_str(&format!(
                        "<circle cx=\"{:.1}\" cy=\"{:.1}\" r=\"{:.1}\" fill=\"{}\" />",
                        r.center().x,
                        r.center().y,
                        (r.width().max(r.height()) * 0.5).max(28.0 * zoom),
                        css(branch)
                    ));
                    contrast_text(branch)
                } else {
                    style.text_color.unwrap_or(theme.text)
                }
            } else if style.skeleton.timeline_outline() {
                out.push_str(&format!(
                    "<rect x=\"{:.1}\" y=\"{:.1}\" width=\"{:.1}\" height=\"{:.1}\" rx=\"{:.1}\" fill=\"{}\" stroke=\"{}\" stroke-width=\"{:.1}\" />",
                    r.min.x,
                    r.min.y,
                    r.width(),
                    r.height(),
                    6.0 * zoom,
                    css(bg),
                    css(if n.depth == 0 { root_color } else { branch }),
                    (1.6 * zoom).max(1.0)
                ));
                style
                    .text_color
                    .unwrap_or_else(|| mix(theme.text, branch, 0.35))
            } else {
                // 经典 / 手绘：中心主题与一级主题用实色卡片。
                let fill = if n.depth == 0 { root_color } else { branch };
                out.push_str(&format!(
                    "<rect x=\"{:.1}\" y=\"{:.1}\" width=\"{:.1}\" height=\"{:.1}\" rx=\"{:.1}\" fill=\"{}\" />",
                    r.min.x,
                    r.min.y,
                    r.width(),
                    r.height(),
                    6.0 * zoom,
                    css(fill)
                ));
                contrast_text(fill)
            };
            if style.skeleton.timeline_text() && n.depth == 0 {
                let y = r.bottom() - 7.0 * zoom;
                let tw = (layout.galleys[i].size().x * 0.62).max(36.0 * zoom);
                out.push_str(&format!(
                    "<line x1=\"{:.1}\" y1=\"{y:.1}\" x2=\"{:.1}\" y2=\"{y:.1}\" stroke=\"#c14236\" stroke-width=\"{:.1}\" stroke-linecap=\"round\"/>",
                    r.left() + 4.0 * zoom,
                    r.left() + 4.0 * zoom + tw,
                    2.6 * zoom
                ));
            }
            out.push_str(&format!(
                "<text x=\"{:.1}\" y=\"{:.1}\" text-anchor=\"middle\" dominant-baseline=\"central\" font-size=\"{:.1}\" font-family=\"{}\" fill=\"{}\"{}>{}</text>",
                r.center().x,
                r.center().y,
                style.font_size as f32 * node_font_scale(n.depth) * zoom,
                if style.mono { "monospace" } else if style.font_family == MindFont::System { "sans-serif" } else { style.font_family.label() },
                css(text_color),
                if style.node_is_bold(i, n.depth) {
                    " font-weight=\"bold\""
                } else {
                    ""
                },
                esc(layout.galleys[i].text()),
            ));
            continue;
        }
        let visual = node_paint(style, theme, n, i);
        let shape = style.shape;
        let bare = matches!(shape.kind(), ShapeKind::Lines | ShapeKind::Brackets);
        let text_fill = if let Some(color) = basic_text {
            color
        } else if bare {
            style
                .text_color
                .unwrap_or_else(|| mind_text_color(style.bg, theme.text))
        } else {
            visual.text
        };
        let fill = css(visual.fill);
        let border = css(visual.border);
        let bw = (visual.border_width * zoom).max(0.4);
        let dash = match visual.border_style {
            MindBorderStyle::Solid | MindBorderStyle::SolidSketch => "",
            MindBorderStyle::Dashed | MindBorderStyle::DashedSketch => {
                " stroke-dasharray=\"6 4\""
            }
            MindBorderStyle::Dotted => " stroke-dasharray=\"1 3\" stroke-linecap=\"round\"",
        };
        if basic_text.is_some() {
            // 形状已在 emit_basic_node_svg 里画好，这里只补文字。
        } else {
        match shape.kind() {
            ShapeKind::Brackets => {
                if let Some((open, close)) = shape.brackets() {
                    let font = style.font_size as f32 * node_font_scale(n.depth) * zoom * 1.05;
                    let color = css(text_fill);
                    out.push_str(&format!(
                        "<text x=\"{:.1}\" y=\"{:.1}\" text-anchor=\"start\" dominant-baseline=\"central\" font-size=\"{font:.1}\" fill=\"{color}\">{}</text>",
                        r.left() + 4.0 * zoom,
                        r.center().y,
                        esc(open)
                    ));
                    out.push_str(&format!(
                        "<text x=\"{:.1}\" y=\"{:.1}\" text-anchor=\"end\" dominant-baseline=\"central\" font-size=\"{font:.1}\" fill=\"{color}\">{}</text>",
                        r.right() - 4.0 * zoom,
                        r.center().y,
                        esc(close)
                    ));
                }
            }
            ShapeKind::Lines => {
                for seg in shape.line_segments(r, zoom) {
                    out.push_str(&format!(
                        "<line x1=\"{:.1}\" y1=\"{:.1}\" x2=\"{:.1}\" y2=\"{:.1}\" stroke=\"{border}\" stroke-width=\"{bw:.1}\" />",
                        seg[0].x, seg[0].y, seg[1].x, seg[1].y
                    ));
                }
            }
            ShapeKind::Stack => {
                let back = Rect::from_min_max(r.min + egui::vec2(4.0 * zoom, -4.0 * zoom), r.max);
                for rr in [back, r] {
                    out.push_str(&format!(
                        "<rect x=\"{:.1}\" y=\"{:.1}\" width=\"{:.1}\" height=\"{:.1}\" rx=\"{:.1}\" fill=\"{fill}\" stroke=\"{border}\" stroke-width=\"{bw:.1}\"{dash} />",
                        rr.min.x,
                        rr.min.y,
                        rr.width(),
                        rr.height(),
                        3.0 * zoom
                    ));
                }
            }
            ShapeKind::Closed => {
                let pts = shape.points(r, zoom, n.depth);
                let attr = pts
                    .iter()
                    .map(|q| format!("{:.1},{:.1}", q.x, q.y))
                    .collect::<Vec<_>>()
                    .join(" ");
                out.push_str(&format!(
                    "<polygon points=\"{attr}\" fill=\"{fill}\" stroke=\"{border}\" stroke-width=\"{bw:.1}\"{dash} />"
                ));
                if shape.is_double() {
                    let inner = shape.points(r.shrink((4.0 * zoom).max(2.0)), zoom, n.depth);
                    let iattr = inner
                        .iter()
                        .map(|q| format!("{:.1},{:.1}", q.x, q.y))
                        .collect::<Vec<_>>()
                        .join(" ");
                    out.push_str(&format!(
                        "<polygon points=\"{iattr}\" fill=\"none\" stroke=\"{border}\" stroke-width=\"{:.1}\" />",
                        (1.0 * zoom).max(0.6)
                    ));
                }
            }
        }
        }
        let inset = (node_padding(n.depth, zoom).0 * 0.5).max(6.0 * zoom);
        let (anchor, tx) = if basic_text.is_some() {
            ("middle", r.center().x)
        } else {
            match style.align {
                MindTextAlign::Left => ("start", r.left() + inset),
                MindTextAlign::Center => ("middle", r.center().x),
                MindTextAlign::Right => ("end", r.right() - inset),
            }
        };
        let mut decoration = String::new();
        if style.underline {
            decoration.push_str("underline ");
        }
        if style.strike {
            decoration.push_str("line-through");
        }
        out.push_str(&format!(
            "<text x=\"{tx:.1}\" y=\"{:.1}\" text-anchor=\"{anchor}\" dominant-baseline=\"central\" font-size=\"{:.1}\" font-family=\"{}\" fill=\"{}\"{}{}>{}</text>",
            r.center().y,
            style.font_size as f32 * node_font_scale(n.depth) * zoom,
            if style.mono { "monospace" } else if style.font_family == MindFont::System { "sans-serif" } else { style.font_family.label() },
            css(text_fill),
            if style.node_is_bold(i, n.depth) {
                " font-weight=\"bold\""
            } else {
                ""
            },
            if decoration.trim().is_empty() {
                String::new()
            } else {
                format!(" text-decoration=\"{}\"", decoration.trim())
            },
            esc(layout.galleys[i].text()),
        ));
    }
    // 摘要：大括号 + 彩色气泡，颜色跟随所属分支。
    for s in &layout.summaries {
        if hidden.get(s.node).copied().unwrap_or(false) {
            continue;
        }
        let node = &layout.nodes[s.node];
        let meta = &layout.metas[s.node];
        let nr = Rect::from_center_size(node.center, node.size);
        let pr = summary_rect(nr, s.size, meta.side, zoom);
        let dir = if meta.side >= 0 { 1.0 } else { -1.0 };
        let x = if meta.side >= 0 {
            nr.right() + 4.0 * zoom
        } else {
            nr.left() - 4.0 * zoom
        };
        let w = (summary_gap(zoom) * 0.42).max(5.0 * zoom);
        let half = (pr.height().max(nr.height()) * 0.36).max(9.0 * zoom);
        let mid = nr.center().y;
        let (top, bottom) = (mid - half, mid + half);
        let k = (half * 0.55).max(4.0 * zoom);
        let tip = x + w * 1.5 * dir;
        let brace = style.line.unwrap_or_else(|| mix(bg, theme.text, 0.26));
        let d = format!(
            "M {:.1} {:.1} C {:.1} {:.1} {:.1} {:.1} {:.1} {:.1} C {:.1} {:.1} {:.1} {:.1} {:.1} {:.1}",
            x,
            top,
            x + w * dir,
            top,
            x + w * dir,
            mid - k,
            tip,
            mid,
            x + w * dir,
            mid + k,
            x + w * dir,
            bottom,
            x,
            bottom
        );
        out.push_str(&format!(
            "<path d=\"{d}\" fill=\"none\" stroke=\"{}\" stroke-width=\"{:.1}\"/>",
            css(brace),
            (style.line_width * 1.2).max(0.8) * zoom,
        ));
        let fill = style
            .theme
            .color(meta.branch, mind_palette_color(theme, meta.branch));
        let text_color = style.text_color.unwrap_or_else(|| contrast_text(fill));
        let radius = (7.0 * zoom).min(pr.height() / 2.0);
        out.push_str(&format!(
            "<rect x=\"{:.1}\" y=\"{:.1}\" width=\"{:.1}\" height=\"{:.1}\" rx=\"{radius:.1}\" fill=\"{}\" />",
            pr.min.x,
            pr.min.y,
            pr.width(),
            pr.height(),
            css(fill),
        ));
        out.push_str(&format!(
            "<text x=\"{:.1}\" y=\"{:.1}\" text-anchor=\"middle\" dominant-baseline=\"central\" font-size=\"{:.1}\" fill=\"{}\">{}</text>",
            pr.center().x,
            pr.center().y,
            style.font_size as f32 * node_font_scale(meta.depth) * zoom,
            css(text_color),
            esc(s.galley.text()),
        ));
    }
    // 标注：节点上方的红色气泡 + 小尾巴
    for note in &layout.annotations {
        if hidden.get(note.node).copied().unwrap_or(false) {
            continue;
        }
        let node = &layout.nodes[note.node];
        let nr = Rect::from_center_size(node.center, node.size);
        let br = mind_annotation_rect(nr, note.size, zoom);
        let cx = nr.center().x;
        out.push_str(&format!(
            "<polygon points=\"{:.1},{:.1} {:.1},{:.1} {:.1},{:.1}\" fill=\"{}\"/>",
            cx - 5.0 * zoom,
            br.bottom() - 1.0,
            cx + 5.0 * zoom,
            br.bottom() - 1.0,
            cx,
            nr.top() - 1.0,
            css(annotation_fill()),
        ));
        out.push_str(&format!(
            "<rect x=\"{:.1}\" y=\"{:.1}\" width=\"{:.1}\" height=\"{:.1}\" rx=\"{:.1}\" fill=\"{}\" />",
            br.min.x,
            br.min.y,
            br.width(),
            br.height(),
            (8.0 * zoom).min(br.height() / 2.0),
            css(annotation_fill()),
        ));
        out.push_str(&format!(
            "<text x=\"{:.1}\" y=\"{:.1}\" text-anchor=\"middle\" dominant-baseline=\"central\" font-size=\"{:.1}\" fill=\"#ffffff\">{}</text>",
            br.center().x,
            br.center().y,
            style.font_size as f32
                * node_font_scale(layout.metas[note.node].depth)
                * zoom,
            esc(note.galley.text()),
        ));
    }
    let wm = style.watermark.trim();
    if !wm.is_empty() {
        out.push_str(&format!(
            "<text x=\"{:.1}\" y=\"{:.1}\" text-anchor=\"middle\" font-size=\"{:.1}\" fill=\"{}\" opacity=\"0.18\" transform=\"rotate(-26 {:.1} {:.1})\">{}</text>",
            w / 2.0,
            h / 2.0,
            style.font_size as f32 * 3.0 * zoom,
            css(style.text_color.unwrap_or(theme.dim)),
            w / 2.0,
            h / 2.0,
            esc(wm),
        ));
    }
    out.push_str("</svg>");
    out
}
