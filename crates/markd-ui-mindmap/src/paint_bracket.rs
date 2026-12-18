use super::*;
use crate::prelude::*;

/// 括号图：三种基本样式（卡片 / 文字 / 手绘）的节点与花括号连线。
///
/// 画布和 SVG 导出共用这里的几何采样，保证两侧图形完全一致。

/// 括号图文字样式里中心主题的双下划线颜色：比中心填充色略亮一点。
pub fn bracket_root_rule_color(style: &MindStyle, theme: &Theme) -> Color32 {
    mix(bracket_root_color(style, theme), Color32::WHITE, 0.08)
}

/// 括号图中心主题的填充色。浅色中心（部分主题的 0 号色接近白）时改用 1 号色，
/// 避免实心卡片在画布上看不见。
pub fn bracket_root_color(style: &MindStyle, theme: &Theme) -> Color32 {
    let c = style.theme.color(0, mind_palette_color(theme, 0));
    if luminance(c) > 0.88 {
        style.theme.color(1, mind_palette_color(theme, 1))
    } else {
        c
    }
}

/// 括号图某个分支的颜色。
pub fn bracket_branch_color(style: &MindStyle, theme: &Theme, branch: usize) -> Color32 {
    style.theme.color(branch, mind_palette_color(theme, branch))
}

/// 子主题浅色胶囊：和参考图一样取 18% 的分支色。
pub fn bracket_tint(canvas: Color32, branch: Color32) -> Color32 {
    mix(canvas, branch, 0.18)
}

/// 简单确定性伪随机，手绘抖动只依赖节点行号，滚动重绘不会闪烁。
fn bracket_jitter(seed: u64, k: usize, amp: f32) -> egui::Vec2 {
    let mut h = seed
        .wrapping_mul(6364136223846793005)
        .wrapping_add((k as u64).wrapping_mul(1442695040888963407));
    h ^= h >> 33;
    h = h.wrapping_mul(0xff51afd7ed558ccd);
    h ^= h >> 33;
    h = h.wrapping_mul(0xc4ceb9fe1a85ec53);
    h ^= h >> 33;
    let x = ((h & 0xffff) as f32 / 65535.0 - 0.5) * 2.0 * amp;
    let y = (((h >> 16) & 0xffff) as f32 / 65535.0 - 0.5) * 2.0 * amp;
    egui::vec2(x, y)
}

/// 圆角矩形轮廓采样点；`sketch` 时每个点加一点抖动，形成手绘边缘。
pub fn bracket_round_rect_points(rect: Rect, radius: f32, sketch: bool, seed: u64) -> Vec<Pos2> {
    let r = radius
        .min(rect.width() / 2.0)
        .min(rect.height() / 2.0)
        .max(0.0);
    let mut pts = Vec::new();
    let corners = [
        (
            egui::pos2(rect.right() - r, rect.top() + r),
            -std::f32::consts::FRAC_PI_2,
            0.0,
        ),
        (
            egui::pos2(rect.right() - r, rect.bottom() - r),
            0.0,
            std::f32::consts::FRAC_PI_2,
        ),
        (
            egui::pos2(rect.left() + r, rect.bottom() - r),
            std::f32::consts::FRAC_PI_2,
            std::f32::consts::PI,
        ),
        (
            egui::pos2(rect.left() + r, rect.top() + r),
            std::f32::consts::PI,
            1.5 * std::f32::consts::PI,
        ),
    ];
    for (center, a0, a1) in corners {
        let n = (((a1 - a0) * r / 5.0).ceil() as usize).max(2);
        for i in 0..=n {
            let t = a0 + (a1 - a0) * i as f32 / n as f32;
            pts.push(egui::pos2(center.x + r * t.cos(), center.y + r * t.sin()));
        }
    }
    if sketch {
        let amp = (rect.width().min(rect.height()) * 0.012).clamp(0.5, 2.2);
        for (k, p) in pts.iter_mut().enumerate() {
            *p += bracket_jitter(seed, k, amp);
        }
    }
    pts
}

/// 手绘圆形轮廓采样点。
pub fn bracket_circle_points(rect: Rect, sketch: bool, seed: u64) -> Vec<Pos2> {
    let center = rect.center();
    let r = (rect.width().min(rect.height()) / 2.0 - 1.0).max(2.0);
    let n = 72;
    let mut pts = Vec::with_capacity(n);
    for k in 0..n {
        let a = std::f32::consts::TAU * k as f32 / n as f32;
        let mut radius = r;
        if sketch {
            // 只在半径方向抖动，圆周保持连续。
            let j = bracket_jitter(seed, k, 1.0);
            radius += j.x * 2.2;
        }
        pts.push(egui::pos2(
            center.x + radius * a.cos(),
            center.y + radius * a.sin(),
        ));
    }
    pts
}

