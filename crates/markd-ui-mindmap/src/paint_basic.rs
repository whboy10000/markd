use crate::prelude::*;
use super::*;

// 基础思维导图 12 种预设：节点形状、连线走线与 SVG 导出。
//
// 节点形态、配色、线宽和锚点都按参考图固定，画布与 SVG 共用同一套几何。

/// 手绘时间轴右上角的两笔手绘符号。
pub fn paint_timeline_sketch_mark(
    p: &egui::Painter,
    origin: Pos2,
    layout: &MindLayout,
    theme: &Theme,
    zoom: f32,
) {
    let x = origin.x + layout.size.x - 30.0 * zoom;
    let y = origin.y + 30.0 * zoom;
    let stroke = Stroke::new(1.6 * zoom, theme.accent);
    for (x0, y0, cx, cy, x1, y1) in [
        (-14.0, 6.0, -7.0, -10.0, 0.0, 2.0),
        (-4.0, 10.0, 3.0, -6.0, 10.0, 6.0),
    ] {
        p.add(egui::epaint::QuadraticBezierShape::from_points_stroke(
            [
                Pos2::new(x + x0 * zoom, y + y0 * zoom),
                Pos2::new(x + cx * zoom, y + cy * zoom),
                Pos2::new(x + x1 * zoom, y + y1 * zoom),
            ],
            false,
            Color32::TRANSPARENT,
            stroke,
        ));
    }
}

/// 中心主题最大、一级分支次之、子主题更小；12 种样式保持一致。
pub fn basic_font_scale(depth: usize) -> f32 {
    match depth {
        0 => 1.8,
        1 => 1.0,
        _ => 0.8,
    }
}

/// 估算标签占用：中文按 1em、西文按 0.56em，避免字体尚未加载时卡片过窄。
pub fn basic_text_estimate(label: &str, font_px: f32) -> Vec2 {
    let mut w = 0.0;
    for ch in label.chars() {
        w += (if ch.is_ascii() { 0.56 } else { 1.0 }) * font_px;
    }
    Vec2::new(w, font_px * 1.2)
}

/// 各预设的节点内边距（左右 / 上下合计）：实心卡、空心卡、胶囊与手绘块不同。
pub fn basic_padding(kind: BasicStyle, depth: usize, zoom: f32) -> (f32, f32) {
    let (x, y) = match kind {
        BasicStyle::Card => match depth {
            0 => (48.0, 30.0),
            1 => (34.0, 18.0),
            _ => (8.0, 24.0),
        },
        BasicStyle::TaperLine => match depth {
            0 => (52.0, 34.0),
            1 => (42.0, 20.0),
            _ => (8.0, 24.0),
        },
        BasicStyle::RoundRule | BasicStyle::SharpRule => match depth {
            0 => (48.0, 30.0),
            1 => (42.0, 20.0),
            _ => (8.0, 24.0),
        },
        BasicStyle::HollowCards => match depth {
            0 => (52.0, 34.0),
            1 => (40.0, 22.0),
            _ => (42.0, 20.0),
        },
        BasicStyle::SketchEllipse => match depth {
            0 => (90.0, 70.0),
            1 => (42.0, 40.0),
            _ => (8.0, 24.0),
        },
        BasicStyle::SpineRight => match depth {
            0 => (48.0, 30.0),
            1 => (34.0, 18.0),
            _ => (8.0, 12.0),
        },
        BasicStyle::LongLine => match depth {
            0 => (48.0, 30.0),
            1 => (42.0, 20.0),
            _ => (8.0, 24.0),
        },
        BasicStyle::CapsuleRight => match depth {
            0 => (92.0, 32.0),
            1 => (42.0, 20.0),
            _ => (8.0, 12.0),
        },
        BasicStyle::CardRight => match depth {
            0 => (52.0, 34.0),
            1 => (34.0, 18.0),
            _ => (8.0, 12.0),
        },
        BasicStyle::BrushRight | BasicStyle::HatchRight => match depth {
            0 => (54.0, 30.0),
            1 => (34.0, 18.0),
            _ => (8.0, 12.0),
        },
    };
    (x * zoom, y * zoom)
}

/// 中心主题填充色；部分主题的 0 号色接近白色时退回 1 号色。
pub fn basic_root_color(style: &MindStyle, theme: &Theme) -> Color32 {
    let c = style.theme.color(0, mind_palette_color(theme, 0));
    if luminance(c) > 0.88 {
        style.theme.color(1, mind_palette_color(theme, 1))
    } else {
        c
    }
}

/// 分支颜色：双侧样式把左右两侧的取色顺序对调成参考图的样子。
pub fn basic_branch_color(
    style: &MindStyle,
    theme: &Theme,
    kind: BasicStyle,
    branch: usize,
) -> Color32 {
    let idx = if kind.two_sided() {
        match branch {
            1 => 1,
            2 => 3,
            3 => 2,
            4 => 4,
            b => b,
        }
    } else {
        branch
    };
    style.theme.color(idx, mind_palette_color(theme, idx))
}

/// 浅色主题下的正文墨色，与参考图的 `#332F2E` 一致。
pub fn basic_body_text(style: &MindStyle, theme: &Theme) -> Color32 {
    style.text_color.unwrap_or_else(|| {
        if theme.kind.is_dark() {
            theme.text
        } else {
            Color32::from_rgb(0x33, 0x2F, 0x2E)
        }
    })
}

/// 实色块上的文字：深色块用白字，浅色块用参考图的深墨色。
pub fn basic_text_on(fill: Color32) -> Color32 {
    if luminance(fill) < 0.55 {
        Color32::WHITE
    } else {
        Color32::from_rgb(0x33, 0x2F, 0x2E)
    }
}

