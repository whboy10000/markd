//! 架构图导出：SVG（可内嵌源码）、PNG，以及 Mermaid flowchart 互转。
//!
//! SVG 由数据模型直接生成，不依赖 egui 的屏幕坐标，所以文档块里也能复用。

use crate::{
    ArchitectureGraph, ArchitectureStyle, ArrowEnd, EdgeRoute, FrameKind, NodeShape,
    ShapeGlyph as NodeShapeGlyph, edge_route, glyph_polygon, route_midpoint, shade, shape_polygon,
};
use egui::Color32;
use std::collections::HashMap;

/// ER 图形符号的 SVG 描述。返回 Some 表示已接管该 glyph 的形状绘制（不含文字），
/// 让导出的 SVG 与画布 `paint_glyph` 一致；非 ER glyph 返回 None 走原有分支。
fn er_glyph_svg(
    glyph: NodeShapeGlyph,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    fill_c: Color32,
    stroke_c: Color32,
) -> Option<Vec<String>> {
    let fill = hex(fill_c);
    let stroke = hex(stroke_c);
    let cx = x + w / 2.0;
    let cy = y + h / 2.0;
    let rect_svg = |rx: f32| {
        format!(
            "<rect x=\"{x:.1}\" y=\"{y:.1}\" width=\"{w:.1}\" height=\"{h:.1}\" rx=\"{rx:.1}\" fill=\"{fill}\" stroke=\"{stroke}\" stroke-width=\"2\"/>"
        )
    };
    let line_svg = |x1: f32, y1: f32, x2: f32, y2: f32| {
        format!(
            "<line x1=\"{x1:.1}\" y1=\"{y1:.1}\" x2=\"{x2:.1}\" y2=\"{y2:.1}\" stroke=\"{stroke}\" stroke-width=\"2\"/>"
        )
    };
    let ellipse_svg = |rx: f32, ry: f32, fill_val: &str, dash: &str| {
        format!(
            "<ellipse cx=\"{cx:.1}\" cy=\"{cy:.1}\" rx=\"{rx:.1}\" ry=\"{ry:.1}\" fill=\"{fill_val}\" stroke=\"{stroke}\" stroke-width=\"2\"{dash}/>"
        )
    };
    let diamond = |rx: f32, ry: f32| {
        let pts = format!(
            "{cx:.1},{:.1} {:.1},{cy:.1} {cx:.1},{:.1} {:.1},{cy:.1}",
            cy - ry,
            cx + rx,
            cy + ry,
            cx - rx
        );
        format!(
            "<polygon points=\"{pts}\" fill=\"{fill}\" stroke=\"{stroke}\" stroke-width=\"2\"/>"
        )
    };
    let mut parts = match glyph {
        NodeShapeGlyph::ErEntity => vec![rect_svg(2.0)],
        NodeShapeGlyph::ErWeakEntity => {
            let inset = 4.0;
            vec![
                rect_svg(2.0),
                format!(
                    "<rect x=\"{:.1}\" y=\"{:.1}\" width=\"{:.1}\" height=\"{:.1}\" fill=\"none\" stroke=\"{stroke}\" stroke-width=\"2\"/>",
                    x + inset,
                    y + inset,
                    w - inset * 2.0,
                    h - inset * 2.0
                ),
            ]
        }
        NodeShapeGlyph::ErRelationship => vec![diamond(w / 2.0, h / 2.0)],
        NodeShapeGlyph::ErWeakRelationship => {
            let mut v = vec![diamond(w / 2.0, h / 2.0)];
            v.push(format!(
                "<polygon points=\"{cx:.1},{:.1} {:.1},{cy:.1} {cx:.1},{:.1} {:.1},{cy:.1}\" fill=\"none\" stroke=\"{stroke}\" stroke-width=\"2\"/>",
                y + h * 0.10, x + w * 0.90, y + h * 0.90, x + w * 0.10
            ));
            v
        }
        NodeShapeGlyph::ErAssociativeEntity => {
            let mut v = vec![rect_svg(2.0)];
            v.push(format!("<polygon points=\"{cx:.1},{:.1} {:.1},{cy:.1} {cx:.1},{:.1} {:.1},{cy:.1}\" fill=\"{fill}\" stroke=\"{stroke}\" stroke-width=\"2\"/>",
                cy - h * 0.25, cx + w * 0.21, cy + h * 0.25, cx - w * 0.21));
            v
        }
        NodeShapeGlyph::ErAttribute => vec![ellipse_svg(w / 2.0, h / 2.0, &fill, "")],
        NodeShapeGlyph::ErMultiValuedAttr => vec![
            ellipse_svg(w / 2.0, h / 2.0, &fill, ""),
            ellipse_svg(w * 0.40, h * 0.40, "none", ""),
        ],
        NodeShapeGlyph::ErDerivedAttr => {
            vec![ellipse_svg(
                w / 2.0,
                h / 2.0,
                &fill,
                " stroke-dasharray=\"6 4\"",
            )]
        }
        NodeShapeGlyph::ErCompositeAttr => {
            let mut v = vec![ellipse_svg(w / 2.0, h / 2.0, &fill, "")];
            let sub_rx = w * 0.15;
            let sub_ry = h * 0.15;
            for dx in [-0.42, 0.0, 0.42] {
                let sx = cx + (w / 2.0) * dx;
                v.push(format!(
                    "<ellipse cx=\"{sx:.1}\" cy=\"{cy:.1}\" rx=\"{sub_rx:.1}\" ry=\"{sub_ry:.1}\" fill=\"none\" stroke=\"{stroke}\" stroke-width=\"2\"/>"
                ));
            }
            v
        }
        NodeShapeGlyph::ErTable => {
            let head_h = h * 0.26;
            let mut v = vec![
                rect_svg(2.0),
                format!(
                    "<rect x=\"{x:.1}\" y=\"{y:.1}\" width=\"{w:.1}\" height=\"{head_h:.1}\" fill=\"{}\" stroke=\"none\"/>",
                    hex(shade(fill_c, 0.88))
                ),
                line_svg(x, y + head_h, x + w, y + head_h),
            ];
            let rows = 3;
            for i in 0..rows {
                let ry = y + head_h + (h - head_h) * (i as f32 + 0.5) / rows as f32;
                if i < 2 {
                    let mark = if i == 0 { "circle" } else { "ring" };
                    if mark == "circle" {
                        v.push(format!(
                            "<circle cx=\"{:.1}\" cy=\"{ry:.1}\" r=\"3\" fill=\"{stroke}\"/>",
                            x + w * 0.09
                        ));
                    } else {
                        v.push(format!(
                            "<circle cx=\"{:.1}\" cy=\"{ry:.1}\" r=\"3\" fill=\"none\" stroke=\"{stroke}\" stroke-width=\"1.5\"/>",
                            x + w * 0.09
                        ));
                    }
                }
                v.push(line_svg(x + w * 0.16, ry, x + w * 0.94, ry));
            }
            v
        }
        NodeShapeGlyph::ErCardOne => {
            vec![line_svg(cx, y + 4.0, cx, y + h - 4.0)]
        }
        NodeShapeGlyph::ErCardZeroOrOne => {
            let cr = w.min(h) * 0.22;
            let ccy = y + 4.0 + cr;
            vec![
                format!(
                    "<circle cx=\"{cx:.1}\" cy=\"{ccy:.1}\" r=\"{cr:.1}\" fill=\"none\" stroke=\"{stroke}\" stroke-width=\"2\"/>"
                ),
                line_svg(cx, ccy + cr, cx, y + h - 4.0),
            ]
        }
        NodeShapeGlyph::ErCardOneOrMore => {
            let apex_y = y + h * 0.42;
            let foot_y = y + h - 4.0;
            let spread = w * 0.34;
            let mut v = vec![line_svg(cx, y + 4.0, cx, apex_y)];
            for dx in [-spread, 0.0, spread] {
                v.push(line_svg(cx, apex_y, cx + dx, foot_y));
            }
            v
        }
        NodeShapeGlyph::ErCardZeroOrMore => {
            let cr = w.min(h) * 0.15;
            let ccy = y + 4.0 + cr;
            let apex_y = ccy + cr;
            let foot_y = y + h - 4.0;
            let spread = w * 0.34;
            let mut v = vec![format!(
                "<circle cx=\"{cx:.1}\" cy=\"{ccy:.1}\" r=\"{cr:.1}\" fill=\"none\" stroke=\"{stroke}\" stroke-width=\"2\"/>"
            )];
            for dx in [-spread, 0.0, spread] {
                v.push(line_svg(cx, apex_y, cx + dx, foot_y));
            }
            v
        }
        _ => return None,
    };
    Some(std::mem::take(&mut parts))
}