/// 白色斜线纹理：卡片与圆形中心共用，端点已经裁剪在图形内部。
pub fn bracket_hatch_segments(rect: Rect, circle: bool, zoom: f32) -> Vec<[Pos2; 2]> {
    let angle = -0.42_f32;
    let dir = egui::vec2(angle.cos(), angle.sin());
    let normal = egui::vec2(-dir.y, dir.x);
    let center = rect.center();
    let hw = rect.width() / 2.0 - 2.0;
    let hh = rect.height() / 2.0 - 2.0;
    let r = hw.min(hh);
    let spacing = (17.0 * zoom).max(8.0);
    let inset = (2.5 * zoom).max(1.0);
    let mut out = Vec::new();
    let extent = if circle { r } else { hw + hh };
    let mut d = -extent;
    while d <= extent {
        let base = center + normal * d;
        let half = if circle {
            if d.abs() >= r {
                0.0
            } else {
                (r * r - d * d).sqrt() - inset
            }
        } else {
            let tx = if dir.x.abs() > 1e-4 {
                hw / dir.x.abs()
            } else {
                f32::INFINITY
            };
            let ty = if dir.y.abs() > 1e-4 {
                hh / dir.y.abs()
            } else {
                f32::INFINITY
            };
            tx.min(ty) - inset
        };
        if half > 2.0 {
            out.push([base - dir * half, base + dir * half]);
        }
        d += spacing;
    }
    out
}

/// 花括号的两段采样点：上段与下段分开，方便分别上色。
pub fn bracket_brace_points(
    spine_x: f32,
    dir: f32,
    top: f32,
    cusp: f32,
    bottom: f32,
    zoom: f32,
) -> (Vec<Pos2>, Vec<Pos2>) {
    let tip = (11.0 * zoom).max(4.0);
    let k = ((cusp - top).abs() / 2.0)
        .clamp(3.0 * zoom, 15.0 * zoom)
        .min((bottom - top).abs() / 2.0);
    let bezier = |a: Pos2, b: Pos2, c: Pos2, d: Pos2, n: usize| -> Vec<Pos2> {
        (0..=n)
            .map(|i| {
                let t = i as f32 / n as f32;
                let u = 1.0 - t;
                egui::pos2(
                    u * u * u * a.x
                        + 3.0 * u * u * t * b.x
                        + 3.0 * u * t * t * c.x
                        + t * t * t * d.x,
                    u * u * u * a.y
                        + 3.0 * u * u * t * b.y
                        + 3.0 * u * t * t * c.y
                        + t * t * t * d.y,
                )
            })
            .collect()
    };
    let mut upper = bezier(
        egui::pos2(spine_x + dir * tip, top),
        egui::pos2(spine_x, top),
        egui::pos2(spine_x, top),
        egui::pos2(spine_x, top + k),
        8,
    );
    upper.push(egui::pos2(spine_x, cusp - k));
    upper.extend(bezier(
        egui::pos2(spine_x, cusp - k),
        egui::pos2(spine_x, cusp),
        egui::pos2(spine_x, cusp),
        egui::pos2(spine_x - dir * tip, cusp),
        8,
    ));

    let mut lower = bezier(
        egui::pos2(spine_x - dir * tip, cusp),
        egui::pos2(spine_x, cusp),
        egui::pos2(spine_x, cusp),
        egui::pos2(spine_x, cusp + k),
        8,
    );
    lower.push(egui::pos2(spine_x, bottom - k));
    lower.extend(bezier(
        egui::pos2(spine_x, bottom - k),
        egui::pos2(spine_x, bottom),
        egui::pos2(spine_x, bottom),
        egui::pos2(spine_x + dir * tip, bottom),
        8,
    ));
    (upper, lower)
}

/// 手绘笔触：把采样点做轻微抖动后逐段画线，并补圆点消除折角。
fn paint_rough_polyline(p: &egui::Painter, pts: &[Pos2], stroke: Stroke, seed: u64) {
    if pts.len() < 2 {
        return;
    }
    let mut prev = pts[0];
    for (k, &pt) in pts.iter().enumerate().skip(1) {
        let j = bracket_jitter(seed, k, 0.8);
        let cur = pt + j;
        p.line_segment([prev, cur], stroke);
        p.circle_filled(cur, stroke.width * 0.5, stroke.color);
        prev = cur;
    }
}

