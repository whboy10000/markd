use crate::prelude::*;
use super::*;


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
    let branch = if meta.depth == 0 {
        // 中心主题统一取配色里的主色：index 0 往往接近白色，实色卡会看不见。
        style.theme.color(1, mind_palette_color(theme, 1))
    } else {
        style
            .theme
            .color(meta.branch, mind_palette_color(theme, meta.branch))
    };
    let canvas = style.bg.unwrap_or(Color32::WHITE);
    let card = if luminance(canvas) < 0.5 {
        mix(canvas, Color32::WHITE, 0.08)
    } else {
        Color32::WHITE
    };
    let hex = |c: Color32| format!("#{:02x}{:02x}{:02x}", c.r(), c.g(), c.b());
    let solid = |out: &mut String, fill: Color32, radius: f32| -> Color32 {
        out.push_str(&format!(
            "<rect x=\"{:.1}\" y=\"{:.1}\" width=\"{:.1}\" height=\"{:.1}\" rx=\"{radius:.1}\" fill=\"{}\" />",
            r.min.x,
            r.min.y,
            r.width(),
            r.height(),
            hex(fill)
        ));
        style.text_color.unwrap_or_else(|| contrast_text(fill))
    };
    let outlined = |out: &mut String, radius: f32| -> Color32 {
        out.push_str(&format!(
            "<rect x=\"{:.1}\" y=\"{:.1}\" width=\"{:.1}\" height=\"{:.1}\" rx=\"{radius:.1}\" fill=\"{}\" stroke=\"{}\" stroke-width=\"{:.1}\" />",
            r.min.x,
            r.min.y,
            r.width(),
            r.height(),
            hex(card),
            hex(branch),
            (1.6 * zoom).max(1.0)
        ));
        style.text_color.unwrap_or(theme.text)
    };
    let underline = |out: &mut String| -> Color32 {
        let y = r.bottom() - (8.0 * zoom).max(3.0);
        out.push_str(&format!(
            "<line x1=\"{:.1}\" y1=\"{y:.1}\" x2=\"{:.1}\" y2=\"{y:.1}\" stroke=\"{}\" stroke-width=\"{:.1}\" stroke-linecap=\"round\"/>",
            r.left() + 2.0 * zoom,
            r.right() - 2.0 * zoom,
            hex(branch),
            (2.4 * zoom).max(1.4)
        ));
        style.text_color.unwrap_or(theme.text)
    };
    match kind {
        BasicStyle::Card | BasicStyle::CardRight => {
            if meta.depth <= 1 {
                solid(out, style.fill.unwrap_or(branch), (8.0 * zoom).max(3.0))
            } else {
                let fill = mix(card, branch, 0.20);
                solid(out, fill, (6.0 * zoom).max(2.5))
            }
        }
        BasicStyle::BranchCurve => {
            if meta.depth == 0 {
                outlined(out, (6.0 * zoom).max(3.0))
            } else {
                underline(out)
            }
        }
        BasicStyle::SharpBranch | BasicStyle::SlantBranch | BasicStyle::CurveRight => {
            if meta.depth == 0 {
                solid(out, style.fill.unwrap_or(branch), (8.0 * zoom).max(3.0))
            } else {
                underline(out)
            }
        }
        BasicStyle::SketchCard => outlined(out, (6.0 * zoom).max(3.0)),
        BasicStyle::EllipseFan => {
            if meta.depth == 0 {
                let fill = style.fill.unwrap_or(branch);
                out.push_str(&format!(
                    "<ellipse cx=\"{:.1}\" cy=\"{:.1}\" rx=\"{:.1}\" ry=\"{:.1}\" fill=\"{}\" />",
                    r.center().x,
                    r.center().y,
                    r.width() / 2.0,
                    r.height() / 2.0,
                    hex(fill)
                ));
                style.text_color.unwrap_or_else(|| contrast_text(fill))
            } else if meta.depth == 1 {
                solid(out, style.fill.unwrap_or(branch), r.height() / 2.0)
            } else {
                style.text_color.unwrap_or(theme.text)
            }
        }
        BasicStyle::HollowRight => {
            if meta.depth == 0 {
                outlined(out, r.height() / 2.0)
            } else {
                underline(out)
            }
        }
    }
}