/// 智能图形（SmartArt）的 SVG 描述，几何与 paint_glyph 的同名分支一致。
/// 返回 Some 表示已接管形状绘制（不含文字）；非智能图形返回 None 走原有分支。
fn smart_glyph_svg(
    glyph: NodeShapeGlyph,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    fill_c: Color32,
    stroke_c: Color32,
) -> Option<Vec<String>> {
    use NodeShapeGlyph as G;
    let stroke = hex(stroke_c);
    let sw = 2.0;
    let cx = x + w / 2.0;
    let cy = y + h / 2.0;
    let r = w.min(h) * 0.5;
    // shade(fill, t) 在 SVG 里用同色不同不透明度近似：canvas 的 shade 是向白混合。
    let tint = |t: f32| -> String {
        // 与 style::shade 一致：向白色 lerp t。
        let base = shade(fill_c, t);
        hex(base)
    };
    let line_svg = |x1: f32, y1: f32, x2: f32, y2: f32| {
        format!(
            "<line x1=\"{x1:.1}\" y1=\"{y1:.1}\" x2=\"{x2:.1}\" y2=\"{y2:.1}\" stroke=\"{stroke}\" stroke-width=\"{sw}\"/>"
        )
    };
    let circle = |ccx: f32, ccy: f32, rr: f32, f: &str| {
        format!(
            "<circle cx=\"{ccx:.1}\" cy=\"{ccy:.1}\" r=\"{rr:.1}\" fill=\"{f}\" stroke=\"{stroke}\" stroke-width=\"{sw}\"/>"
        )
    };
    let rect = |rx: f32, ry: f32, rw: f32, rh: f32, rad: f32, f: &str| {
        format!(
            "<rect x=\"{rx:.1}\" y=\"{ry:.1}\" width=\"{rw:.1}\" height=\"{rh:.1}\" rx=\"{rad:.1}\" fill=\"{f}\" stroke=\"{stroke}\" stroke-width=\"{sw}\"/>"
        )
    };
    let poly = |pts: &[(f32, f32)], f: &str| {
        let p = pts
            .iter()
            .map(|(px, py)| format!("{px:.1},{py:.1}"))
            .collect::<Vec<_>>()
            .join(" ");
        format!("<polygon points=\"{p}\" fill=\"{f}\" stroke=\"{stroke}\" stroke-width=\"{sw}\"/>")
    };
    let arc_pts = |a0: f32, a1: f32, rad: f32, ox: f32, oy: f32, steps: usize| -> Vec<(f32, f32)> {
        (0..=steps)
            .map(|s| {
                let a = a0 + (a1 - a0) * s as f32 / steps as f32;
                (ox + rad * a.cos(), oy + rad * a.sin())
            })
            .collect()
    };

    let parts = match glyph {
        G::SmartCycle { count } => {
            let mut v = Vec::new();
            let rad = r * 0.78;
            let n = (count as usize).clamp(2, 12);
            for i in 0..n {
                let a0 = std::f32::consts::TAU * i as f32 / n as f32 + 0.12;
                let a1 = std::f32::consts::TAU * (i + 1) as f32 / n as f32 - 0.22;
                let mut pts = vec![(cx, cy)];
                pts.extend(arc_pts(a0, a1, rad, cx, cy, 10));
                v.push(poly(&pts, &tint(0.55 + 0.1 * (i % 2) as f32)));
                let tip = (cx + rad * a1.cos(), cy + rad * a1.sin());
                let back = a1 - 0.16;
                v.push(poly(
                    &[
                        tip,
                        (cx + rad * 0.86 * back.cos(), cy + rad * 0.86 * back.sin()),
                        (cx + rad * 0.72 * a1.cos(), cy + rad * 0.72 * a1.sin()),
                    ],
                    &stroke,
                ));
            }
            v
        }
        G::SmartRadial { count } => {
            let mut v = Vec::new();
            let cr = r * 0.30;
            let orb = cr * 0.42;
            let ring = r * 0.78;
            let n = (count as usize).clamp(2, 12);
            for i in 0..n {
                let a = std::f32::consts::TAU * i as f32 / n as f32 - std::f32::consts::FRAC_PI_2;
                let pc = (cx + ring * a.cos(), cy + ring * a.sin());
                v.push(line_svg(cx + cr * a.cos(), cy + cr * a.sin(), pc.0, pc.1));
                v.push(circle(pc.0, pc.1, orb, &tint(0.6)));
            }
            v.push(circle(cx, cy, cr, &tint(0.85)));
            v
        }
        G::SmartConcentric { count } => {
            let n = (count as usize).clamp(2, 12);
            (0..n)
                .map(|i| {
                    let scale = 1.0 - 0.72 * (i as f32 / n.saturating_sub(1).max(1) as f32);
                    circle(cx, cy, r * 0.92 * scale, &tint(0.5 + 0.16 * i as f32))
                })
                .collect()
        }
        G::SmartPie { count } => {
            let mut v = Vec::new();
            let rad = r * 0.92;
            let n = (count as usize).clamp(2, 12);
            for i in 0..n {
                let a0 = std::f32::consts::TAU * i as f32 / n as f32;
                let a1 = std::f32::consts::TAU * (i + 1) as f32 / n as f32;
                let mut pts = vec![(cx, cy)];
                pts.extend(arc_pts(a0, a1, rad, cx, cy, 12));
                v.push(poly(&pts, &tint(0.45 + 0.14 * i as f32)));
            }
            v
        }
        G::SmartDonut { count } => {
            let mut v = Vec::new();
            let outer = r * 0.92;
            let inner = outer * 0.52;
            let n = (count as usize).clamp(2, 12);
            for i in 0..n {
                let a0 = std::f32::consts::TAU * i as f32 / n as f32 + 0.03;
                let a1 = std::f32::consts::TAU * (i + 1) as f32 / n as f32 - 0.03;
                let mut pts = arc_pts(a0, a1, outer, cx, cy, 12);
                pts.extend(arc_pts(a0, a1, inner, cx, cy, 12).into_iter().rev());
                v.push(poly(&pts, &tint(0.45 + 0.14 * i as f32)));
            }
            v
        }
        G::SmartListVertical { count } => {
            let mut v = Vec::new();
            let rows = (count as usize).clamp(2, 12);
            let pad = w * 0.10;
            let top = y + h * 0.10;
            let step = h * 0.80 / rows as f32;
            let dr = step * 0.13;
            for i in 0..rows {
                let yy = top + step * (i as f32 + 0.5);
                v.push(format!(
                    "<circle cx=\"{:.1}\" cy=\"{yy:.1}\" r=\"{dr:.1}\" fill=\"{stroke}\"/>",
                    x + pad
                ));
                v.push(line_svg(x + pad + dr * 2.2, yy, x + w - pad, yy));
            }
            v
        }
        G::SmartListHorizontal { count } => {
            let mut v = Vec::new();
            let cols = (count as usize).clamp(2, 12);
            let pad = h * 0.10;
            let left = x + w * 0.08;
            let step = w * 0.84 / cols as f32;
            let dr = step * 0.10;
            for i in 0..cols {
                let xx = left + step * (i as f32 + 0.5);
                v.push(format!(
                    "<circle cx=\"{xx:.1}\" cy=\"{:.1}\" r=\"{dr:.1}\" fill=\"{stroke}\"/>",
                    y + pad
                ));
                v.push(line_svg(xx, y + pad + dr * 2.2, xx, y + h - pad));
            }
            v
        }
        G::SmartListStep { count } => {
            let mut v = Vec::new();
            let rows = (count as usize).clamp(2, 12);
            let top = y + h * 0.12;
            let step = h * 0.76 / rows as f32;
            for i in 0..rows {
                let yy = top + step * (i as f32 + 0.5);
                let indent = w * 0.08 * i as f32;
                let x0 = x + w * 0.10 + indent;
                let x1 = x + w - w * 0.08;
                v.push(rect(
                    x0,
                    yy - step * 0.28,
                    x1 - x0,
                    step * 0.56,
                    step * 0.18,
                    &tint(0.55 + 0.1 * i as f32),
                ));
            }
            v
        }
        G::SmartListGrouped { count } => {
            let mut v = Vec::new();
            let groups = (count as usize).clamp(2, 12);
            let gh = h / groups as f32;
            for g in 0..groups {
                let gy = y + gh * g as f32;
                v.push(rect(x, gy, w, gh * 0.30, 2.0, &tint(0.85)));
                for k in 0..2usize {
                    let yy = gy + gh * (0.30 + 0.17 * (k as f32 + 0.5) + 0.17);
                    v.push(line_svg(x + w * 0.14, yy, x + w - w * 0.10, yy));
                }
            }
            v
        }
        G::SmartPyramid { count } => {
            let mut v = Vec::new();
            let layers = (count as usize).clamp(2, 12);
            let lh = h / layers as f32;
            for i in 0..layers {
                let y0 = y + lh * i as f32;
                let y1 = y0 + lh;
                let w0 = w * (i as f32 / layers as f32) * 0.5;
                let w1 = w * ((i + 1) as f32 / layers as f32) * 0.5;
                v.push(poly(
                    &[(cx - w0, y0), (cx + w0, y0), (cx + w1, y1), (cx - w1, y1)],
                    &tint(0.45 + 0.12 * i as f32),
                ));
            }
            v
        }
        G::SmartPyramidInverted { count } => {
            let mut v = Vec::new();
            let layers = (count as usize).clamp(2, 12);
            let lh = h / layers as f32;
            for i in 0..layers {
                let y0 = y + lh * i as f32;
                let y1 = y0 + lh;
                let w0 = w * ((layers - i) as f32 / layers as f32) * 0.5;
                let w1 = w * ((layers - i - 1) as f32 / layers as f32) * 0.5;
                v.push(poly(
                    &[(cx - w0, y0), (cx + w0, y0), (cx + w1, y1), (cx - w1, y1)],
                    &tint(0.45 + 0.12 * i as f32),
                ));
            }
            v
        }
        G::SmartPyramidGoal { count } => {
            let mut v = Vec::new();
            let layers = (count as usize).clamp(2, 12);
            let pad = h * 0.06;
            let step = (h - pad * 2.0) / layers as f32;
            for i in 0..layers {
                let frac = 1.0 - 0.72 * (i as f32 / (layers - 1) as f32);
                let half = w * 0.46 * frac;
                let y0 = y + pad + step * i as f32;
                v.push(rect(
                    cx - half,
                    y0,
                    half * 2.0,
                    step * 0.82,
                    step * 0.12,
                    &tint(0.45 + 0.1 * i as f32),
                ));
            }
            v
        }
        G::SmartVenn2 => {
            let mut v = Vec::new();
            let rr = r * 0.72;
            let off = rr * 0.52;
            v.push(circle(cx - off, cy, rr, &tint(0.55)));
            v.push(circle(cx + off, cy, rr, &tint(0.55)));
            v.push(format!("<ellipse cx=\"{cx:.1}\" cy=\"{cy:.1}\" rx=\"{:.1}\" ry=\"{:.1}\" fill=\"{}\" stroke=\"{stroke}\" stroke-width=\"{sw}\"/>", (rr - off) * 1.05, rr * 0.82, tint(0.85)));
            v.push(format!("<circle cx=\"{:.1}\" cy=\"{cy:.1}\" r=\"{rr:.1}\" fill=\"none\" stroke=\"{stroke}\" stroke-width=\"{sw}\"/>", cx - off));
            v.push(format!("<circle cx=\"{:.1}\" cy=\"{cy:.1}\" r=\"{rr:.1}\" fill=\"none\" stroke=\"{stroke}\" stroke-width=\"{sw}\"/>", cx + off));
            v
        }
        G::SmartVenn3 => {
            let mut v = Vec::new();
            let rr = r * 0.56;
            let dy = rr * 0.42;
            let dx = rr * 0.52;
            let pos = [
                (cx, cy - dy),
                (cx - dx, cy + dy * 0.6),
                (cx + dx, cy + dy * 0.6),
            ];
            for pc in pos {
                v.push(circle(pc.0, pc.1, rr, &tint(0.58)));
            }
            v
        }
        G::SmartVenn4 => {
            let mut v = Vec::new();
            let rr = r * 0.52;
            let off = rr * 0.55;
            for (sx, sy) in [(-1.0_f32, -1.0_f32), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                v.push(circle(cx + sx * off, cy + sy * off, rr, &tint(0.58)));
            }
            v
        }
        G::SmartProcessHorizontal { count } => {
            let mut v = Vec::new();
            let n = (count as usize).clamp(2, 12);
            let gap = w * 0.06;
            let bw = (w - gap * (n as f32 - 1.0)) / n as f32;
            let bh = h * 0.52;
            let y0 = cy - bh * 0.5;
            for i in 0..n {
                let bx = x + (bw + gap) * i as f32;
                v.push(rect(bx, y0, bw, bh, 3.0, &tint(0.5 + 0.12 * i as f32)));
                if i + 1 < n {
                    let ax0 = bx + bw + gap * 0.15;
                    let ax1 = bx + bw + gap * 0.85;
                    v.push(line_svg(ax0, cy, ax1, cy));
                    v.push(poly(
                        &[
                            (ax1, cy),
                            (ax1 - gap * 0.22, cy - gap * 0.18),
                            (ax1 - gap * 0.22, cy + gap * 0.18),
                        ],
                        &stroke,
                    ));
                }
            }
            v
        }
        G::SmartProcessVertical { count } => {
            let mut v = Vec::new();
            let n = (count as usize).clamp(2, 12);
            let gap = h * 0.07;
            let bh = (h - gap * (n as f32 - 1.0)) / n as f32;
            let bw = w * 0.56;
            let x0 = cx - bw * 0.5;
            for i in 0..n {
                let by = y + (bh + gap) * i as f32;
                v.push(rect(x0, by, bw, bh, 3.0, &tint(0.5 + 0.12 * i as f32)));
                if i + 1 < n {
                    let ay0 = by + bh + gap * 0.10;
                    let ay1 = by + bh + gap * 0.80;
                    v.push(line_svg(cx, ay0, cx, ay1));
                    v.push(poly(
                        &[
                            (cx, ay1),
                            (cx - gap * 0.18, ay1 - gap * 0.24),
                            (cx + gap * 0.18, ay1 - gap * 0.24),
                        ],
                        &stroke,
                    ));
                }
            }
            v
        }
        G::SmartProcessStair { count } => {
            let mut v = Vec::new();
            let n = (count as usize).clamp(2, 12);
            let step_w = w / n as f32;
            let bh = h * 0.20;
            for i in 0..n {
                let bx = x + step_w * i as f32 + step_w * 0.08;
                let by = y + h - h * 0.16 - (i as f32 + 1.0) * (h * 0.72 / n as f32);
                v.push(rect(
                    bx,
                    by,
                    step_w * 0.84,
                    bh,
                    2.0,
                    &tint(0.5 + 0.1 * i as f32),
                ));
                if i + 1 < n {
                    let nx = x + step_w * (i + 1) as f32 + step_w * 0.08;
                    v.push(line_svg(
                        bx + step_w * 0.84,
                        by + bh * 0.5,
                        nx,
                        by + bh * 0.5,
                    ));
                }
            }
            v
        }
        G::SmartProcessLoop { count } => {
            let mut v = Vec::new();
            let rr = r * 0.66;
            let n = (count as usize).clamp(2, 12);
            let nr = rr * 0.22;
            for i in 0..n {
                let a0 = std::f32::consts::TAU * i as f32 / n as f32 + 0.18;
                let a1 = std::f32::consts::TAU * (i + 1) as f32 / n as f32 - 0.18;
                let pts = arc_pts(a0, a1, rr, cx, cy, 8);
                for wnd in pts.windows(2) {
                    v.push(line_svg(wnd[0].0, wnd[0].1, wnd[1].0, wnd[1].1));
                }
            }
            for i in 0..n {
                let a = std::f32::consts::TAU * i as f32 / n as f32;
                v.push(rect(
                    cx + rr * a.cos() - nr,
                    cy + rr * a.sin() - nr,
                    nr * 2.0,
                    nr * 2.0,
                    2.0,
                    &tint(0.55 + 0.1 * i as f32),
                ));
            }
            v
        }
        G::SmartTimelineHorizontal { count } => {
            let mut v = Vec::new();
            v.push(line_svg(x + w * 0.06, cy, x + w - w * 0.06, cy));
            let n = (count as usize).clamp(2, 12);
            let step = w * 0.84 / (n as f32 - 1.0);
            let x0 = x + w * 0.08;
            let dr = h * 0.09;
            for i in 0..n {
                let xx = x0 + step * i as f32;
                v.push(format!(
                    "<circle cx=\"{xx:.1}\" cy=\"{cy:.1}\" r=\"{dr:.1}\" fill=\"{stroke}\"/>"
                ));
                let above = i % 2 == 0;
                let by = if above { y + h * 0.10 } else { cy + dr * 2.0 };
                let bh = if above {
                    cy - dr * 2.0 - by
                } else {
                    y + h - h * 0.10 - by
                };
                if bh > 2.0 {
                    v.push(rect(
                        xx - step * 0.30,
                        by,
                        step * 0.60,
                        bh,
                        2.0,
                        &tint(0.55),
                    ));
                }
            }
            v
        }
        G::SmartTimelineVertical { count } => {
            let mut v = Vec::new();
            let ax = x + w * 0.24;
            v.push(line_svg(ax, y + h * 0.06, ax, y + h - h * 0.06));
            let n = (count as usize).clamp(2, 12);
            let step = h * 0.84 / (n as f32 - 1.0);
            let y0 = y + h * 0.08;
            let dr = h * 0.045;
            for i in 0..n {
                let yy = y0 + step * i as f32;
                v.push(format!(
                    "<circle cx=\"{ax:.1}\" cy=\"{yy:.1}\" r=\"{dr:.1}\" fill=\"{stroke}\"/>"
                ));
                v.push(rect(
                    ax + dr * 2.2,
                    yy - step * 0.26,
                    x + w - w * 0.06 - (ax + dr * 2.2),
                    step * 0.52,
                    2.0,
                    &tint(0.55),
                ));
            }
            v
        }
        G::SmartMilestone { count } => {
            let mut v = Vec::new();
            let n = (count as usize).clamp(2, 12);
            let step = w * 0.80 / (n as f32 - 1.0);
            let x0 = x + w * 0.10;
            let y_base = cy + h * 0.12;
            let y_top = cy - h * 0.12;
            let pts: Vec<(f32, f32)> = (0..n)
                .map(|i| (x0 + step * i as f32, if i == 1 { y_top } else { y_base }))
                .collect();
            for wnd in pts.windows(2) {
                v.push(line_svg(wnd[0].0, wnd[0].1, wnd[1].0, wnd[1].1));
            }
            let d = h * 0.12;
            for pt in pts {
                v.push(poly(
                    &[
                        (pt.0, pt.1 - d),
                        (pt.0 + d, pt.1),
                        (pt.0, pt.1 + d),
                        (pt.0 - d, pt.1),
                    ],
                    &tint(0.85),
                ));
            }
            v
        }
        // —— UML/ER 图库补充符号 ——
        G::UmlMultiplicityPlus => {
            let arm = w.min(h) * 0.36;
            let thick = (arm * 0.16).max(2.0);
            vec![
                rect(cx - arm, cy - thick / 2.0, arm * 2.0, thick, 0.0, &stroke),
                rect(cx - thick / 2.0, cy - arm, thick, arm * 2.0, 0.0, &stroke),
            ]
        }
        G::ErCardOneAndOnlyOne => {
            let x0 = x + w * 0.14;
            let x1 = x + w * 0.86;
            let tick = h * 0.22;
            vec![
                line_svg(x0, cy, x1, cy),
                line_svg(x0 - tick * 0.45, cy + tick, x0 + tick * 0.45, cy - tick),
                line_svg(x1 - tick * 0.45, cy + tick, x1 + tick * 0.45, cy - tick),
            ]
        }
        G::ErCardZeroOrZero => {
            let x0 = x + w * 0.16;
            let x1 = x + w * 0.84;
            let rr = h * 0.14;
            vec![
                line_svg(x0, cy, x1, cy),
                format!(
                    "<circle cx=\"{x0:.1}\" cy=\"{cy:.1}\" r=\"{rr:.1}\" fill=\"none\" stroke=\"{stroke}\" stroke-width=\"{sw}\"/>"
                ),
                format!(
                    "<circle cx=\"{x1:.1}\" cy=\"{cy:.1}\" r=\"{rr:.1}\" fill=\"none\" stroke=\"{stroke}\" stroke-width=\"{sw}\"/>"
                ),
            ]
        }
        G::ErTextZeroOrOne | G::ErTextOneToMany | G::ErTextManyToMany => {
            let text = match glyph {
                G::ErTextZeroOrOne => "0..1",
                G::ErTextOneToMany => "1..n",
                _ => "n..m",
            };
            vec![format!(
                "<text x=\"{cx:.1}\" y=\"{:.1}\" font-size=\"{:.1}\" text-anchor=\"middle\" dominant-baseline=\"middle\" fill=\"{stroke}\">{text}</text>",
                cy,
                h * 0.52
            )]
        }
        G::ErCompositeLink => {
            let er_cy = y + h * 0.20;
            let er_rx = w * 0.23;
            let er_ry = h * 0.12;
            let joint_y = y + h * 0.66;
            let foot = y + h * 0.96;
            let spread = w * 0.30;
            vec![
                format!(
                    "<ellipse cx=\"{cx:.1}\" cy=\"{er_cy:.1}\" rx=\"{er_rx:.1}\" ry=\"{er_ry:.1}\" fill=\"{}\" stroke=\"{stroke}\" stroke-width=\"{sw}\"/>",
                    tint(0.85)
                ),
                line_svg(cx, er_cy + er_ry, cx, joint_y),
                line_svg(cx, joint_y, cx - spread, foot),
                line_svg(cx, joint_y, cx, foot),
                line_svg(cx, joint_y, cx + spread, foot),
            ]
        }
        G::UmlPart => {
            let top = rect(
                x + w * 0.06,
                y + h * 0.04,
                w * 0.88,
                h * 0.36,
                1.0,
                &tint(0.85),
            );
            let bw = w * 0.18;
            let bottom = rect(cx - bw / 2.0, y + h * 0.59, bw, h * 0.34, 1.0, &tint(0.85));
            vec![top, line_svg(cx, y + h * 0.40, cx, y + h * 0.59), bottom]
        }
        _ => return None,
    };
    Some(parts)
}