/// 每个父节点的一组可见子节点，供花括号分组绘制。
pub fn bracket_kid_groups(layout: &MindLayout, hidden: &[bool]) -> Vec<(usize, Vec<usize>)> {
    let mut groups: Vec<(usize, Vec<usize>)> = Vec::new();
    for (i, meta) in layout.metas.iter().enumerate() {
        let Some(parent) = meta.parent else { continue };
        if hidden[i] || hidden[parent] || layout.nodes[i].size.x <= 0.0 {
            continue;
        }
        match groups.iter_mut().find(|(p, _)| *p == parent) {
            Some((_, kids)) => kids.push(i),
            None => groups.push((parent, vec![i])),
        }
    }
    for (_, kids) in &mut groups {
        kids.sort_by(|&a, &b| {
            layout.nodes[a]
                .center
                .y
                .total_cmp(&layout.nodes[b].center.y)
        });
    }
    groups
}

/// 画一组花括号：上段用最上方子节点的颜色，下段用最下方子节点的颜色。
/// 中间的子节点由花括号的尖角指向，不再单独拉线，和参考图一致。
pub fn paint_bracket_connections(
    p: &egui::Painter,
    style: &MindStyle,
    theme: &Theme,
    origin: Pos2,
    layout: &MindLayout,
    hidden: &[bool],
    visible: Rect,
    zoom: f32,
) {
    let sketch = style.skeleton.bracket_style().is_some_and(|b| b.sketch());
    let width = (2.3 * zoom).max(1.4);
    for (parent, kids) in bracket_kid_groups(layout, hidden) {
        let parent_rect = Rect::from_center_size(
            origin + layout.nodes[parent].center.to_vec2(),
            layout.nodes[parent].size,
        );
        let side = layout.metas[kids[0]].side.signum();
        let dir = if side >= 0 { 1.0 } else { -1.0 };
        let parent_edge = parent_rect.center().x + side as f32 * parent_rect.width() / 2.0;
        let kid_edge = kids
            .iter()
            .map(|&k| {
                let r = Rect::from_center_size(
                    origin + layout.nodes[k].center.to_vec2(),
                    layout.nodes[k].size,
                );
                r.center().x - dir * r.width() / 2.0
            })
            .fold(
                if dir > 0.0 {
                    f32::INFINITY
                } else {
                    f32::NEG_INFINITY
                },
                |m, x| if dir > 0.0 { m.min(x) } else { m.max(x) },
            );
        let spine = (parent_edge + kid_edge) / 2.0;
        let top = origin.y + layout.nodes[kids[0]].center.y;
        let bottom = origin.y + layout.nodes[*kids.last().unwrap()].center.y;
        let (top, bottom) = if (bottom - top).abs() < 1.0 {
            let h = layout.nodes[kids[0]].size.y / 2.0;
            let half = (h * 0.75).max(10.0 * zoom);
            (top - half, bottom + half)
        } else {
            (top, bottom)
        };
        let cusp = (parent_rect.center().y).clamp(top + 1.0, bottom - 1.0);
        if !Rect::from_min_max(
            egui::pos2(spine - 16.0 * zoom, top - 4.0 * zoom),
            egui::pos2(spine + 16.0 * zoom, bottom + 4.0 * zoom),
        )
        .intersects(visible)
        {
            continue;
        }
        let (upper, lower) = bracket_brace_points(spine, dir, top, cusp, bottom, zoom);
        let top_branch = layout.metas[kids[0]].branch;
        let bottom_branch = layout.metas[*kids.last().unwrap()].branch;
        let top_color = style
            .line
            .unwrap_or_else(|| bracket_branch_color(style, theme, top_branch));
        let bottom_color = style
            .line
            .unwrap_or_else(|| bracket_branch_color(style, theme, bottom_branch));
        for (pts, color) in [(upper, top_color), (lower, bottom_color)] {
            let stroke = Stroke::new(width, color);
            if sketch {
                paint_rough_polyline(p, &pts, stroke, parent as u64 * 31 + kids.len() as u64);
            } else {
                if let (Some(first), Some(last)) = (pts.first(), pts.last()) {
                    p.circle_filled(*first, width * 0.5, color);
                    p.circle_filled(*last, width * 0.5, color);
                }
                p.add(egui::Shape::line(pts, stroke));
            }
        }
    }
}