/// 文字压线样式里，连线相对节点底部的内缩量（px，未乘 zoom）。
pub fn basic_rule_inset(kind: BasicStyle, depth: usize) -> f32 {
    match kind {
        BasicStyle::TaperLine | BasicStyle::RoundRule | BasicStyle::SharpRule
        | BasicStyle::LongLine => {
            if depth >= 1 {
                4.0
            } else {
                0.0
            }
        }
        _ => 0.0,
    }
}

/// 文字相对节点中心的抬升量（px，未乘 zoom）：文字压在连线上方。
pub fn basic_text_lift(kind: BasicStyle, depth: usize) -> f32 {
    match kind {
        BasicStyle::Card | BasicStyle::SketchEllipse => {
            if depth >= 2 {
                18.0
            } else {
                0.0
            }
        }
        BasicStyle::TaperLine | BasicStyle::RoundRule | BasicStyle::SharpRule
        | BasicStyle::LongLine => {
            if depth >= 1 {
                3.0
            } else {
                0.0
            }
        }
        _ => 0.0,
    }
}

/// 节点连线所在的 y：文字压线的节点取底部内缩，其余取节点中线。
fn line_y(kind: BasicStyle, depth: usize, r: Rect, zoom: f32) -> f32 {
    let inset = basic_rule_inset(kind, depth) * zoom;
    if inset > 0.0 {
        r.bottom() - inset
    } else {
        r.center().y
    }
}

fn side_edge_x(r: Rect, side: i8, outer: bool) -> f32 {
    match (side >= 0, outer) {
        (true, true) => r.right(),
        (true, false) => r.left(),
        (false, true) => r.left(),
        (false, false) => r.right(),
    }
}

fn css(color: Color32) -> String {
    format!("#{:02x}{:02x}{:02x}", color.r(), color.g(), color.b())
}

/// 确定性抖动：同一个节点每帧的锯齿完全一致。
fn jitter(seed: f32, k: usize, amp: f32) -> f32 {
    let v = (seed * 12.9898 + k as f32 * 78.233).sin() * 43758.5453;
    (v - v.floor() - 0.5) * 2.0 * amp
}

fn jagged_ellipse_points(r: Rect, seed: f32, amp: f32, n: usize) -> Vec<Pos2> {
    (0..n)
        .map(|k| {
            let a = std::f32::consts::TAU * k as f32 / n as f32;
            let j = 1.0 + jitter(seed + a * 7.0, k % 5, amp);
            Pos2::new(
                r.center().x + a.cos() * r.width() * 0.5 * j,
                r.center().y + a.sin() * r.height() * 0.5 * j,
            )
        })
        .collect()
}

fn rough_rect_points(r: Rect, seed: f32, amp: f32, freq: f32) -> Vec<Pos2> {
    let steps = 14;
    let mut pts = Vec::with_capacity(steps * 4 + 4);
    for k in 0..=steps {
        let t = k as f32 / steps as f32;
        let x = r.left() + r.width() * t;
        pts.push(Pos2::new(x, r.top() + jitter(seed + x * freq, k, amp)));
    }
    for k in 1..=steps {
        let t = k as f32 / steps as f32;
        let y = r.top() + r.height() * t;
        pts.push(Pos2::new(r.right() + jitter(seed * 1.7 + y * freq, k, amp), y));
    }
    for k in 1..=steps {
        let t = 1.0 - k as f32 / steps as f32;
        let x = r.left() + r.width() * t;
        pts.push(Pos2::new(x, r.bottom() + jitter(seed * 2.3 + x * freq, k, amp)));
    }
    for k in 1..=steps {
        let t = 1.0 - k as f32 / steps as f32;
        let y = r.top() + r.height() * t;
        pts.push(Pos2::new(r.left() + jitter(seed * 3.1 + y * freq, k, amp), y));
    }
    pts
}