impl ArchitectureGraph {
    /// 生成自包含 SVG；`embed_source` 为 true 时把当前围栏源码写进 metadata。
    pub fn to_svg(&self, style: &ArchitectureStyle, embed_source: bool) -> String {
        self.to_svg_with(
            style,
            crate::SvgExportOptions {
                embed_source,
                ..Default::default()
            },
        )
    }

    /// 带导出配置的 SVG：可调边距、透明背景与是否内嵌源码。
    pub fn to_svg_with(
        &self,
        style: &ArchitectureStyle,
        options: crate::SvgExportOptions,
    ) -> String {
        let bounds = self.bounds_or_default().expand(options.padding.max(0.0));
        let w = bounds.width().max(320.0);
        let h = bounds.height().max(200.0);
        let map = |p: egui::Pos2| (p.x - bounds.min.x, p.y - bounds.min.y);
        let mut out = Vec::new();
        out.push(format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w:.0}\" height=\"{h:.0}\" viewBox=\"0 0 {w:.0} {h:.0}\">"
        ));
        if options.transparent {
            out.push(format!(
                "<rect x=\"0\" y=\"0\" width=\"{w:.0}\" height=\"{h:.0}\" fill=\"none\"/>"
            ));
        } else {
            out.push(format!(
                "<rect x=\"0\" y=\"0\" width=\"{w:.0}\" height=\"{h:.0}\" fill=\"{}\"/>",
                hex(style.background)
            ));
        }
        out.push(
            "<defs><marker id=\"arrow\" viewBox=\"0 0 10 10\" refX=\"9\" refY=\"5\" markerWidth=\"7\" markerHeight=\"7\" orient=\"auto-start-reverse\"><path d=\"M 0 0 L 10 5 L 0 10 z\"/></marker></defs>"
                .to_string(),
        );

        for (_, frame) in self.frames() {
            let (x, y) = map(egui::pos2(frame.rect.min.x, frame.rect.min.y));
            let fill = if frame.kind == FrameKind::Sticky {
                style.fill(NodeShape::Diamond)
            } else {
                style.edge_halo
            };
            out.push(format!(
                "<rect x=\"{x:.1}\" y=\"{y:.1}\" width=\"{:.1}\" height=\"{:.1}\" rx=\"8\" fill=\"{}\" fill-opacity=\"0.45\" stroke=\"{}\" stroke-width=\"1.5\"/>",
                frame.rect.width(),
                frame.rect.height(),
                hex(fill),
                hex(style.grid)
            ));
            if !frame.label.trim().is_empty() {
                out.push(text_svg(x + 8.0, y + 18.0, &frame.label, 12.0, style.text));
            }
        }

        for (_, group) in self.groups() {
            let mut rects = group
                .members
                .iter()
                .filter_map(|id| self.node(*id).map(|n| n.rect()));
            let Some(mut r) = rects.next() else {
                continue;
            };
            for other in rects {
                r = r.union(other);
            }
            let r = r.expand(18.0);
            let (x, y) = map(egui::pos2(r.min.x, r.min.y));
            out.push(format!(
                "<rect x=\"{x:.1}\" y=\"{y:.1}\" width=\"{:.1}\" height=\"{:.1}\" rx=\"14\" fill=\"none\" stroke=\"{}\" stroke-width=\"1.5\"/>",
                r.width(),
                r.height(),
                hex(style.selection)
            ));
            if !group.label.trim().is_empty() {
                out.push(text_svg(
                    x + 8.0,
                    y + 16.0,
                    &group.label,
                    12.0,
                    style.selection,
                ));
            }
        }

        for curve in self.curves() {
            let (x0, y0) = map(egui::pos2(curve.p0.x, curve.p0.y));
            let (x1, y1) = map(egui::pos2(curve.p1.x, curve.p1.y));
            let (x2, y2) = map(egui::pos2(curve.p2.x, curve.p2.y));
            let (x3, y3) = map(egui::pos2(curve.p3.x, curve.p3.y));
            let d =
                format!("M {x0:.1} {y0:.1} C {x1:.1} {y1:.1}, {x2:.1} {y2:.1}, {x3:.1} {y3:.1}");
            out.push(format!(
                "<path d=\"{d}\" fill=\"none\" stroke=\"{}\" stroke-width=\"2.4\" stroke-linecap=\"round\" marker-end=\"url(#arrow)\"/>",
                hex(style.line)
            ));
        }

        for line in self.lines() {
            let (x0, y0) = map(egui::pos2(line.start.x, line.start.y));
            let (x1, y1) = map(egui::pos2(line.end.x, line.end.y));
            out.push(format!(
                "<path d=\"M {x0:.1} {y0:.1} L {x1:.1} {y1:.1}\" fill=\"none\" stroke=\"{}\" stroke-width=\"2.4\" stroke-linecap=\"round\"/>",
                hex(style.line)
            ));
            if !line.text.is_empty() {
                let mid = line.midpoint();
                let (mx, my) = map(egui::pos2(mid.x, mid.y));
                out.push(format!(
                    "<text x=\"{mx:.1}\" y=\"{my:.1}\" text-anchor=\"middle\" fill=\"{}\" font-size=\"13\">{}</text>",
                    hex(style.text),
                    xml_escape(&line.text)
                ));
            }
        }
        for bezier in self.beziers() {
            let (x0, y0) = map(egui::pos2(bezier.p0.x, bezier.p0.y));
            let (x1, y1) = map(egui::pos2(bezier.p1.x, bezier.p1.y));
            let (x2, y2) = map(egui::pos2(bezier.p2.x, bezier.p2.y));
            let (x3, y3) = map(egui::pos2(bezier.p3.x, bezier.p3.y));
            let d =
                format!("M {x0:.1} {y0:.1} C {x1:.1} {y1:.1}, {x2:.1} {y2:.1}, {x3:.1} {y3:.1}");
            out.push(format!(
                "<path d=\"{d}\" fill=\"none\" stroke=\"{}\" stroke-width=\"2.4\" stroke-linecap=\"round\" marker-end=\"url(#arrow)\"/>",
                hex(style.line)
            ));
            if !bezier.text.is_empty() {
                let mid = bezier.at(0.5);
                let (mx, my) = map(egui::pos2(mid.x, mid.y));
                out.push(format!(
                    "<text x=\"{mx:.1}\" y=\"{my:.1}\" text-anchor=\"middle\" fill=\"{}\" font-size=\"13\">{}</text>",
                    hex(style.text),
                    xml_escape(&bezier.text)
                ));
            }
        }

        for sketch in self.sketches() {
            if sketch.points.len() < 2 {
                continue;
            }
            let d = sketch
                .points
                .iter()
                .enumerate()
                .map(|(i, p)| {
                    let (x, y) = map(egui::pos2(p.x, p.y));
                    format!("{} {x:.1} {y:.1}", if i == 0 { "M" } else { "L" })
                })
                .collect::<Vec<_>>()
                .join(" ");
            out.push(format!(
                "<path d=\"{d}\" fill=\"none\" stroke=\"{}\" stroke-width=\"2.4\" stroke-linecap=\"round\" stroke-linejoin=\"round\"/>",
                hex(style.line)
            ));
        }

        for arrow in self.free_arrows() {
            let points = arrow.points();
            let d = points
                .iter()
                .enumerate()
                .map(|(i, p)| {
                    let (x, y) = map(egui::pos2(p.x, p.y));
                    format!("{} {x:.1} {y:.1}", if i == 0 { "M" } else { "L" })
                })
                .collect::<Vec<_>>()
                .join(" ");
            out.push(format!(
                "<path d=\"{d}\" fill=\"none\" stroke=\"{}\" stroke-width=\"2.4\" marker-end=\"url(#arrow)\"/>",
                hex(style.line)
            ));
        }

        for edge in self.edges() {
            if self.node(edge.from).is_none() || self.node(edge.to).is_none() {
                continue;
            }
            let Some(route) = edge_route(self, edge) else {
                continue;
            };
            let d = route_path(map, &route);
            let marker_start = if matches!(edge.arrow, ArrowEnd::Start | ArrowEnd::Both) {
                " marker-start=\"url(#arrow)\""
            } else {
                ""
            };
            let marker_end = if matches!(edge.arrow, ArrowEnd::End | ArrowEnd::Both) {
                " marker-end=\"url(#arrow)\""
            } else {
                ""
            };
            out.push(format!(
                "<path d=\"{d}\" fill=\"none\" stroke=\"{}\" stroke-width=\"{}\"{marker_start}{marker_end}/>",
                hex(style.line),
                style.line_width
            ));
            if !edge.label.trim().is_empty() {
                let (mx, my) = map(route_midpoint(&route));
                let width = edge.label.chars().count() as f32 * 12.0 + 24.0;
                out.push(format!(
                    "<rect x=\"{:.1}\" y=\"{:.1}\" width=\"{width:.1}\" height=\"18\" rx=\"5\" fill=\"{}\"/>",
                    mx - 12.0,
                    my - 9.0,
                    hex(style.background)
                ));
                out.push(text_svg(mx, my + 4.0, &edge.label, 12.0, style.text));
            }
        }

        for (_, node) in self.nodes() {
            let (x, y) = map(egui::pos2(node.pos.x, node.pos.y));
            let w = node.size.x;
            let h = node.size.y;
            // 旋转节点：先把该节点的 SVG 元素收集到临时 out 尾部，最后包一层 <g transform>。
            let node_svg_start = out.len();
            let rotation_deg = node.style.rotation.map(|r| r.to_degrees());
            // 与画布 paint_nodes 一致：默认节点无背景色、深色线条框；预设节点用自己的配色。
            let fill = node.style.fill.unwrap_or(Color32::TRANSPARENT);
            let stroke = node.style.stroke.unwrap_or(style.text);
            // 公式节点：外框 + RaTeX 公式三角网格转 SVG 矢量路径。
            if let Some(source) = node.formula_source() {
                let radius = node
                    .style
                    .corner_radius
                    .unwrap_or(style.corner_radius)
                    .min(w.min(h) * 0.5);
                let surface = if fill.a() == 0 {
                    style.background
                } else {
                    fill
                };
                out.push(format!(
                    "<rect x=\"{x:.1}\" y=\"{y:.1}\" width=\"{w:.1}\" height=\"{h:.1}\" rx=\"{radius:.1}\" fill=\"{}\" stroke=\"{}\" stroke-width=\"2.5\"/>",
                    hex(surface),
                    hex(stroke)
                ));
                let rect = egui::Rect::from_min_size(egui::pos2(x, y), egui::vec2(w, h));
                out.push(crate::formula::formula_svg(source, rect, node, style));
                wrap_svg_rotation(
                    &mut out,
                    node_svg_start,
                    rotation_deg,
                    node.style.flip_h.unwrap_or(false),
                    node.style.flip_v.unwrap_or(false),
                    x + w / 2.0,
                    y + h / 2.0,
                );
                continue;
            }

            // 地图节点：直接导出矢量轮廓路径（与画布 map_shapes 共用归一化几何），不画卡片外框。
            if let Some(map) = &node.map {
                let rect = egui::Rect::from_min_size(egui::pos2(x, y), egui::vec2(w, h));
                out.push(crate::map::map_svg(&map.map_id, rect, style));
                wrap_svg_rotation(
                    &mut out,
                    node_svg_start,
                    rotation_deg,
                    node.style.flip_h.unwrap_or(false),
                    node.style.flip_v.unwrap_or(false),
                    x + w / 2.0,
                    y + h / 2.0,
                );
                continue;
            }

            // 图表节点：纯原生图元转 SVG（与画布 chart_shapes 共用同一份绘制描述）。
            if let Some(chart) = &node.chart {
                let chart_fill = fill;
                let radius = node
                    .style
                    .corner_radius
                    .unwrap_or(style.corner_radius)
                    .min(w.min(h) * 0.5);
                let surface = if chart_fill.a() == 0 {
                    crate::chart_surface(style)
                } else {
                    chart_fill
                };
                out.push(format!(
                    "<rect x=\"{x:.1}\" y=\"{y:.1}\" width=\"{w:.1}\" height=\"{h:.1}\" rx=\"{radius:.1}\" fill=\"{}\" stroke=\"{}\" stroke-width=\"2.5\"/>",
                    hex(surface),
                    hex(stroke)
                ));
                let rect = egui::Rect::from_min_size(egui::pos2(x, y), egui::vec2(w, h));
                for shape in crate::chart_shapes(chart, rect, style, 1.0) {
                    out.push(chart_shape_svg(&shape));
                }
                wrap_svg_rotation(
                    &mut out,
                    node_svg_start,
                    rotation_deg,
                    node.style.flip_h.unwrap_or(false),
                    node.style.flip_v.unwrap_or(false),
                    x + w / 2.0,
                    y + h / 2.0,
                );
                continue;
            }

            // 图片节点：内嵌 data URI（本地）或图床 URL（网络），底部文字复用 node.text。
            if let Some(image) = &node.image {
                if image.is_remote_url() || image.is_data_uri() {
                    let caption_h = if node.text.trim().is_empty() {
                        0.0
                    } else {
                        26.0
                    };
                    let img_h = h - caption_h;
                    // SVG 属性里的 & 必须转义，图床 URL 常带签名查询串。
                    let href = image.url.replace('&', "&amp;").replace('"', "&quot;");
                    out.push(format!(
                        "<image x=\"{x:.1}\" y=\"{y:.1}\" width=\"{w:.1}\" height=\"{img_h:.1}\" href=\"{href}\" preserveAspectRatio=\"xMidYMid meet\"/>"
                    ));
                    if !node.text.trim().is_empty() {
                        out.push(text_svg(
                            x + w / 2.0,
                            y + img_h + 18.0,
                            &node.text,
                            node.style.font_size.unwrap_or(style.font_size),
                            style.text,
                        ));
                    }
                }
                wrap_svg_rotation(
                    &mut out,
                    node_svg_start,
                    rotation_deg,
                    node.style.flip_h.unwrap_or(false),
                    node.style.flip_v.unwrap_or(false),
                    x + w / 2.0,
                    y + h / 2.0,
                );
                continue;
            }

            // 表格节点：画外框 + 网格线 + 单元格文字，与画布 draw_table 一致。
            if let Some(table) = &node.table {
                let cw = w / table.cols as f32;
                let ch = h / table.rows as f32;
                let grid = hex(Color32::from_gray(170));
                out.push(format!(
                    "<rect x=\"{x:.1}\" y=\"{y:.1}\" width=\"{w:.1}\" height=\"{h:.1}\" fill=\"{}\" stroke=\"{grid}\" stroke-width=\"1\"/>",
                    hex(fill)
                ));
                for col in 1..table.cols {
                    let gx = x + cw * col as f32;
                    out.push(format!(
                        "<line x1=\"{gx:.1}\" y1=\"{y:.1}\" x2=\"{gx:.1}\" y2=\"{:.1}\" stroke=\"{grid}\" stroke-width=\"1\"/>",
                        y + h
                    ));
                }
                for row in 1..table.rows {
                    let gy = y + ch * row as f32;
                    out.push(format!(
                        "<line x1=\"{x:.1}\" y1=\"{gy:.1}\" x2=\"{:.1}\" y2=\"{gy:.1}\" stroke=\"{grid}\" stroke-width=\"1\"/>",
                        x + w
                    ));
                }
                let font_size = node.style.font_size.unwrap_or(style.font_size);
                for row in 0..table.rows {
                    for col in 0..table.cols {
                        let text = table.cell(row, col);
                        if text.trim().is_empty() {
                            continue;
                        }
                        let cx = x + cw * (col as f32 + 0.5);
                        let cy = y + ch * (row as f32 + 0.5) + font_size * 0.35;
                        out.push(text_svg(cx, cy, text, font_size, style.text));
                    }
                }
                wrap_svg_rotation(
                    &mut out,
                    node_svg_start,
                    rotation_deg,
                    node.style.flip_h.unwrap_or(false),
                    node.style.flip_v.unwrap_or(false),
                    x + w / 2.0,
                    y + h / 2.0,
                );
                continue;
            }

            // ER / 智能图形优先走专用 SVG 路径，保证导出与画布 paint_glyph 一致。
            let special_svg = node
                .glyph
                .and_then(|g| er_glyph_svg(g, x, y, w, h, fill, stroke))
                .or_else(|| {
                    node.glyph
                        .and_then(|g| smart_glyph_svg(g, x, y, w, h, fill, stroke))
                });
            if let Some(special_shapes) = special_svg {
                for shape in special_shapes {
                    out.push(shape);
                }
                out.push(node_text_svg(
                    node,
                    x + w / 2.0,
                    y + h / 2.0 + 5.0,
                    node.style.font_size.unwrap_or(style.font_size),
                    style.text,
                ));
                wrap_svg_rotation(
                    &mut out,
                    node_svg_start,
                    rotation_deg,
                    node.style.flip_h.unwrap_or(false),
                    node.style.flip_v.unwrap_or(false),
                    x + w / 2.0,
                    y + h / 2.0,
                );
                continue;
            }
            let shapes: Vec<String> = match node.shape {
                NodeShape::Rect
                | NodeShape::Rounded
                | NodeShape::Text
                | NodeShape::Note
                | NodeShape::Cylinder
                | NodeShape::Document
                | NodeShape::Dashed
                | NodeShape::Bracket
                | NodeShape::Envelope
                | NodeShape::DocumentMark
                | NodeShape::DocumentGear
                | NodeShape::Class
                | NodeShape::Interface
                | NodeShape::Enum
                | NodeShape::Package
                | NodeShape::Actor
                | NodeShape::Lifeline
                | NodeShape::Participant
                | NodeShape::Message
                | NodeShape::Lane
                | NodeShape::Pool
                | NodeShape::Phase
                | NodeShape::Gate => {
                    let default_radius =
                        if matches!(node.shape, NodeShape::Rounded | NodeShape::Text) {
                            style.corner_radius
                        } else {
                            2.0
                        };
                    let radius = node.style.corner_radius.unwrap_or(default_radius);
                    let s = hex(stroke);
                    let border = if node.shape == NodeShape::Dashed {
                        " stroke-dasharray=\"9 6\""
                    } else {
                        ""
                    };
                    let mut parts = vec![format!(
                        "<rect x=\"{x:.1}\" y=\"{y:.1}\" width=\"{w:.1}\" height=\"{h:.1}\" rx=\"{radius:.1}\" fill=\"{}\" stroke=\"{}\" stroke-width=\"2\"{border}/>",
                        hex(fill),
                        hex(stroke)
                    )];
                    match node.shape {
                        NodeShape::Note
                        | NodeShape::Document
                        | NodeShape::DocumentMark
                        | NodeShape::DocumentGear => {
                            let fx = x + w - 14.0;
                            parts.push(format!(
                                "<path d=\"M {fx:.1} {y:.1} L {fx:.1} {:.1} L {:.1} {y:.1}\" fill=\"none\" stroke=\"{}\" stroke-width=\"2\"/>",
                                y + 14.0,
                                fx + 14.0,
                                hex(stroke)
                            ));
                            if node.shape == NodeShape::DocumentMark {
                                parts.push(format!(
                                    "<circle cx=\"{:.1}\" cy=\"{:.1}\" r=\"3\" fill=\"{}\"/>",
                                    x + w / 2.0,
                                    y + h - 12.0,
                                    hex(stroke)
                                ));
                            } else if node.shape == NodeShape::DocumentGear {
                                let cx = x + w / 2.0;
                                let cy = y + h - 12.0;
                                parts.push(format!(
                                    "<circle cx=\"{cx:.1}\" cy=\"{cy:.1}\" r=\"4\" fill=\"none\" stroke=\"{}\" stroke-width=\"2\"/>",
                                    hex(stroke)
                                ));
                                for i in 0..8 {
                                    let a = i as f32 * std::f32::consts::TAU / 8.0;
                                    parts.push(format!(
                                        "<line x1=\"{:.1}\" y1=\"{:.1}\" x2=\"{:.1}\" y2=\"{:.1}\" stroke=\"{}\" stroke-width=\"2\"/>",
                                        cx + a.cos() * 4.0,
                                        cy + a.sin() * 4.0,
                                        cx + a.cos() * 7.0,
                                        cy + a.sin() * 7.0,
                                        hex(stroke)
                                    ));
                                }
                            }
                        }
                        NodeShape::Bracket => {
                            let inset = 10.0;
                            parts.push(format!(
                                "<path d=\"M {:.1} {y:.1} L {x:.1} {y:.1} L {x:.1} {:.1} M {:.1} {y:.1} L {:.1} {y:.1} L {:.1} {:.1}\" fill=\"none\" stroke=\"{}\" stroke-width=\"2\"/>",
                                x + inset,
                                y + h,
                                x + w - inset,
                                x + w,
                                x + w,
                                y + h,
                                hex(stroke)
                            ));
                        }
                        NodeShape::Envelope => {
                            let (cx, cy, x2, y2) = (x + w / 2.0, y + h / 2.0, x + w, y + h);
                            parts.push(format!(
                                "<path d=\"M {x:.1} {y:.1} L {cx:.1} {cy:.1} L {x2:.1} {y:.1} M {x:.1} {y2:.1} L {cx:.1} {cy:.1} L {x2:.1} {y2:.1}\" fill=\"none\" stroke=\"{}\" stroke-width=\"2\"/>",
                                hex(stroke)
                            ));
                        }
                        NodeShape::Cylinder => {
                            for cy in [y + 7.0, y + h - 7.0] {
                                parts.push(format!(
                                    "<ellipse cx=\"{:.1}\" cy=\"{cy:.1}\" rx=\"{:.1}\" ry=\"7\" fill=\"none\" stroke=\"{}\" stroke-width=\"2\"/>",
                                    x + w / 2.0,
                                    w / 2.0,
                                    hex(stroke)
                                ));
                            }
                        }
                        NodeShape::Class | NodeShape::Interface | NodeShape::Enum => {
                            for y in [y + h / 3.0, y + h * 2.0 / 3.0] {
                                parts.push(format!(
                                    "<line x1=\"{x:.1}\" y1=\"{y:.1}\" x2=\"{:.1}\" y2=\"{y:.1}\" stroke=\"{s}\" stroke-width=\"2\"/>",
                                    x + w
                                ));
                            }
                        }
                        NodeShape::Package => {
                            parts.push(format!(
                                "<path d=\"M {x:.1} {y:.1} L {:.1} {y:.1} L {:.1} {:.1}\" fill=\"none\" stroke=\"{s}\" stroke-width=\"2\"/>",
                                x + 24.0,
                                x + 24.0,
                                y + 10.0
                            ));
                        }
                        NodeShape::Actor => {
                            let cx = x + w / 2.0;
                            let cy = y + h / 2.0;
                            parts.push(format!(
                                "<circle cx=\"{cx:.1}\" cy=\"{:.1}\" r=\"7\" fill=\"none\" stroke=\"{s}\" stroke-width=\"2\"/>",
                                cy - 14.0
                            ));
                            parts.push(format!(
                                "<path d=\"M {cx:.1} {:.1} L {cx:.1} {:.1} M {:.1} {cx:.1} L {:.1} {cx:.1} M {cx:.1} {:.1} L {:.1} {:.1} M {cx:.1} {:.1} L {:.1} {:.1}\" fill=\"none\" stroke=\"{s}\" stroke-width=\"2\"/>",
                                cy - 7.0,
                                cy + 14.0,
                                cx - 14.0,
                                cx + 14.0,
                                cy + 14.0,
                                cx - 10.0,
                                cy + 26.0,
                                cy + 14.0,
                                cx + 10.0,
                                cy + 26.0
                            ));
                        }
                        NodeShape::Lifeline => {
                            let cx = x + w / 2.0;
                            parts.push(format!(
                                "<circle cx=\"{cx:.1}\" cy=\"{:.1}\" r=\"6\" fill=\"none\" stroke=\"{s}\" stroke-width=\"2\"/>",
                                y + 10.0
                            ));
                            parts.push(format!(
                                "<line x1=\"{cx:.1}\" y1=\"{:.1}\" x2=\"{cx:.1}\" y2=\"{:.1}\" stroke=\"{s}\" stroke-width=\"2\" stroke-dasharray=\"7 6\"/>",
                                y + 22.0,
                                y + h - 4.0
                            ));
                        }
                        NodeShape::Participant | NodeShape::Phase => {
                            let ly = y + 16.0;
                            parts.push(format!(
                                "<line x1=\"{x:.1}\" y1=\"{ly:.1}\" x2=\"{:.1}\" y2=\"{ly:.1}\" stroke=\"{s}\" stroke-width=\"2\"/>",
                                x + w
                            ));
                        }
                        NodeShape::Message => {
                            let cy = y + h / 2.0;
                            parts.push(format!(
                                "<path d=\"M {:.1} {cy:.1} L {:.1} {cy:.1} M {:.1} {:.1} L {:.1} {cy:.1} M {:.1} {:.1} L {:.1} {cy:.1}\" fill=\"none\" stroke=\"{s}\" stroke-width=\"2\"/>",
                                x + 8.0,
                                x + w - 8.0,
                                x + w - 15.0,
                                cy - 4.0,
                                x + w - 8.0,
                                x + w - 15.0,
                                cy + 4.0,
                                x + w - 8.0
                            ));
                        }
                        NodeShape::Lane => {
                            let lx = x + w * 0.32;
                            parts.push(format!(
                                "<line x1=\"{lx:.1}\" y1=\"{:.1}\" x2=\"{lx:.1}\" y2=\"{:.1}\" stroke=\"{s}\" stroke-width=\"2\" stroke-dasharray=\"8 6\"/>",
                                y + 4.0,
                                y + h - 4.0
                            ));
                        }
                        NodeShape::Pool => {
                            let lx = x + 36.0;
                            parts.push(format!(
                                "<line x1=\"{lx:.1}\" y1=\"{y:.1}\" x2=\"{lx:.1}\" y2=\"{:.1}\" stroke=\"{s}\" stroke-width=\"2\"/>",
                                y + h
                            ));
                        }
                        NodeShape::Gate => {
                            let cx = x + w / 2.0;
                            let cy = y + h / 2.0;
                            parts.push(format!(
                                "<polygon points=\"{cx:.1},{:.1} {:.1},{cy:.1} {cx:.1},{:.1} {:.1},{cy:.1}\" fill=\"{}\" stroke=\"{s}\" stroke-width=\"2\"/>",
                                cy - 9.0,
                                cx + 9.0,
                                cy + 9.0,
                                cx - 9.0,
                                hex(shade(fill, 0.12))
                            ));
                        }
                        _ => {}
                    }
                    parts
                }
                NodeShape::Ellipse => vec![format!(
                    "<ellipse cx=\"{:.1}\" cy=\"{:.1}\" rx=\"{:.1}\" ry=\"{:.1}\" fill=\"{}\" stroke=\"{}\" stroke-width=\"2\"/>",
                    x + w / 2.0,
                    y + h / 2.0,
                    w / 2.0,
                    h / 2.0,
                    hex(fill),
                    hex(stroke)
                )],
                NodeShape::Pyramid => {
                    let rect = egui::Rect::from_min_size(egui::pos2(x, y), egui::vec2(w, h));
                    let bands = crate::pyramid_bands(rect);
                    let shades = [shade(fill, 0.28), fill, shade(fill, -0.14)];
                    bands
                        .iter()
                        .zip(shades)
                        .map(|(pts, color)| {
                            let points = pts
                                .iter()
                                .map(|p| format!("{:.1},{:.1}", p.x, p.y))
                                .collect::<Vec<_>>()
                                .join(" ");
                            format!("<polygon points=\"{points}\" fill=\"{}\"/>", hex(color))
                        })
                        .collect()
                }
                shape if shape.is_polygon() => {
                    let rect = egui::Rect::from_min_size(egui::pos2(x, y), egui::vec2(w, h));
                    let pts = shape_polygon(shape, rect);
                    let points = pts
                        .iter()
                        .map(|p| format!("{:.1},{:.1}", p.x, p.y))
                        .collect::<Vec<_>>()
                        .join(" ");
                    let mut parts = vec![format!(
                        "<polygon points=\"{points}\" fill=\"{}\" stroke=\"{}\" stroke-width=\"2\"/>",
                        hex(fill),
                        hex(stroke)
                    )];
                    if shape == NodeShape::HexagonLock {
                        let cx = x + w / 2.0;
                        let cy = y + h / 2.0;
                        parts.push(format!(
                            "<rect x=\"{:.1}\" y=\"{:.1}\" width=\"12\" height=\"10\" rx=\"2\" fill=\"none\" stroke=\"{}\" stroke-width=\"2\"/>",
                            cx - 6.0,
                            cy - 2.0,
                            hex(stroke)
                        ));
                        parts.push(format!(
                            "<path d=\"M {:.1} {:.1} A 4 4 0 0 1 {:.1} {:.1}\" fill=\"none\" stroke=\"{}\" stroke-width=\"2\"/>",
                            cx - 4.0,
                            cy - 4.0,
                            cx + 4.0,
                            cy - 4.0,
                            hex(stroke)
                        ));
                    }
                    parts
                }
                _ => {
                    if let Some(glyph) = node.glyph {
                        let rect = egui::Rect::from_min_size(egui::pos2(x, y), egui::vec2(w, h));
                        match glyph {
                            NodeShapeGlyph::Ellipse { ring, heavy } => {
                                let sw = if heavy { 3.0 } else { 2.0 };
                                let mut parts = vec![format!(
                                    "<ellipse cx=\"{:.1}\" cy=\"{:.1}\" rx=\"{:.1}\" ry=\"{:.1}\" fill=\"{}\" stroke=\"{}\" stroke-width=\"{}\"/>",
                                    x + w / 2.0,
                                    y + h / 2.0,
                                    w / 2.0,
                                    h / 2.0,
                                    hex(fill),
                                    hex(stroke),
                                    sw
                                )];
                                if ring {
                                    parts.push(format!(
                                        "<ellipse cx=\"{:.1}\" cy=\"{:.1}\" rx=\"{:.1}\" ry=\"{:.1}\" fill=\"none\" stroke=\"{}\" stroke-width=\"{}\"/>",
                                        x + w / 2.0, y + h / 2.0, w * 0.33, h * 0.33, hex(stroke), sw
                                    ));
                                }
                                parts
                            }
                            NodeShapeGlyph::Rect { round }
                            | NodeShapeGlyph::DoubleRect { round } => {
                                let r = (w.min(h) / 2.0) * (round as f32 / 100.0);
                                let mut parts = vec![format!(
                                    "<rect x=\"{:.1}\" y=\"{:.1}\" width=\"{:.1}\" height=\"{:.1}\" rx=\"{:.1}\" fill=\"{}\" stroke=\"{}\" stroke-width=\"2\"/>",
                                    x,
                                    y,
                                    w,
                                    h,
                                    r,
                                    hex(fill),
                                    hex(stroke)
                                )];
                                if matches!(glyph, NodeShapeGlyph::DoubleRect { .. }) {
                                    let inset = w.min(h) * 0.14;
                                    parts.push(format!(
                                        "<rect x=\"{:.1}\" y=\"{:.1}\" width=\"{:.1}\" height=\"{:.1}\" rx=\"{:.1}\" fill=\"none\" stroke=\"{}\" stroke-width=\"2\"/>",
                                        x + inset, y + inset, w - inset * 2.0, h - inset * 2.0, r * 0.6, hex(stroke)
                                    ));
                                }
                                parts
                            }
                            NodeShapeGlyph::Flower { petals } => {
                                let n = petals.max(3) as f32;
                                let pr = w.min(h) / 2.0 * 0.52;
                                let orbit = w.min(h) / 2.0 - pr;
                                let mut parts = Vec::new();
                                for i in 0..petals.max(3) as usize {
                                    let a = i as f32 * std::f32::consts::TAU / n;
                                    parts.push(format!(
                                        "<circle cx=\"{:.1}\" cy=\"{:.1}\" r=\"{:.1}\" fill=\"{}\" stroke=\"{}\" stroke-width=\"2\"/>",
                                        x + w / 2.0 + orbit * a.cos(), y + h / 2.0 + orbit * a.sin(), pr, hex(fill), hex(stroke)
                                    ));
                                }
                                parts
                            }
                            _ => {
                                let pts = glyph_polygon(glyph, rect);
                                if pts.is_empty() {
                                    vec![format!(
                                        "<rect x=\"{:.1}\" y=\"{:.1}\" width=\"{:.1}\" height=\"{:.1}\" fill=\"{}\" stroke=\"{}\" stroke-width=\"2\"/>",
                                        x,
                                        y,
                                        w,
                                        h,
                                        hex(fill),
                                        hex(stroke)
                                    )]
                                } else {
                                    let points = pts
                                        .iter()
                                        .map(|p| format!("{:.1},{:.1}", p.x, p.y))
                                        .collect::<Vec<_>>()
                                        .join(" ");
                                    vec![format!(
                                        "<polygon points=\"{points}\" fill=\"{}\" stroke=\"{}\" stroke-width=\"2\"/>",
                                        hex(fill),
                                        hex(stroke)
                                    )]
                                }
                            }
                        }
                    } else {
                        Vec::new()
                    }
                }
            };
            for shape in shapes {
                out.push(shape);
            }
            out.push(node_text_svg(
                node,
                x + w / 2.0,
                y + h / 2.0 + 5.0,
                node.style.font_size.unwrap_or(style.font_size),
                style.text,
            ));
            wrap_svg_rotation(
                &mut out,
                node_svg_start,
                rotation_deg,
                node.style.flip_h.unwrap_or(false),
                node.style.flip_v.unwrap_or(false),
                x + w / 2.0,
                y + h / 2.0,
            );
        }

        if options.embed_source {
            let src = self.to_source().replace("]]>", "]]]]><![CDATA[>");
            out.push(format!(
                "<metadata id=\"markd-architecture-source\"><![CDATA[{src}]]></metadata>"
            ));
        }
        out.push("</svg>".to_string());
        out.join("\n")
    }

    /// 导出 Mermaid flowchart 文本。
    pub fn to_mermaid(&self) -> String {
        let mut lines = vec!["flowchart LR".to_string()];
        let mut ids: HashMap<_, _> = HashMap::new();
        for (i, (id, node)) in self.nodes().enumerate() {
            let local = format!("n{i}");
            ids.insert(id, local.clone());
            let label = escape_mermaid(&node.text);
            // Mermaid 没有星形/柱形等语法，导出时折叠到最接近的四类基础形状。
            let shape = match node.shape {
                NodeShape::Rounded | NodeShape::Text => format!("(\"{label}\")"),
                NodeShape::Rect
                | NodeShape::Note
                | NodeShape::Cylinder
                | NodeShape::Document
                | NodeShape::Dashed
                | NodeShape::Bracket
                | NodeShape::Envelope
                | NodeShape::DocumentMark
                | NodeShape::DocumentGear
                | NodeShape::Class
                | NodeShape::Interface
                | NodeShape::Enum
                | NodeShape::Package
                | NodeShape::Actor
                | NodeShape::Lifeline
                | NodeShape::Participant
                | NodeShape::Message
                | NodeShape::Lane
                | NodeShape::Pool
                | NodeShape::Phase
                | NodeShape::Gate => format!("[\"{label}\"]"),
                NodeShape::Diamond
                | NodeShape::Triangle
                | NodeShape::RightTriangle
                | NodeShape::Pentagon
                | NodeShape::Hexagon
                | NodeShape::Octagon
                | NodeShape::Star
                | NodeShape::Pyramid
                | NodeShape::HexagonLock => format!("{{\"{label}\"}}"),
                NodeShape::Ellipse | NodeShape::Cloud => format!("((\"{label}\"))"),
            };
            lines.push(format!("  {local}{shape};"));
        }
        for edge in self.edges() {
            let (Some(a), Some(b)) = (ids.get(&edge.from), ids.get(&edge.to)) else {
                continue;
            };
            let empty = edge.label.trim().is_empty();
            let link = match edge.arrow {
                ArrowEnd::None if empty => "---".to_string(),
                ArrowEnd::None => format!("---|\"{}\"|---", escape_mermaid(&edge.label)),
                ArrowEnd::Start if empty => "<--".to_string(),
                ArrowEnd::Start => format!("<--|\"{}\"|--", escape_mermaid(&edge.label)),
                ArrowEnd::Both if empty => "<-->".to_string(),
                ArrowEnd::Both => format!("<-->|\"{}\"|-->", escape_mermaid(&edge.label)),
                ArrowEnd::End if empty => "-->".to_string(),
                ArrowEnd::End => format!("-->|\"{}\"|", escape_mermaid(&edge.label)),
            };
            lines.push(format!("  {a} {link} {b};"));
        }
        lines.join("\n")
    }

    /// 从 Mermaid flowchart 文本导入。只解析常见节点/连线语法，复杂特性会忽略。
    pub fn from_mermaid(source: &str) -> Self {
        let mut graph = Self::new();
        let mut map: HashMap<String, crate::NodeId> = HashMap::new();
        let mut edges = Vec::new();
        for raw in source.lines() {
            let line = raw.trim().trim_end_matches(';').trim();
            if line.is_empty()
                || line.starts_with("%%")
                || ["flowchart LR", "flowchart TD", "graph LR", "graph TD"]
                    .iter()
                    .any(|k| line.eq_ignore_ascii_case(k))
            {
                continue;
            }
            if let Some((left, right, label)) = split_link(line) {
                let from = ensure_node(&mut graph, &mut map, &left);
                let to = ensure_node(&mut graph, &mut map, &right);
                edges.push((from, to, label));
            } else if let Some(node) = parse_node_decl(line) {
                ensure_node(&mut graph, &mut map, &node);
            }
        }
        for (from, to, label) in edges {
            if graph.connect(from, to) {
                if let Some(label) = label {
                    graph.set_edge_label(from, to, label);
                }
            }
        }
        graph.auto_layout(&[], crate::LayoutMode::Tree);
        graph
    }
}