/// 基础思维导图：按 9 种预设绘制节点。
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
    let branch = if meta.depth == 0 {
        // 中心主题统一取配色里的主色，避免 index 0 接近白色时实色卡变成白块。
        style.theme.color(1, mind_palette_color(theme, 1))
    } else {
        style
            .theme
            .color(meta.branch, mind_palette_color(theme, meta.branch))
    };
    let canvas = style.bg.unwrap_or(Color32::WHITE);
    let card = if luminance(canvas) < 0.5 {
        mix(canvas, Color32::WHITE, 0.08)
    } else {
        Color32::WHITE
    };
    let text_center = |color: Color32| {
        p.galley(
            Pos2::new(
                r.center().x - galley.size().x / 2.0,
                r.center().y - galley.size().y / 2.0,
            ),
            galley.clone(),
            color,
        );
    };
    // 文字 + 彩色下划线：线宽和长度都贴近参考图，下划线一直铺到节点框边缘，
    // 这样连线接进来时不会留出空隙。
    let text_with_rule = || {
        let color = style.text_color.unwrap_or_else(|| theme.text);
        text_center(color);
        let y = r.bottom() - (8.0 * zoom).max(3.0);
        p.line_segment(
            [
                Pos2::new(r.left() + 2.0 * zoom, y),
                Pos2::new(r.right() - 2.0 * zoom, y),
            ],
            Stroke::new((2.4 * zoom).max(1.4), branch),
        );
    };
    let solid_card = |radius: f32| {
        let fill = style.fill.unwrap_or(branch);
        p.rect_filled(r, radius, fill);
        text_center(style.text_color.unwrap_or_else(|| contrast_text(fill)));
    };
    let outlined = |radius: f32| {
        p.rect_filled(r, radius, card);
        p.rect_stroke(
            r,
            radius,
            Stroke::new((1.6 * zoom).max(1.0), branch),
            egui::StrokeKind::Inside,
        );
        text_center(style.text_color.unwrap_or(theme.text));
    };
    match kind {
        BasicStyle::Card | BasicStyle::CardRight => {
            if meta.depth <= 1 {
                solid_card((8.0 * zoom).max(3.0));
            } else {
                let fill = mix(card, branch, 0.20);
                p.rect_filled(r, (6.0 * zoom).max(2.5), fill);
                text_center(style.text_color.unwrap_or_else(|| contrast_text(fill)));
            }
        }
        BasicStyle::BranchCurve => {
            if meta.depth == 0 {
                outlined((6.0 * zoom).max(3.0));
            } else {
                text_with_rule();
            }
        }
        BasicStyle::SharpBranch
        | BasicStyle::SlantBranch
        | BasicStyle::CurveRight => {
            if meta.depth == 0 {
                solid_card((8.0 * zoom).max(3.0));
            } else {
                text_with_rule();
            }
        }
        BasicStyle::SketchCard => {
            outlined((6.0 * zoom).max(3.0));
        }
        BasicStyle::EllipseFan => {
            if meta.depth == 0 {
                let fill = style.fill.unwrap_or(branch);
                p.add(egui::Shape::convex_polygon(
                    ellipse_points(r, 40),
                    fill,
                    Stroke::NONE,
                ));
                text_center(style.text_color.unwrap_or_else(|| contrast_text(fill)));
            } else if meta.depth == 1 {
                solid_card(r.height() / 2.0);
            } else {
                text_center(style.text_color.unwrap_or_else(|| theme.text));
            }
        }
        BasicStyle::HollowRight => {
            if meta.depth == 0 {
                outlined(r.height() / 2.0);
            } else {
                text_with_rule();
            }
        }
    }
    if selected {
        p.rect_stroke(
            r.expand(2.0 * zoom),
            6.0 * zoom,
            Stroke::new(1.8 * zoom, theme.accent),
            egui::StrokeKind::Inside,
        );
    }
}

/// 基础思维导图手绘样式的右上角两笔波浪。
pub fn paint_basic_sketch_mark(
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