/// 画一个括号图节点。返回值为空，文字由调用方统一排版。
pub fn paint_bracket_node(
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
    let Some(kind) = style.skeleton.bracket_style() else {
        return;
    };
    let canvas = style.canvas_color();
    let text_dark = style
        .text_color
        .unwrap_or_else(|| mind_text_color(style.bg, theme.text));
    let branch = bracket_branch_color(style, theme, meta.branch);
    let root = bracket_root_color(style, theme);
    let text_center = |color: Color32| {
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
    let seed = meta.line as u64 * 2654435761 + meta.depth as u64;
    match kind {
        BracketStyle::Card => {
            if meta.depth == 0 {
                let fill = style.fill.unwrap_or(root);
                p.rect_filled(r, 12.0 * zoom, fill);
                if luminance(fill) > 0.88 {
                    p.rect_stroke(
                        r,
                        12.0 * zoom,
                        Stroke::new(1.0 * zoom, mix(fill, theme.text, 0.3)),
                        egui::StrokeKind::Inside,
                    );
                }
                text_center(style.text_color.unwrap_or_else(|| contrast_text(fill)));
            } else if meta.depth == 1 {
                let fill = style.fill.unwrap_or(branch);
                p.rect_filled(r, 8.0 * zoom, fill);
                text_center(style.text_color.unwrap_or_else(|| contrast_text(fill)));
            } else {
                let fill = bracket_tint(canvas, branch);
                p.rect_filled(r, 6.0 * zoom, fill);
                text_center(text_dark);
            }
        }
        BracketStyle::Text => {
            if meta.depth == 0 {
                let color = if canvas.r() > 200 && canvas.g() > 200 && canvas.b() > 200 {
                    Color32::from_rgb(0x24, 0x26, 0x2B)
                } else {
                    Color32::WHITE
                };
                text_center(style.text_color.unwrap_or(color));
                let rule = style
                    .line
                    .unwrap_or_else(|| bracket_root_rule_color(style, theme));
                let w = r.width().max(24.0 * zoom);
                let x0 = r.center().x - w / 2.0;
                for dy in [14.0_f32, 20.0] {
                    let y = r.bottom() - dy * zoom;
                    p.line_segment(
                        [egui::pos2(x0, y), egui::pos2(x0 + w, y)],
                        Stroke::new(2.1 * zoom, rule),
                    );
                }
            } else if meta.depth == 1 {
                text_center(text_dark);
                let y = r.bottom() - 6.0 * zoom;
                p.line_segment(
                    [
                        egui::pos2(r.left() + 2.0 * zoom, y),
                        egui::pos2(r.right() - 2.0 * zoom, y),
                    ],
                    Stroke::new((3.6 * zoom).max(2.0), branch),
                );
            } else {
                text_center(text_dark);
            }
        }
        BracketStyle::Sketch => {
            if meta.depth == 0 {
                let fill = style.fill.unwrap_or(root);
                let pts = bracket_circle_points(r, true, seed);
                p.add(egui::Shape::convex_polygon(pts, fill, Stroke::NONE));
                for seg in bracket_hatch_segments(r, true, zoom) {
                    p.line_segment(seg, Stroke::new(2.0 * zoom, Color32::from_white_alpha(215)));
                }
                text_center(style.text_color.unwrap_or_else(|| contrast_text(fill)));
            } else if meta.depth == 1 {
                let fill = style.fill.unwrap_or(branch);
                let pts = bracket_round_rect_points(r.shrink(1.0 * zoom), 8.0 * zoom, true, seed);
                p.add(egui::Shape::convex_polygon(pts, fill, Stroke::NONE));
                for seg in bracket_hatch_segments(r, false, zoom) {
                    p.line_segment(seg, Stroke::new(1.8 * zoom, Color32::from_white_alpha(215)));
                }
                text_center(style.text_color.unwrap_or_else(|| contrast_text(fill)));
            } else {
                text_center(text_dark);
            }
        }
    }
    if selected {
        if meta.depth == 0 && kind.sketch() {
            p.circle_stroke(
                r.center(),
                r.width().min(r.height()) / 2.0 + 2.0 * zoom,
                selection_stroke(zoom),
            );
        } else {
            p.rect_stroke(
                r.expand(2.0 * zoom),
                8.0 * zoom,
                selection_stroke(zoom),
                egui::StrokeKind::Inside,
            );
        }
    }
}

/// SVG 导出：括号图节点的形状与纹理。文字由调用方统一输出。
/// 返回值是文字颜色。
pub fn emit_bracket_node_svg(
    out: &mut String,
    style: &MindStyle,
    theme: &Theme,
    meta: &NodeMeta,
    r: Rect,
    zoom: f32,
) -> Color32 {
    let Some(kind) = style.skeleton.bracket_style() else {
        return theme.text;
    };
    let hex = |c: Color32| format!("#{:02x}{:02x}{:02x}", c.r(), c.g(), c.b());
    let canvas = style.canvas_color();
    let text_dark = style
        .text_color
        .unwrap_or_else(|| mind_text_color(style.bg, theme.text));
    let branch = bracket_branch_color(style, theme, meta.branch);
    let root = bracket_root_color(style, theme);
    let seed = meta.line as u64 * 2654435761 + meta.depth as u64;
    let polygon = |out: &mut String, pts: &[Pos2], fill: Color32| {
        let attr = pts
            .iter()
            .map(|p| format!("{:.1},{:.1}", p.x, p.y))
            .collect::<Vec<_>>()
            .join(" ");
        out.push_str(&format!(
            "<polygon points=\"{attr}\" fill=\"{}\" />",
            hex(fill)
        ));
    };
    let hatch = |out: &mut String, circle: bool| {
        for seg in bracket_hatch_segments(r, circle, zoom) {
            out.push_str(&format!(
                "<line x1=\"{:.1}\" y1=\"{:.1}\" x2=\"{:.1}\" y2=\"{:.1}\" stroke=\"#ffffff\" stroke-opacity=\"0.84\" stroke-width=\"{:.1}\" stroke-linecap=\"round\"/>",
                seg[0].x,
                seg[0].y,
                seg[1].x,
                seg[1].y,
                (if circle { 2.0 } else { 1.8 } * zoom).max(0.8)
            ));
        }
    };
    match kind {
        BracketStyle::Card => {
            if meta.depth == 0 {
                let fill = style.fill.unwrap_or(root);
                out.push_str(&format!(
                    "<rect x=\"{:.1}\" y=\"{:.1}\" width=\"{:.1}\" height=\"{:.1}\" rx=\"{:.1}\" fill=\"{}\" />",
                    r.min.x,
                    r.min.y,
                    r.width(),
                    r.height(),
                    12.0 * zoom,
                    hex(fill)
                ));
                style.text_color.unwrap_or_else(|| contrast_text(fill))
            } else if meta.depth == 1 {
                let fill = style.fill.unwrap_or(branch);
                out.push_str(&format!(
                    "<rect x=\"{:.1}\" y=\"{:.1}\" width=\"{:.1}\" height=\"{:.1}\" rx=\"{:.1}\" fill=\"{}\" />",
                    r.min.x,
                    r.min.y,
                    r.width(),
                    r.height(),
                    8.0 * zoom,
                    hex(fill)
                ));
                style.text_color.unwrap_or_else(|| contrast_text(fill))
            } else {
                let fill = bracket_tint(canvas, branch);
                out.push_str(&format!(
                    "<rect x=\"{:.1}\" y=\"{:.1}\" width=\"{:.1}\" height=\"{:.1}\" rx=\"{:.1}\" fill=\"{}\" />",
                    r.min.x,
                    r.min.y,
                    r.width(),
                    r.height(),
                    6.0 * zoom,
                    hex(fill)
                ));
                text_dark
            }
        }
        BracketStyle::Text => {
            if meta.depth == 0 {
                let rule = style
                    .line
                    .unwrap_or_else(|| bracket_root_rule_color(style, theme));
                let w = r.width().max(24.0 * zoom);
                let x0 = r.center().x - w / 2.0;
                for dy in [14.0_f32, 20.0] {
                    let y = r.bottom() - dy * zoom;
                    out.push_str(&format!(
                        "<line x1=\"{x0:.1}\" y1=\"{y:.1}\" x2=\"{:.1}\" y2=\"{y:.1}\" stroke=\"{}\" stroke-width=\"{:.1}\" stroke-linecap=\"round\"/>",
                        x0 + w,
                        hex(rule),
                        (2.1 * zoom).max(1.0)
                    ));
                }
                if canvas.r() > 200 && canvas.g() > 200 && canvas.b() > 200 {
                    style
                        .text_color
                        .unwrap_or(Color32::from_rgb(0x24, 0x26, 0x2B))
                } else {
                    style.text_color.unwrap_or(Color32::WHITE)
                }
            } else if meta.depth == 1 {
                let y = r.bottom() - 6.0 * zoom;
                out.push_str(&format!(
                    "<line x1=\"{:.1}\" y1=\"{y:.1}\" x2=\"{:.1}\" y2=\"{y:.1}\" stroke=\"{}\" stroke-width=\"{:.1}\" stroke-linecap=\"round\"/>",
                    r.left() + 2.0 * zoom,
                    r.right() - 2.0 * zoom,
                    hex(branch),
                    (3.6 * zoom).max(2.0)
                ));
                text_dark
            } else {
                text_dark
            }
        }
        BracketStyle::Sketch => {
            if meta.depth == 0 {
                let fill = style.fill.unwrap_or(root);
                let pts = bracket_circle_points(r, true, seed);
                polygon(out, &pts, fill);
                hatch(out, true);
                style.text_color.unwrap_or_else(|| contrast_text(fill))
            } else if meta.depth == 1 {
                let fill = style.fill.unwrap_or(branch);
                let pts = bracket_round_rect_points(r.shrink(1.0 * zoom), 8.0 * zoom, true, seed);
                polygon(out, &pts, fill);
                hatch(out, false);
                style.text_color.unwrap_or_else(|| contrast_text(fill))
            } else {
                text_dark
            }
        }
    }
}

/// SVG 导出：括号图的花括号连线。
pub fn emit_bracket_connections_svg(
    out: &mut String,
    style: &MindStyle,
    theme: &Theme,
    layout: &MindLayout,
    hidden: &[bool],
    zoom: f32,
) {
    fn css(c: Color32) -> String {
        format!("#{:02x}{:02x}{:02x}", c.r(), c.g(), c.b())
    }
    let width = (2.3 * zoom).max(1.4);
    for (parent, kids) in bracket_kid_groups(layout, hidden) {
        let parent_rect =
            Rect::from_center_size(layout.nodes[parent].center, layout.nodes[parent].size);
        let side = layout.metas[kids[0]].side.signum();
        let dir = if side >= 0 { 1.0 } else { -1.0 };
        let parent_edge = parent_rect.center().x + side as f32 * parent_rect.width() / 2.0;
        let kid_edge = kids
            .iter()
            .map(|&k| {
                let r = Rect::from_center_size(layout.nodes[k].center, layout.nodes[k].size);
                r.center().x - dir * r.width() / 2.0
            })
            .fold(
                if dir > 0.0 {
                    f32::INFINITY
                } else {
                    f32::NEG_INFINITY
                },
                |m, x| if dir > 0.0 { m.min(x) } else { m.max(x) },
            );
        let spine = (parent_edge + kid_edge) / 2.0;
        let top = layout.nodes[kids[0]].center.y;
        let bottom = layout.nodes[*kids.last().unwrap()].center.y;
        let (top, bottom) = if (bottom - top).abs() < 1.0 {
            let h = layout.nodes[kids[0]].size.y / 2.0;
            let half = (h * 0.75).max(10.0 * zoom);
            (top - half, bottom + half)
        } else {
            (top, bottom)
        };
        let cusp = parent_rect.center().y.clamp(top + 1.0, bottom - 1.0);
        let (upper, lower) = bracket_brace_points(spine, dir, top, cusp, bottom, zoom);
        let top_branch = layout.metas[kids[0]].branch;
        let bottom_branch = layout.metas[*kids.last().unwrap()].branch;
        let top_color = style
            .line
            .unwrap_or_else(|| bracket_branch_color(style, theme, top_branch));
        let bottom_color = style
            .line
            .unwrap_or_else(|| bracket_branch_color(style, theme, bottom_branch));
        for (pts, color) in [(upper, top_color), (lower, bottom_color)] {
            let attr = pts
                .iter()
                .map(|p| format!("{:.1},{:.1}", p.x, p.y))
                .collect::<Vec<_>>()
                .join(" ");
            let dash = " stroke-linecap=\"round\" stroke-linejoin=\"round\"";
            out.push_str(&format!(
                "<polyline points=\"{attr}\" fill=\"none\" stroke=\"{}\" stroke-width=\"{width:.1}\"{dash}/>",
                css(color)
            ));
        }
    }
}