#[derive(Clone, Debug)]
struct ParsedNode {
    id: String,
    label: String,
    shape: NodeShape,
}

fn ensure_node(
    graph: &mut ArchitectureGraph,
    map: &mut HashMap<String, crate::NodeId>,
    node: &ParsedNode,
) -> crate::NodeId {
    if let Some(id) = map.get(&node.id) {
        return *id;
    }
    let label = if node.label.is_empty() {
        node.id.clone()
    } else {
        node.label.clone()
    };
    let id = graph.add_node(egui::vec2(80.0, 80.0), label, node.shape);
    map.insert(node.id.clone(), id);
    id
}

fn parse_node_decl(line: &str) -> Option<ParsedNode> {
    let Some(opening) = line.find(|c| matches!(c, '[' | '(' | '{')) else {
        // 边线上的裸 ID：`n0 --> n1`。
        let id = line.trim();
        if id.is_empty() || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            return None;
        }
        return Some(ParsedNode {
            id: id.to_string(),
            label: String::new(),
            shape: NodeShape::Rect,
        });
    };
    let id = line[..opening].trim();
    if id.is_empty() {
        return None;
    }
    let rest = &line[opening..];
    let (shape, label) = if let Some(s) = rest.strip_prefix("((").and_then(|s| s.strip_suffix("))"))
    {
        (NodeShape::Ellipse, s)
    } else if let Some(s) = rest.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
        (NodeShape::Rect, s)
    } else if let Some(s) = rest.strip_prefix('{').and_then(|s| s.strip_suffix('}')) {
        (NodeShape::Diamond, s)
    } else if let Some(s) = rest.strip_prefix('(').and_then(|s| s.strip_suffix(')')) {
        (NodeShape::Rounded, s)
    } else {
        return None;
    };
    Some(ParsedNode {
        id: id.to_string(),
        label: label.trim_matches('"').to_string(),
        shape,
    })
}