/// 45° 排线在矩形内的截线段。
fn hatch_segments(r: Rect, spacing: f32) -> Vec<(Pos2, Pos2)> {
    let inset = (r.width().min(r.height()) * 0.10).max(2.0);
    let inner = r.shrink(inset);
    let (w, h) = (inner.width(), inner.height());
    if w <= 0.0 || h <= 0.0 {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut d = -w + spacing;
    while d < h {
        let x0 = inner.left() + (-d).max(0.0);
        let y0 = inner.top() + (d + (x0 - inner.left()));
        let x1 = inner.left() + (h - d).min(w);
        let y1 = inner.top() + d + (x1 - inner.left());
        if (x1 - x0).abs() > 0.5 && (y1 - y0).abs() > 0.5 {
            out.push((Pos2::new(x0, y0), Pos2::new(x1, y1)));
        }
        d += spacing;
    }
    out
}

fn paint_hatch(p: &egui::Painter, r: Rect, fill: Color32, zoom: f32) {
    let color = mix(fill, Color32::WHITE, 0.42);
    let spacing = (10.0 * zoom).max(5.0);
    for (a, b) in hatch_segments(r, spacing) {
        p.line_segment([a, b], Stroke::new((1.3 * zoom).max(0.8), color));
    }
}

fn paint_brush_streaks(p: &egui::Painter, r: Rect, fill: Color32, zoom: f32) {
    let color = mix(fill, Color32::WHITE, 0.45);
    let inset = (7.0 * zoom).max(3.0);
    let x0 = r.left() + inset;
    let x1 = r.right() - inset;
    if x1 <= x0 {
        return;
    }
    for k in 0..4 {
        let y = r.top() + r.height() * (0.22 + 0.18 * k as f32);
        let a = x0 + ((k % 2) as f32) * 6.0 * zoom;
        let b = x1 - ((k % 3) as f32) * 8.0 * zoom;
        if b > a {
            p.line_segment(
                [Pos2::new(a, y), Pos2::new(b, y)],
                Stroke::new((1.4 * zoom).max(0.8), color),
            );
        }
    }
}

fn emit_hatch_svg(out: &mut String, r: Rect, fill: Color32, zoom: f32) {
    let color = css(mix(fill, Color32::WHITE, 0.42));
    let spacing = (10.0 * zoom).max(5.0);
    for (a, b) in hatch_segments(r, spacing) {
        out.push_str(&format!(
            "<line x1=\"{:.1}\" y1=\"{:.1}\" x2=\"{:.1}\" y2=\"{:.1}\" stroke=\"{color}\" stroke-width=\"{:.1}\"/>",
            a.x,
            a.y,
            b.x,
            b.y,
            (1.3 * zoom).max(0.8)
        ));
    }
}

fn emit_brush_streaks_svg(out: &mut String, r: Rect, fill: Color32, zoom: f32) {
    let color = css(mix(fill, Color32::WHITE, 0.45));
    let inset = (7.0 * zoom).max(3.0);
    let x0 = r.left() + inset;
    let x1 = r.right() - inset;
    if x1 <= x0 {
        return;
    }
    for k in 0..4 {
        let y = r.top() + r.height() * (0.22 + 0.18 * k as f32);
        let a = x0 + ((k % 2) as f32) * 6.0 * zoom;
        let b = x1 - ((k % 3) as f32) * 8.0 * zoom;
        if b > a {
            out.push_str(&format!(
                "<line x1=\"{a:.1}\" y1=\"{y:.1}\" x2=\"{b:.1}\" y2=\"{y:.1}\" stroke=\"{color}\" stroke-width=\"{:.1}\"/>",
                (1.4 * zoom).max(0.8)
            ));
        }
    }
}

/// 基础思维导图：SVG 导出的节点形状，返回文字颜色。
pub fn emit_basic_node_svg(
    out: &mut String,
    style: &MindStyle,
    theme: &Theme,
    meta: &NodeMeta,
    r: Rect,
    zoom: f32,
) -> Color32 {
    let Some(kind) = style.skeleton.basic_style() else {
        return theme.text;
    };
    let root_fill = basic_root_color(style, theme);
    let branch = if meta.depth == 0 {
        root_fill
    } else {
        basic_branch_color(style, theme, kind, meta.branch)
    };
    let canvas = style.bg.unwrap_or(Color32::WHITE);
    let card = if luminance(canvas) < 0.5 {
        mix(canvas, Color32::WHITE, 0.08)
    } else {
        Color32::WHITE
    };
    let body = basic_body_text(style, theme);
    let solid = |out: &mut String, fill: Color32, radius: f32| -> Color32 {
        out.push_str(&format!(
            "<rect x=\"{:.1}\" y=\"{:.1}\" width=\"{:.1}\" height=\"{:.1}\" rx=\"{radius:.1}\" fill=\"{}\" />",
            r.min.x,
            r.min.y,
            r.width(),
            r.height(),
            css(fill)
        ));
        style.text_color.unwrap_or_else(|| basic_text_on(fill))
    };
    let hollow = |out: &mut String, radius: f32, width: f32| -> Color32 {
        out.push_str(&format!(
            "<rect x=\"{:.1}\" y=\"{:.1}\" width=\"{:.1}\" height=\"{:.1}\" rx=\"{radius:.1}\" fill=\"{}\" stroke=\"{}\" stroke-width=\"{width:.1}\" />",
            r.min.x,
            r.min.y,
            r.width(),
            r.height(),
            css(card),
            css(branch)
        ));
        body
    };
    let rule = |out: &mut String, width: f32| {
        let y = line_y(kind, meta.depth, r, zoom);
        out.push_str(&format!(
            "<line x1=\"{:.1}\" y1=\"{y:.1}\" x2=\"{:.1}\" y2=\"{y:.1}\" stroke=\"{}\" stroke-width=\"{width:.1}\" stroke-linecap=\"round\"/>",
            r.left() + 2.0 * zoom,
            r.right() - 2.0 * zoom,
            css(branch)
        ));
    };
    let ellipse = |out: &mut String, fill: Color32, jagged: bool| -> Color32 {
        let pts = if jagged {
            jagged_ellipse_points(r, r.center().x * 0.13 + r.center().y * 0.07, 0.035, 72)
        } else {
            jagged_ellipse_points(r, 0.0, 0.0, 72)
        };
        let attr = pts
            .iter()
            .map(|q| format!("{:.1},{:.1}", q.x, q.y))
            .collect::<Vec<_>>()
            .join(" ");
        out.push_str(&format!(
            "<polygon points=\"{attr}\" fill=\"{}\" stroke=\"none\" />",
            css(fill)
        ));
        style.text_color.unwrap_or_else(|| basic_text_on(fill))
    };
    let rough = |out: &mut String, fill: Color32, amp: f32, freq: f32, radius_hint: bool| -> Color32 {
        if radius_hint {
            out.push_str(&format!(
                "<rect x=\"{:.1}\" y=\"{:.1}\" width=\"{:.1}\" height=\"{:.1}\" rx=\"{:.1}\" fill=\"{}\" />",
                r.min.x,
                r.min.y,
                r.width(),
                r.height(),
                (3.0 * zoom).max(1.5),
                css(fill)
            ));
        } else {
            let pts = rough_rect_points(r, r.center().x * 0.09 + r.center().y * 0.05, amp, freq);
            let attr = pts
                .iter()
                .map(|q| format!("{:.1},{:.1}", q.x, q.y))
                .collect::<Vec<_>>()
                .join(" ");
            out.push_str(&format!(
                "<polygon points=\"{attr}\" fill=\"{}\" stroke=\"none\" />",
                css(fill)
            ));
        }
        style.text_color.unwrap_or_else(|| basic_text_on(fill))
    };
    match kind {
        BasicStyle::Card => match meta.depth {
            0 => solid(out, root_fill, (10.0 * zoom).max(3.0)),
            1 => solid(out, branch, (10.0 * zoom).max(3.0)),
            _ => body,
        },
        BasicStyle::TaperLine => {
            if meta.depth == 0 {
                hollow(out, (10.0 * zoom).max(3.0), (3.0 * zoom).max(1.6))
            } else {
                body
            }
        }
        BasicStyle::RoundRule => {
            if meta.depth == 0 {
                solid(out, root_fill, (12.0 * zoom).max(3.0))
            } else {
                if meta.depth == 1 {
                    rule(out, (4.5 * zoom).max(2.0));
                }
                body
            }
        }
        BasicStyle::SharpRule => {
            if meta.depth == 0 {
                solid(out, root_fill, (10.0 * zoom).max(3.0))
            } else {
                if meta.depth == 1 {
                    rule(out, (4.0 * zoom).max(2.0));
                }
                body
            }
        }
        BasicStyle::HollowCards => {
            if meta.depth == 0 {
                hollow(out, (10.0 * zoom).max(3.0), (3.0 * zoom).max(1.6))
            } else {
                hollow(out, (4.0 * zoom).max(2.0), (2.0 * zoom).max(1.0))
            }
        }
        BasicStyle::SketchEllipse => match meta.depth {
            0 => ellipse(out, root_fill, true),
            1 => ellipse(out, branch, true),
            _ => body,
        },
        BasicStyle::SpineRight => match meta.depth {
            0 => solid(out, root_fill, (10.0 * zoom).max(3.0)),
            1 => solid(out, branch, (10.0 * zoom).max(3.0)),
            _ => body,
        },
        BasicStyle::LongLine => {
            if meta.depth == 0 {
                solid(out, root_fill, (10.0 * zoom).max(3.0))
            } else {
                body
            }
        }
        BasicStyle::CapsuleRight => {
            if meta.depth == 0 {
                hollow(out, r.height() * 0.5, (3.0 * zoom).max(1.6))
            } else {
                body
            }
        }
        BasicStyle::CardRight => match meta.depth {
            0 => hollow(out, (10.0 * zoom).max(3.0), (3.0 * zoom).max(1.6)),
            1 => solid(out, branch, (10.0 * zoom).max(3.0)),
            _ => body,
        },
        BasicStyle::BrushRight => match meta.depth {
            0 => {
                let c = rough(out, root_fill, 1.6 * zoom, 0.35, false);
                emit_brush_streaks_svg(out, r, root_fill, zoom);
                c
            }
            1 => {
                let c = rough(out, branch, 1.6 * zoom, 0.35, false);
                emit_brush_streaks_svg(out, r, branch, zoom);
                c
            }
            _ => body,
        },
        BasicStyle::HatchRight => match meta.depth {
            0 => {
                let c = rough(out, root_fill, 1.1 * zoom, 1.1, false);
                emit_hatch_svg(out, r, root_fill, zoom);
                c
            }
            1 => {
                let c = rough(out, branch, 1.1 * zoom, 1.1, false);
                emit_hatch_svg(out, r, branch, zoom);
                c
            }
            _ => body,
        },
    }
}

/// 基础思维导图：按 12 种预设绘制节点。
pub fn paint_basic_node(
    p: &egui::Painter,
    style: &MindStyle,
    theme: &Theme,
    meta: &NodeMeta,
    r: Rect,
    galley: &Arc<egui::Galley>,
    zoom: f32,
    selected: bool,
) {
    let Some(kind) = style.skeleton.basic_style() else {
        return;
    };
    let root_fill = basic_root_color(style, theme);
    let branch = if meta.depth == 0 {
        root_fill
    } else {
        basic_branch_color(style, theme, kind, meta.branch)
    };
    let canvas = style.bg.unwrap_or(Color32::WHITE);
    let card = if luminance(canvas) < 0.5 {
        mix(canvas, Color32::WHITE, 0.08)
    } else {
        Color32::WHITE
    };
    let body = basic_body_text(style, theme);
    let lift = basic_text_lift(kind, meta.depth) * zoom;
    let text = |color: Color32| {
        p.galley(
            Pos2::new(
                r.center().x - galley.size().x / 2.0,
                r.center().y - galley.size().y / 2.0 - lift,
            ),
            galley.clone(),
            color,
        );
    };
    let solid_card = |radius: f32, fill: Color32| {
        p.rect_filled(r, radius, fill);
        text(style.text_color.unwrap_or_else(|| basic_text_on(fill)));
    };
    let hollow_card = |radius: f32, stroke_w: f32| {
        p.rect_filled(r, radius, card);
        p.rect_stroke(
            r,
            radius,
            Stroke::new(stroke_w, branch),
            egui::StrokeKind::Inside,
        );
        text(body);
    };
    let rule = |width: f32| {
        let y = line_y(kind, meta.depth, r, zoom);
        p.line_segment(
            [
                Pos2::new(r.left() + 2.0 * zoom, y),
                Pos2::new(r.right() - 2.0 * zoom, y),
            ],
            Stroke::new(width, branch),
        );
    };
    let ellipse = |fill: Color32, jagged: bool| {
        let pts = if jagged {
            jagged_ellipse_points(r, r.center().x * 0.13 + r.center().y * 0.07, 0.035, 72)
        } else {
            jagged_ellipse_points(r, 0.0, 0.0, 72)
        };
        p.add(egui::Shape::convex_polygon(pts, fill, Stroke::NONE));
        text(style.text_color.unwrap_or_else(|| basic_text_on(fill)));
    };
    let rough = |fill: Color32, amp: f32, freq: f32, rounded: bool| {
        if rounded {
            p.rect_filled(r, (3.0 * zoom).max(1.5), fill);
        } else {
            let pts = rough_rect_points(r, r.center().x * 0.09 + r.center().y * 0.05, amp, freq);
            p.add(egui::Shape::convex_polygon(pts, fill, Stroke::NONE));
        }
        text(style.text_color.unwrap_or_else(|| basic_text_on(fill)));
    };
    // 手绘块内部的浅色划痕。
    let scratches = |fill: Color32, count: usize| {
        let color = mix(fill, Color32::WHITE, 0.40);
        for k in 0..count {
            let dx = (k as f32 - (count as f32 - 1.0) * 0.5) * r.width() * 0.16;
            let dy = (k % 3) as f32 * r.height() * 0.11 - r.height() * 0.11;
            let a = Pos2::new(r.center().x + dx - 12.0 * zoom, r.center().y + dy - 4.0 * zoom);
            let b = Pos2::new(r.center().x + dx + 16.0 * zoom, r.center().y + dy + 5.0 * zoom);
            p.line_segment([a, b], Stroke::new((1.2 * zoom).max(0.7), color));
        }
    };
    match kind {
        BasicStyle::Card => match meta.depth {
            0 => solid_card((10.0 * zoom).max(3.0), root_fill),
            1 => solid_card((10.0 * zoom).max(3.0), branch),
            _ => text(body),
        },
        BasicStyle::TaperLine => {
            if meta.depth == 0 {
                hollow_card((10.0 * zoom).max(3.0), (3.0 * zoom).max(1.6));
            } else {
                text(body);
            }
        }
        BasicStyle::RoundRule => {
            if meta.depth == 0 {
                solid_card((12.0 * zoom).max(3.0), root_fill);
            } else {
                if meta.depth == 1 {
                    rule((4.5 * zoom).max(2.0));
                }
                text(body);
            }
        }
        BasicStyle::SharpRule => {
            if meta.depth == 0 {
                solid_card((10.0 * zoom).max(3.0), root_fill);
            } else {
                if meta.depth == 1 {
                    rule((4.0 * zoom).max(2.0));
                }
                text(body);
            }
        }
        BasicStyle::HollowCards => {
            if meta.depth == 0 {
                hollow_card((10.0 * zoom).max(3.0), (3.0 * zoom).max(1.6));
            } else {
                hollow_card((4.0 * zoom).max(2.0), (2.0 * zoom).max(1.0));
            }
        }
        BasicStyle::SketchEllipse => match meta.depth {
            0 => {
                ellipse(root_fill, true);
                scratches(root_fill, 6);
            }
            1 => {
                ellipse(branch, true);
                scratches(branch, 3);
            }
            _ => text(body),
        },
        BasicStyle::SpineRight => match meta.depth {
            0 => solid_card((10.0 * zoom).max(3.0), root_fill),
            1 => solid_card((10.0 * zoom).max(3.0), branch),
            _ => text(body),
        },
        BasicStyle::LongLine => {
            if meta.depth == 0 {
                solid_card((10.0 * zoom).max(3.0), root_fill);
            } else {
                text(body);
            }
        }
        BasicStyle::CapsuleRight => {
            if meta.depth == 0 {
                hollow_card(r.height() * 0.5, (3.0 * zoom).max(1.6));
            } else {
                text(body);
            }
        }
        BasicStyle::CardRight => match meta.depth {
            0 => hollow_card((10.0 * zoom).max(3.0), (3.0 * zoom).max(1.6)),
            1 => solid_card((10.0 * zoom).max(3.0), branch),
            _ => text(body),
        },
        BasicStyle::BrushRight => match meta.depth {
            0 => {
                rough(root_fill, 1.6 * zoom, 0.35, false);
                paint_brush_streaks(p, r, root_fill, zoom);
            }
            1 => {
                rough(branch, 1.6 * zoom, 0.35, false);
                paint_brush_streaks(p, r, branch, zoom);
            }
            _ => text(body),
        },
        BasicStyle::HatchRight => match meta.depth {
            0 => {
                rough(root_fill, 1.1 * zoom, 1.1, false);
                paint_hatch(p, r, root_fill, zoom);
            }
            1 => {
                rough(branch, 1.1 * zoom, 1.1, false);
                paint_hatch(p, r, branch, zoom);
            }
            _ => text(body),
        },
    }
    if selected {
        p.rect_stroke(
            r.expand(2.0 * zoom),
            (6.0 * zoom).max(2.0),
            Stroke::new(1.8 * zoom, theme.accent),
            egui::StrokeKind::Inside,
        );
    }
}

/// 一条基础样式的连线：采样点、颜色与起止线宽。
struct BasicConn {
    pts: Vec<Pos2>,
    color: Color32,
    w0: f32,
    w1: f32,
}

fn basic_conn(
    kind: BasicStyle,
    style: &MindStyle,
    theme: &Theme,
    origin: Pos2,
    layout: &MindLayout,
    i: usize,
    zoom: f32,
) -> Option<BasicConn> {
    let n = &layout.metas[i];
    let parent = n.parent?;
    let pr = Rect::from_center_size(
        origin + layout.nodes[parent].center.to_vec2(),
        layout.nodes[parent].size,
    );
    let cr = Rect::from_center_size(
        origin + layout.nodes[i].center.to_vec2(),
        layout.nodes[i].size,
    );
    let color = style
        .line
        .unwrap_or_else(|| basic_branch_color(style, theme, kind, n.branch));
    let side = n.side;
    let depth = n.depth;
    let w = 2.0 * zoom;
    let conn = |pts: Vec<Pos2>, w0: f32, w1: f32| {
        Some(BasicConn {
            pts,
            color,
            w0,
            w1,
        })
    };
    match kind {
        BasicStyle::Card => {
            if depth == 1 {
                // 参考图里曲线从中心卡上 / 下圆角附近出线。
                let start_y = pr.center().y
                    + if cr.center().y < pr.center().y {
                        -pr.height() * 0.30
                    } else {
                        pr.height() * 0.30
                    };
                let start = Pos2::new(side_edge_x(pr, side, true), start_y);
                let end = Pos2::new(side_edge_x(cr, side, false), cr.center().y);
                conn(connector_points(MindConnector::Curve, start, end, zoom), w, w)
            } else {
                let end_y = line_y(kind, depth, cr, zoom);
                let start = Pos2::new(side_edge_x(pr, side, true), pr.center().y);
                let end = Pos2::new(side_edge_x(cr, side, true) + side as f32 * 6.0 * zoom, end_y);
                conn(connector_points(MindConnector::Curve, start, end, zoom), w, w)
            }
        }
        BasicStyle::TaperLine => {
            if depth == 1 {
                let start_y = pr.center().y
                    + if cr.center().y < pr.center().y {
                        -pr.height() * 0.34
                    } else {
                        pr.height() * 0.34
                    };
                let start = Pos2::new(side_edge_x(pr, side, true), start_y);
                let end = Pos2::new(
                    side_edge_x(cr, side, true),
                    line_y(kind, depth, cr, zoom),
                );
                conn(
                    connector_points(MindConnector::Curve, start, end, zoom),
                    (11.0 * zoom).max(5.0),
                    (3.5 * zoom).max(1.6),
                )
            } else {
                let y = line_y(kind, depth, pr, zoom);
                let ey = line_y(kind, depth, cr, zoom);
                let start = Pos2::new(side_edge_x(pr, side, true), y);
                let end = Pos2::new(side_edge_x(cr, side, true) + side as f32 * 6.0 * zoom, ey);
                conn(vec![start, end], (2.6 * zoom).max(1.4), (2.6 * zoom).max(1.4))
            }
        }
        BasicStyle::RoundRule => {
            if depth == 1 {
                let top = cr.center().y < pr.center().y;
                let y0 = if top { pr.top() } else { pr.bottom() };
                let sx = pr.center().x + side as f32 * 22.0 * zoom;
                let ey = line_y(kind, depth, cr, zoom);
                let r = (10.0 * zoom).min((ey - y0).abs());
                let vert_end = ey + if top { r } else { -r };
                let mut pts = vec![Pos2::new(sx, y0), Pos2::new(sx, vert_end)];
                quad_samples(
                    Pos2::new(sx, vert_end),
                    Pos2::new(sx, ey),
                    Pos2::new(sx + side as f32 * r, ey),
                    8,
                    &mut pts,
                );
                pts.push(Pos2::new(side_edge_x(cr, side, false), ey));
                conn(pts, w, w)
            } else {
                let y = line_y(kind, depth, pr, zoom);
                let ey = line_y(kind, depth, cr, zoom);
                let start = Pos2::new(side_edge_x(pr, side, true), y);
                let end = Pos2::new(side_edge_x(cr, side, true) + side as f32 * 6.0 * zoom, ey);
                conn(vec![start, end], w, w)
            }
        }
        BasicStyle::SharpRule => {
            if depth == 1 {
                let top = cr.center().y < pr.center().y;
                let y0 = if top { pr.top() } else { pr.bottom() };
                let sx = side_edge_x(pr, side, true);
                let ey = line_y(kind, depth, cr, zoom);
                let ex = side_edge_x(cr, side, false);
                let dy = (ey - y0).abs();
                let dx = (ex - sx).abs();
                let kx = sx + side as f32 * (dy * 0.8).min(dx);
                conn(
                    vec![Pos2::new(sx, y0), Pos2::new(kx, ey), Pos2::new(ex, ey)],
                    (4.0 * zoom).max(2.0),
                    (4.0 * zoom).max(2.0),
                )
            } else {
                let y = line_y(kind, depth, pr, zoom);
                let ey = line_y(kind, depth, cr, zoom);
                let start = Pos2::new(side_edge_x(pr, side, true), y);
                let end = Pos2::new(side_edge_x(cr, side, true) + side as f32 * 6.0 * zoom, ey);
                conn(vec![start, end], w, w)
            }
        }
        BasicStyle::HollowCards => {
            let start_y = if depth == 1 {
                pr.center().y
                    + if cr.center().y < pr.center().y {
                        -pr.height() * 0.30
                    } else {
                        pr.height() * 0.30
                    }
            } else {
                pr.center().y
            };
            let start = Pos2::new(side_edge_x(pr, side, true), start_y);
            let end = Pos2::new(side_edge_x(cr, side, false), cr.center().y);
            if depth == 1 {
                conn(connector_points(MindConnector::Curve, start, end, zoom), w, w)
            } else {
                conn(vec![start, end], w, w)
            }
        }
        BasicStyle::SketchEllipse => {
            if depth == 1 {
                let start = Pos2::new(side_edge_x(pr, side, true), pr.center().y);
                let end = Pos2::new(side_edge_x(cr, side, false), cr.center().y);
                conn(
                    connector_points(MindConnector::Curve, start, end, zoom),
                    (2.5 * zoom).max(1.4),
                    (2.5 * zoom).max(1.4),
                )
            } else {
                let start = Pos2::new(side_edge_x(pr, side, true), pr.center().y);
                let end = Pos2::new(
                    side_edge_x(cr, side, true) + side as f32 * 6.0 * zoom,
                    line_y(kind, depth, cr, zoom),
                );
                conn(connector_points(MindConnector::Curve, start, end, zoom), w, w)
            }
        }
        BasicStyle::SpineRight => {
            if depth == 1 {
                None
            } else {
                let start = Pos2::new(pr.right(), pr.center().y);
                let end = Pos2::new(cr.left(), cr.center().y);
                conn(vec![start, end], w, w)
            }
        }
        BasicStyle::LongLine => {
            if depth == 1 {
                let start = Pos2::new(
                    pr.right(),
                    pr.center().y + (n.branch as f32 - 2.5) * 3.0 * zoom,
                );
                let end = Pos2::new(cr.right(), line_y(kind, depth, cr, zoom));
                conn(
                    connector_points(MindConnector::Curve, start, end, zoom),
                    (7.0 * zoom).max(3.5),
                    (2.5 * zoom).max(1.4),
                )
            } else {
                let y = line_y(kind, depth, pr, zoom);
                let ey = line_y(kind, depth, cr, zoom);
                let start = Pos2::new(pr.right(), y);
                let end = Pos2::new(cr.right() + 6.0 * zoom, ey);
                conn(vec![start, end], (2.6 * zoom).max(1.4), (2.6 * zoom).max(1.4))
            }
        }
        BasicStyle::CapsuleRight => {
            if depth == 1 {
                let start = Pos2::new(pr.right(), pr.center().y);
                let end = Pos2::new(cr.left(), cr.center().y);
                conn(
                    connector_points(MindConnector::Curve, start, end, zoom),
                    (6.0 * zoom).max(3.0),
                    (2.5 * zoom).max(1.4),
                )
            } else {
                let start = Pos2::new(pr.right(), pr.center().y);
                let end = Pos2::new(cr.left(), cr.center().y);
                conn(vec![start, end], w, w)
            }
        }
        BasicStyle::CardRight | BasicStyle::BrushRight | BasicStyle::HatchRight => {
            if depth == 1 {
                let count = layout.metas.iter().filter(|m| m.depth == 1).count().max(1) as f32;
                let frac = ((n.branch as f32 - 0.5) / count).clamp(0.06, 0.94);
                let start = Pos2::new(pr.right(), pr.top() + pr.height() * frac);
                let end = Pos2::new(cr.left(), cr.center().y);
                let mut pts = connector_points(MindConnector::Curve, start, end, zoom);
                if kind != BasicStyle::CardRight {
                    for (k, q) in pts.iter_mut().enumerate() {
                        q.y += jitter(q.x * 0.05 + q.y * 0.03, k, 0.8 * zoom);
                    }
                }
                conn(pts, (2.5 * zoom).max(1.4), (2.5 * zoom).max(1.4))
            } else {
                let start = Pos2::new(pr.right(), pr.center().y);
                let end = Pos2::new(cr.left(), cr.center().y);
                let mut pts = vec![start, end];
                if kind != BasicStyle::CardRight {
                    pts[0].y += jitter(start.x * 0.05, 1, 0.6 * zoom);
                    pts[1].y += jitter(end.x * 0.05, 2, 0.6 * zoom);
                }
                conn(pts, w, w)
            }
        }
    }
}

fn draw_conn(p: &egui::Painter, conn: &BasicConn, line_style: MindLineStyle, zoom: f32) {
    if conn.pts.len() < 2 {
        return;
    }
    let stroke_w = conn.w0.min(conn.w1).max(0.8);
    match line_style {
        MindLineStyle::Dashed => {
            paint_dash_pattern(
                p,
                &conn.pts,
                false,
                Stroke::new(stroke_w, conn.color),
                (7.0 * zoom).max(3.0),
                (4.0 * zoom).max(2.0),
            );
        }
        MindLineStyle::Sketch => {
            let mut pts = conn.pts.clone();
            for (k, q) in pts.iter_mut().enumerate().skip(1) {
                q.y += (k as f32 * 1.9).sin() * 0.9 * zoom;
            }
            if (conn.w0 - conn.w1).abs() < 0.2 {
                p.add(egui::Shape::line(
                    pts,
                    Stroke::new(conn.w0, conn.color),
                ));
            } else {
                paint_tapered_line(p, &pts, conn.w0, conn.w1, conn.color);
            }
        }
        MindLineStyle::Solid => {
            if (conn.w0 - conn.w1).abs() < 0.2 {
                p.add(egui::Shape::line(
                    conn.pts.clone(),
                    Stroke::new(conn.w0, conn.color),
                ));
            } else {
                paint_tapered_line(p, &conn.pts, conn.w0, conn.w1, conn.color);
            }
        }
    }
}

/// 竖干样式：所有分支共用一个竖直主干，按从上到下的顺序绘制，
/// 后画的覆盖先画的，最终主干呈现绿 / 黄 / 鼠尾草三段。
fn basic_spine_conns(
    style: &MindStyle,
    theme: &Theme,
    origin: Pos2,
    layout: &MindLayout,
    hidden: &[bool],
    zoom: f32,
) -> Vec<BasicConn> {
    let Some(root) = layout.metas.iter().position(|m| m.parent.is_none()) else {
        return Vec::new();
    };
    if hidden.get(root).copied().unwrap_or(false) {
        return Vec::new();
    }
    let pr = Rect::from_center_size(
        origin + layout.nodes[root].center.to_vec2(),
        layout.nodes[root].size,
    );
    let trunk_x = pr.right() + 14.0 * zoom;
    let mut kids: Vec<usize> = (0..layout.metas.len())
        .filter(|&j| layout.metas[j].parent == Some(root) && !hidden[j])
        .collect();
    kids.sort_by(|&a, &b| {
        layout.nodes[a]
            .center
            .y
            .partial_cmp(&layout.nodes[b].center.y)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let mut out = Vec::new();
    for &k in &kids {
        let n = &layout.metas[k];
        let cr = Rect::from_center_size(
            origin + layout.nodes[k].center.to_vec2(),
            layout.nodes[k].size,
        );
        let color = style
            .line
            .unwrap_or_else(|| basic_branch_color(style, theme, BasicStyle::SpineRight, n.branch));
        let vy = (cr.center().y - pr.center().y).signum();
        let r = (8.0 * zoom).min((cr.center().y - pr.center().y).abs());
        let mut pts = vec![
            Pos2::new(trunk_x, pr.center().y),
            Pos2::new(trunk_x, cr.center().y - vy * r),
        ];
        quad_samples(
            Pos2::new(trunk_x, cr.center().y - vy * r),
            Pos2::new(trunk_x, cr.center().y),
            Pos2::new(trunk_x + r, cr.center().y),
            6,
            &mut pts,
        );
        pts.push(Pos2::new(cr.left(), cr.center().y));
        out.push(BasicConn {
            pts,
            color,
            w0: (2.5 * zoom).max(1.4),
            w1: (2.5 * zoom).max(1.4),
        });
    }
    // 中心到主干的一小段横干，固定用第一条分支的颜色。
    if let Some(first) = kids.first() {
        let color = style.line.unwrap_or_else(|| {
            basic_branch_color(style, theme, BasicStyle::SpineRight, layout.metas[*first].branch)
        });
        out.push(BasicConn {
            pts: vec![
                Pos2::new(pr.right(), pr.center().y),
                Pos2::new(trunk_x, pr.center().y),
            ],
            color,
            w0: (2.5 * zoom).max(1.4),
            w1: (2.5 * zoom).max(1.4),
        });
    }
    out
}

fn pts_bounds(pts: &[Pos2]) -> Rect {
    let mut min = Pos2::new(f32::INFINITY, f32::INFINITY);
    let mut max = Pos2::new(f32::NEG_INFINITY, f32::NEG_INFINITY);
    for q in pts {
        min.x = min.x.min(q.x);
        min.y = min.y.min(q.y);
        max.x = max.x.max(q.x);
        max.y = max.y.max(q.y);
    }
    Rect::from_min_max(min, max)
}

/// 绘制 12 种基础样式的全部连线。
pub fn paint_basic_connections(
    p: &egui::Painter,
    style: &MindStyle,
    theme: &Theme,
    origin: Pos2,
    layout: &MindLayout,
    hidden: &[bool],
    visible: Rect,
    zoom: f32,
) {
    let Some(kind) = style.skeleton.basic_style() else {
        return;
    };
    if kind == BasicStyle::SpineRight {
        for conn in basic_spine_conns(style, theme, origin, layout, hidden, zoom) {
            if pts_bounds(&conn.pts).expand(4.0).intersects(visible) {
                draw_conn(p, &conn, style.line_style, zoom);
            }
        }
    }
    for i in 0..layout.metas.len() {
        if hidden[i] {
            continue;
        }
        let Some(conn) = basic_conn(kind, style, theme, origin, layout, i, zoom) else {
            continue;
        };
        if pts_bounds(&conn.pts).expand(4.0).intersects(visible) {
            draw_conn(p, &conn, style.line_style, zoom);
        }
    }
}

fn tapered_polygon(pts: &[Pos2], w0: f32, w1: f32) -> Vec<Pos2> {
    let n = pts.len();
    let mut left = Vec::with_capacity(n);
    let mut right = Vec::with_capacity(n);
    for (i, &p) in pts.iter().enumerate() {
        let prev = if i == 0 { p } else { pts[i - 1] };
        let next = if i + 1 == n { p } else { pts[i + 1] };
        let t = (next - prev).normalized();
        let normal = egui::vec2(-t.y, t.x);
        let w = w0 + (w1 - w0) * (i as f32 / (n.max(2) - 1) as f32);
        left.push(p + normal * w * 0.5);
        right.push(p - normal * w * 0.5);
    }
    left.extend(right.into_iter().rev());
    left
}

/// SVG 导出 12 种基础样式的连线。
pub fn emit_basic_connections_svg(
    out: &mut String,
    style: &MindStyle,
    theme: &Theme,
    layout: &MindLayout,
    hidden: &[bool],
    zoom: f32,
) {
    let Some(kind) = style.skeleton.basic_style() else {
        return;
    };
    let emit = |out: &mut String, conn: &BasicConn| {
        if conn.pts.len() < 2 {
            return;
        }
        if (conn.w0 - conn.w1).abs() < 0.2 {
            let mut d = format!("M {:.1} {:.1}", conn.pts[0].x, conn.pts[0].y);
            for q in &conn.pts[1..] {
                d.push_str(&format!(" L {:.1} {:.1}", q.x, q.y));
            }
            out.push_str(&format!(
                "<path d=\"{d}\" fill=\"none\" stroke=\"{}\" stroke-width=\"{:.1}\" stroke-linecap=\"round\" stroke-linejoin=\"round\"/>",
                css(conn.color),
                conn.w0
            ));
        } else {
            let poly = tapered_polygon(&conn.pts, conn.w0, conn.w1);
            let attr = poly
                .iter()
                .map(|q| format!("{:.1},{:.1}", q.x, q.y))
                .collect::<Vec<_>>()
                .join(" ");
            out.push_str(&format!(
                "<polygon points=\"{attr}\" fill=\"{}\" stroke=\"none\" stroke-linejoin=\"round\"/>",
                css(conn.color)
            ));
        }
    };
    if kind == BasicStyle::SpineRight {
        for conn in basic_spine_conns(style, theme, Pos2::ZERO, layout, hidden, zoom) {
            emit(out, &conn);
        }
    }
    for i in 0..layout.metas.len() {
        if hidden[i] {
            continue;
        }
        if let Some(conn) = basic_conn(kind, style, theme, Pos2::ZERO, layout, i, zoom) {
            emit(out, &conn);
        }
    }
}