/// 支持 `-->`, `---`, `<-->`, `-.->`, `==>`，以及 `-->|标签|` 形式。
fn split_link(line: &str) -> Option<(ParsedNode, ParsedNode, Option<String>)> {
    let tokens: Vec<&str> = line.split_whitespace().collect();
    let pos = tokens.iter().position(|t| {
        t.contains("-->")
            || *t == "---"
            || t.contains("<-->")
            || t.contains("-.->")
            || t.contains("==>")
    })?;
    let left_src = tokens[..pos].join(" ");
    let right_src = tokens[pos + 1..].join(" ");
    let label = tokens[pos]
        .split('|')
        .nth(1)
        .map(|s| s.trim_matches('"').to_string());
    Some((
        parse_node_decl(left_src.trim())?,
        parse_node_decl(right_src.trim())?,
        label,
    ))
}

fn route_path(map: impl Fn(egui::Pos2) -> (f32, f32), route: &EdgeRoute) -> String {
    match route {
        EdgeRoute::Bezier(pts) => {
            let a = map(pts[0]);
            let b = map(pts[1]);
            let c = map(pts[2]);
            format!(
                "M {:.1} {:.1} Q {:.1} {:.1} {:.1} {:.1}",
                a.0, a.1, b.0, b.1, c.0, c.1
            )
        }
        EdgeRoute::Polyline(pts) => {
            let mut out = String::new();
            for (i, p) in pts.iter().enumerate() {
                let (x, y) = map(*p);
                if i == 0 {
                    out.push_str(&format!("M {x:.1} {y:.1}"));
                } else {
                    out.push_str(&format!(" L {x:.1} {y:.1}"));
                }
            }
            out
        }
    }
}

fn escape_mermaid(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "<br/>")
}

/// 把一个节点已经生成的 SVG 元素（out[start..]）包进 <g transform="rotate(...)">，
/// 让导出图与画布上旋转后的节点一致。deg 为 None 或 0 时不动。
fn chart_paint_attrs(fill: Option<egui::Color32>, stroke: Option<(f32, egui::Color32)>) -> String {
    let mut attrs = String::new();
    match fill {
        Some(c) if c.a() > 0 => {
            attrs.push_str(&format!(" fill=\"{}\"", hex(c)));
            if c.a() < 255 {
                attrs.push_str(&format!(" fill-opacity=\"{:.3}\"", c.a() as f32 / 255.0));
            }
        }
        _ => attrs.push_str(" fill=\"none\""),
    }
    if let Some((w, c)) = stroke
        && c.a() > 0
    {
        attrs.push_str(&format!(" stroke=\"{}\" stroke-width=\"{w:.2}\"", hex(c)));
        if c.a() < 255 {
            attrs.push_str(&format!(" stroke-opacity=\"{:.3}\"", c.a() as f32 / 255.0));
        }
    }
    attrs
}

fn chart_points(points: &[egui::Pos2]) -> String {
    points
        .iter()
        .map(|p| format!("{:.2},{:.2}", p.x, p.y))
        .collect::<Vec<_>>()
        .join(" ")
}

/// 单个图表图元转 SVG 元素（导出与画布 chart_shapes 一一对应）。
fn chart_shape_svg(shape: &crate::ChartShape) -> String {
    use crate::ChartShape as S;
    match shape {
        S::Rect {
            rect,
            radius,
            fill,
            stroke,
        } => format!(
            "<rect x=\"{:.2}\" y=\"{:.2}\" width=\"{:.2}\" height=\"{:.2}\" rx=\"{:.2}\"{}/>",
            rect.min.x,
            rect.min.y,
            rect.width(),
            rect.height(),
            radius.min(rect.width().min(rect.height()) * 0.5),
            chart_paint_attrs(*fill, *stroke)
        ),
        S::Polygon {
            points,
            fill,
            stroke,
        } => format!(
            "<polygon points=\"{}\"{}/>",
            chart_points(points),
            chart_paint_attrs(Some(*fill), *stroke)
        ),
        S::Polyline { points, stroke } => format!(
            "<polyline points=\"{}\" fill=\"none\" stroke=\"{}\" stroke-width=\"{:.2}\" stroke-linecap=\"round\" stroke-linejoin=\"round\"/>",
            chart_points(points),
            hex(stroke.1),
            stroke.0
        ),
        S::FilledMesh { points, fill } => {
            let mut out = String::new();
            for tri in points.chunks_exact(3) {
                out.push_str(&format!(
                    "<polygon points=\"{}\" fill=\"{}\" stroke=\"none\"/>",
                    chart_points(tri),
                    hex(*fill)
                ));
            }
            out
        }
        S::Circle {
            center,
            radius,
            fill,
            stroke,
        } => format!(
            "<circle cx=\"{:.2}\" cy=\"{:.2}\" r=\"{:.2}\"{}/>",
            center.x,
            center.y,
            radius,
            chart_paint_attrs(*fill, *stroke)
        ),
        S::Text {
            pos,
            text,
            size,
            color,
            align,
        } => {
            let (anchor, dx) = match align.x() {
                egui::Align::Min => ("start", 0.0),
                egui::Align::Center => ("middle", 0.0),
                egui::Align::Max => ("end", 0.0),
            };
            let baseline = match align.y() {
                egui::Align::Min => pos.y + *size * 0.82,
                egui::Align::Center => pos.y + *size * 0.35,
                egui::Align::Max => pos.y,
            };
            format!(
                "<text x=\"{:.2}\" y=\"{:.2}\" text-anchor=\"{anchor}\" font-family=\"sans-serif\" font-size=\"{:.2}\"{}/>",
                pos.x + dx,
                baseline,
                size,
                chart_paint_attrs(Some(*color), None)
            )
            .replace("/>", &format!(">{}</text>", xml_escape(text)))
        }
    }
}

fn wrap_svg_rotation(
    out: &mut Vec<String>,
    start: usize,
    deg: Option<f32>,
    flip_h: bool,
    flip_v: bool,
    cx: f32,
    cy: f32,
) {
    let deg = deg.unwrap_or(0.0);
    let has_rot = deg.abs() > 1e-6;
    let has_flip = flip_h || flip_v;
    if (!has_rot && !has_flip) || start >= out.len() {
        return;
    }
    let mut tf = String::new();
    if has_rot {
        tf.push_str(&format!("rotate({deg:.3} {cx:.1} {cy:.1})"));
    }
    if has_flip {
        if !tf.is_empty() {
            tf.push(' ');
        }
        let sx = if flip_h { -1.0 } else { 1.0 };
        let sy = if flip_v { -1.0 } else { 1.0 };
        tf.push_str(&format!(
            "translate({cx:.1} {cy:.1}) scale({sx:.0} {sy:.0}) translate({:.1} {:.1})",
            -cx, -cy
        ));
    }
    let tail: Vec<String> = out.drain(start..).collect();
    out.push(format!("<g transform=\"{tf}\">"));
    out.extend(tail);
    out.push("</g>".to_string());
}

fn hex(c: Color32) -> String {
    // 全透明（默认节点的无背景色）写成 SVG 的 none，否则会变成不透明的黑块。
    if c.a() == 0 {
        return "none".to_string();
    }
    format!("#{:02x}{:02x}{:02x}", c.r(), c.g(), c.b())
}

fn node_text_svg(node: &crate::ArchNode, x: f32, y: f32, size: f32, color: Color32) -> String {
    // 矢量文本：导出为空心描边文字，与画布的轮廓效果一致。
    if node.style.vector_text == Some(true) {
        let weight = if node.style.bold == Some(true) {
            " font-weight=\"bold\""
        } else {
            ""
        };
        return format!(
            "<text x=\"{x:.1}\" y=\"{y:.1}\" text-anchor=\"middle\" font-family=\"sans-serif\" font-size=\"{size:.1}\" fill=\"none\" stroke=\"{}\" stroke-width=\"1.2\" stroke-linejoin=\"round\"{weight}>{}</text>",
            hex(color),
            xml_escape(&node.text)
        );
    }
    text_svg(x, y, &node.text, size, color)
}

fn text_svg(x: f32, y: f32, text: &str, size: f32, color: Color32) -> String {
    format!(
        "<text x=\"{x:.1}\" y=\"{y:.1}\" text-anchor=\"middle\" font-family=\"sans-serif\" font-size=\"{size:.1}\" fill=\"{}\">{}</text>",
        hex(color),
        xml_escape(text)
    )
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// 把 SVG 栅格化成 PNG 字节。字体库只加载一次。
fn json_str(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for ch in value.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn json_num<T: std::fmt::Display>(value: Option<T>) -> String {
    value
        .map(|v| v.to_string())
        .unwrap_or_else(|| "null".to_string())
}

fn json_bool(value: Option<bool>) -> String {
    value
        .map(|v| v.to_string())
        .unwrap_or_else(|| "null".to_string())
}

fn json_color(value: Option<Color32>) -> String {
    value
        .map(|c| json_str(&hex(c)))
        .unwrap_or_else(|| "null".to_string())
}

fn json_vec2(value: Option<egui::Vec2>) -> String {
    value
        .map(|v| format!("{{\"x\":{},\"y\":{}}}", v.x, v.y))
        .unwrap_or_else(|| "null".to_string())
}

fn node_style_json(node: &crate::ArchNode) -> String {
    use crate::{NodeStyleOverride, TextDirection};
    let style: &NodeStyleOverride = &node.style;
    let family = style
        .font_family
        .as_deref()
        .map(json_str)
        .unwrap_or_else(|| "null".to_string());
    let text_warp = style
        .text_warp
        .map(|v| json_str(v.label()))
        .unwrap_or_else(|| "null".to_string());
    let list_style = style
        .list_style
        .map(|v| json_str(v.label()))
        .unwrap_or_else(|| "null".to_string());
    let text_direction = style
        .text_direction
        .map(|v| match v {
            TextDirection::Horizontal => "\"horizontal\"",
            TextDirection::VerticalLtr => "\"vertical-ltr\"",
            TextDirection::VerticalRtl => "\"vertical-rtl\"",
        })
        .unwrap_or("null")
        .to_string();
    format!(
        concat!(
            "{{\"fill\":{},\"stroke\":{},\"strokeWidth\":{},",
            "\"cornerRadius\":{},\"shadow\":{},\"shadowOffset\":{},",
            "\"zOrder\":{},\"rotation\":{},\"flipH\":{},\"flipV\":{},",
            "\"lockFlags\":{},\"fontSize\":{},\"fontFamily\":{},",
            "\"textColor\":{},\"highlight\":{},\"bold\":{},",
            "\"italic\":{},\"underline\":{},\"strikethrough\":{},",
            "\"superscript\":{},\"subscript\":{},\"textWarp\":{},",
            "\"listStyle\":{},\"textDirection\":{},\"hAlign\":{},",
            "\"vAlign\":{},\"lineHeight\":{},\"letterSpacing\":{},\"vectorText\":{}}}"
        ),
        json_color(style.fill),
        json_color(style.stroke),
        json_num(style.stroke_width),
        json_num(style.corner_radius),
        json_color(style.shadow),
        json_vec2(style.shadow_offset),
        json_num(style.z_order),
        json_num(style.rotation),
        json_bool(style.flip_h),
        json_bool(style.flip_v),
        json_num(style.lock_flags),
        json_num(style.font_size),
        family,
        json_color(style.text_color),
        json_color(style.highlight),
        json_bool(style.bold),
        json_bool(style.italic),
        json_bool(style.underline),
        json_bool(style.strikethrough),
        json_bool(style.superscript),
        json_bool(style.subscript),
        text_warp,
        list_style,
        text_direction,
        json_str(&format!("{:?}", style.h_align)),
        json_str(&format!("{:?}", style.v_align)),
        json_num(style.line_height),
        json_num(style.letter_spacing),
        json_bool(style.vector_text),
    )
}

impl ArchitectureGraph {
    /// 结构化 JSON 源文件：包含节点、连线、分组、背景框及节点样式 / 图层状态。
    pub fn to_json(&self) -> String {
        let mut node_ids: HashMap<crate::NodeId, usize> = HashMap::new();
        let mut nodes = Vec::new();
        for (index, (id, node)) in self.nodes().enumerate() {
            node_ids.insert(id, index);
            let glyph_json = node
                .glyph
                .map(|g| json_str(&g.as_token()))
                .unwrap_or_else(|| "null".to_string());
            let dataviz_json = node
                .dataviz
                .as_deref()
                .map(json_str)
                .unwrap_or_else(|| "null".to_string());
            let table_json = node
                .table
                .as_ref()
                .map(|t| {
                    let cells: Vec<String> = t.cells.iter().map(|c| json_str(c)).collect();
                    format!(
                        "{{\"rows\":{},\"cols\":{},\"cells\":[{}]}}",
                        t.rows,
                        t.cols,
                        cells.join(",")
                    )
                })
                .unwrap_or_else(|| "null".to_string());
            let image_json = node
                .image
                .as_ref()
                .map(|im| format!("{{\"url\":{}}}", json_str(&im.url)))
                .unwrap_or_else(|| "null".to_string());
            let link_json = node
                .link
                .as_deref()
                .map(json_str)
                .unwrap_or_else(|| "null".to_string());
            let chart_json = node
                .chart
                .as_ref()
                .map(|c| {
                    format!(
                        "{{\"kind\":{},\"title\":{},\"data\":{}}}",
                        json_str(c.kind.token()),
                        json_str(&c.title),
                        json_str(&c.data)
                    )
                })
                .unwrap_or_else(|| "null".to_string());
            let map_json = node
                .map
                .as_ref()
                .map(|m| format!("{{\"id\":{}}}", json_str(&m.map_id)))
                .unwrap_or_else(|| "null".to_string());
            let formula_json = node
                .formula
                .as_deref()
                .map(json_str)
                .unwrap_or_else(|| "null".to_string());
            nodes.push(format!(
                concat!(
                    "{{\"id\":{},\"x\":{},\"y\":{},\"w\":{},\"h\":{},",
                    "\"shape\":{},\"glyph\":{},\"dataviz\":{},\"text\":{},\"table\":{},\"image\":{},\"link\":{},\"chart\":{},\"map\":{},\"formula\":{},\"style\":{}}}"
                ),
                index,
                node.pos.x,
                node.pos.y,
                node.size.x,
                node.size.y,
                json_str(node.shape.label()),
                glyph_json,
                dataviz_json,
                json_str(&node.text),
                table_json,
                image_json,
                link_json,
                chart_json,
                map_json,
                formula_json,
                node_style_json(node),
            ));
        }
        let edges: Vec<String> = self
            .edges()
            .iter()
            .map(|edge| {
                let from = node_ids.get(&edge.from).copied().unwrap_or(usize::MAX);
                let to = node_ids.get(&edge.to).copied().unwrap_or(usize::MAX);
                let waypoints: Vec<String> = edge
                    .waypoints
                    .iter()
                    .map(|p| format!("{{\"x\":{},\"y\":{}}}", p.x, p.y))
                    .collect();
                format!(
                    concat!(
                        "{{\"from\":{},\"to\":{},\"style\":{},\"arrow\":{},",
                        "\"label\":{},\"waypoints\":[{}],\"avoidObstacles\":{}}}"
                    ),
                    from,
                    to,
                    json_str(edge.style.label()),
                    json_str(edge.arrow.label()),
                    json_str(&edge.label),
                    waypoints.join(","),
                    edge.avoid_obstacles,
                )
            })
            .collect();
        let free_arrows: Vec<String> = self
            .free_arrows()
            .iter()
            .map(|arrow| {
                let bend_y = arrow
                    .bend_y
                    .map(|y| y.to_string())
                    .unwrap_or_else(|| "null".to_string());
                let bend_x = arrow
                    .bend_x
                    .map(|x| x.to_string())
                    .unwrap_or_else(|| "null".to_string());
                format!(
                    concat!(
                        "{{\"x1\":{},\"y1\":{},\"x2\":{},\"y2\":{},",
                        "\"bendY\":{},\"bendX\":{},\"inset\":{}}}"
                    ),
                    arrow.start.x,
                    arrow.start.y,
                    arrow.end.x,
                    arrow.end.y,
                    bend_y,
                    bend_x,
                    arrow.inset,
                )
            })
            .collect();
        let groups: Vec<String> = self
            .groups()
            .map(|(_, group)| {
                let members: Vec<String> = group
                    .members
                    .iter()
                    .map(|id| node_ids.get(id).copied().unwrap_or(usize::MAX).to_string())
                    .collect();
                format!(
                    "{{\"label\":{},\"members\":[{}],\"collapsed\":{}}}",
                    json_str(&group.label),
                    members.join(","),
                    group.collapsed,
                )
            })
            .collect();
        let frames: Vec<String> = self
            .frames()
            .map(|(_, frame)| {
                format!(
                    concat!("{{\"kind\":{},\"x\":{},\"y\":{},\"w\":{},\"h\":{},\"label\":{}}}"),
                    json_str(match frame.kind {
                        FrameKind::Region => "region",
                        FrameKind::Sticky => "sticky",
                    }),
                    frame.rect.min.x,
                    frame.rect.min.y,
                    frame.rect.width(),
                    frame.rect.height(),
                    json_str(&frame.label),
                )
            })
            .collect();
        let sketches: Vec<String> = self
            .sketches()
            .iter()
            .map(|s| {
                let pts: Vec<String> = s
                    .points
                    .iter()
                    .map(|p| format!("[{},{}]", p.x, p.y))
                    .collect();
                format!("{{\"points\":[{}]}}", pts.join(","))
            })
            .collect();
        let curves: Vec<String> = self
            .curves()
            .iter()
            .map(|c| {
                let pts = [c.p0, c.p1, c.p2, c.p3]
                    .iter()
                    .map(|p| format!("[{},{}]", p.x, p.y))
                    .collect::<Vec<_>>()
                    .join(",");
                format!("{{\"points\":[{}]}}", pts)
            })
            .collect();
        let lines: Vec<String> = self
            .lines()
            .iter()
            .map(|l| {
                format!(
                    "{{\"start\":[{},{}],\"end\":[{},{}],\"text\":{}}}",
                    l.start.x,
                    l.start.y,
                    l.end.x,
                    l.end.y,
                    json_str(&l.text)
                )
            })
            .collect();
        let beziers: Vec<String> = self
            .beziers()
            .iter()
            .map(|b| {
                let pts = [b.p0, b.p1, b.p2, b.p3]
                    .iter()
                    .map(|p| format!("[{},{}]", p.x, p.y))
                    .collect::<Vec<_>>()
                    .join(",");
                format!("{{\"points\":[{}],\"text\":{}}}", pts, json_str(&b.text))
            })
            .collect();
        format!(
            concat!(
                "{{\n  \"version\": 1,\n  \"nodes\": [{}],\n  \"edges\": [{}],\n",
                "  \"arrows\": [{}],\n  \"curves\": [{}],\n  \"sketches\": [{}],\n",
                "  \"lines\": [{}],\n  \"beziers\": [{}],\n",
                "  \"groups\": [{}],\n  \"frames\": [{}]\n}}\n"
            ),
            nodes.join(",\n    "),
            edges.join(",\n    "),
            free_arrows.join(",\n    "),
            curves.join(",\n    "),
            sketches.join(",\n    "),
            lines.join(",\n    "),
            beziers.join(",\n    "),
            groups.join(",\n    "),
            frames.join(",\n    "),
        )
    }
}

pub fn export_png(svg: &str, scale: f32) -> Option<Vec<u8>> {
    use std::sync::{Arc, OnceLock};

    static FONTDB: OnceLock<Arc<resvg::usvg::fontdb::Database>> = OnceLock::new();
    let fontdb = FONTDB
        .get_or_init(|| {
            let mut db = resvg::usvg::fontdb::Database::new();
            db.load_system_fonts();
            Arc::new(db)
        })
        .clone();
    let options = resvg::usvg::Options {
        fontdb,
        ..Default::default()
    };
    let tree = resvg::usvg::Tree::from_data(svg.as_bytes(), &options).ok()?;
    let scale = scale.clamp(0.25, 4.0);
    let w = (tree.size().width() * scale).round().max(1.0) as u32;
    let h = (tree.size().height() * scale).round().max(1.0) as u32;
    let mut pixmap = resvg::tiny_skia::Pixmap::new(w, h)?;
    resvg::render(
        &tree,
        resvg::tiny_skia::Transform::from_scale(scale, scale),
        &mut pixmap.as_mut(),
    );
    let mut rgba = pixmap.data().to_vec();
    for px in rgba.chunks_exact_mut(4) {
        let a = px[3] as u32;
        if a > 0 && a < 255 {
            px[0] = ((px[0] as u32 * 255) / a).min(255) as u8;
            px[1] = ((px[1] as u32 * 255) / a).min(255) as u8;
            px[2] = ((px[2] as u32 * 255) / a).min(255) as u8;
        }
    }
    let img = image::RgbaImage::from_raw(w, h, rgba)?;
    let mut out = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(img)
        .write_to(&mut out, image::ImageFormat::Png)
        .ok()?;
    Some(out.into_inner())
}
