use super::*;
use crate::prelude::*;

/// 把父子节点之间的连线写成 SVG path。
pub fn svg_connections(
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
    // 括号图：分组花括号与画布共用同一套几何。
    if style.skeleton.is_bracket_style() {
        emit_bracket_connections_svg(out, style, theme, layout, hidden, zoom);
        return;
    }
    // 基础思维导图：12 种预设共用画布里的连线几何。
    if style.skeleton.is_basic() {
        emit_basic_connections_svg(out, style, theme, layout, hidden, zoom);
        return;
    }
    // 圆形图：与画布共用同一份几何。
    if style.skeleton.is_circle() {
        for shape in circle_shapes(style, Pos2::ZERO, layout, hidden, zoom) {
            match shape {
                CircleShape::Disc(center, r, fill, stroke) => {
                    out.push_str(&format!(
                        "<circle cx=\"{:.1}\" cy=\"{:.1}\" r=\"{:.1}\" fill=\"{}\" />",
                        center.x,
                        center.y,
                        r,
                        css(fill)
                    ));
                    if let Some((c, w)) = stroke {
                        out.push_str(&format!(
                            "<circle cx=\"{:.1}\" cy=\"{:.1}\" r=\"{:.1}\" fill=\"none\" stroke=\"{}\" stroke-width=\"{:.1}\"/>",
                            center.x, center.y, r, css(c), w
                        ));
                    }
                }
                CircleShape::Ring(center, r, color, w) => {
                    out.push_str(&format!(
                        "<circle cx=\"{:.1}\" cy=\"{:.1}\" r=\"{:.1}\" fill=\"none\" stroke=\"{}\" stroke-width=\"{:.1}\"/>",
                        center.x, center.y, r, css(color), w
                    ));
                }
                CircleShape::Sector(pts, fill) => {
                    let attr = pts
                        .iter()
                        .map(|q| format!("{:.1},{:.1}", q.x, q.y))
                        .collect::<Vec<_>>()
                        .join(" ");
                    out.push_str(&format!(
                        "<polygon points=\"{attr}\" fill=\"{}\" />",
                        css(fill)
                    ));
                }
                CircleShape::Line(a, b, color, w) => {
                    out.push_str(&format!(
                        "<line x1=\"{:.1}\" y1=\"{:.1}\" x2=\"{:.1}\" y2=\"{:.1}\" stroke=\"{}\" stroke-width=\"{:.1}\" stroke-linecap=\"round\"/>",
                        a.x, a.y, b.x, b.y, css(color), w
                    ));
                }
            }
        }
        return;
    }
    // 树形表格：格子无缝贴合，不输出连线。
    if style.skeleton.is_tree_table() {
        return;
    }
    // 矩阵图：与画布共用同一份表格边框 / 花括号 / 树形几何。
    if style.skeleton.is_matrix() {
        let origin = Pos2::ZERO;
        for shape in matrix_shapes(style, theme, origin, layout, hidden, zoom) {
            match shape {
                MatrixShape::Filled(r, color) => {
                    out.push_str(&format!(
                        "<rect x=\"{:.1}\" y=\"{:.1}\" width=\"{:.1}\" height=\"{:.1}\" fill=\"{}\"/>",
                        r.min.x, r.min.y, r.width(), r.height(), css(color)
                    ));
                }
                MatrixShape::Rect(r, color, w) => {
                    out.push_str(&format!(
                        "<rect x=\"{:.1}\" y=\"{:.1}\" width=\"{:.1}\" height=\"{:.1}\" fill=\"none\" stroke=\"{}\" stroke-width=\"{:.1}\"/>",
                        r.min.x, r.min.y, r.width(), r.height(), css(color), w
                    ));
                }
                MatrixShape::Line(pts, color, w) => {
                    if pts.len() < 2 {
                        continue;
                    }
                    let mut d = format!("M {:.1} {:.1}", pts[0].x, pts[0].y);
                    for q in &pts[1..] {
                        d.push_str(&format!(" L {:.1} {:.1}", q.x, q.y));
                    }
                    out.push_str(&format!(
                        "<path d=\"{d}\" fill=\"none\" stroke=\"{}\" stroke-width=\"{:.1}\" stroke-linecap=\"round\" stroke-linejoin=\"round\"/>",
                        css(color), w
                    ));
                }
            }
        }
        return;
    }
    // 树形图：与画布共用同一份直线段几何。
    if style.skeleton.is_tree() {
        for seg in tree_segments(style, theme, Pos2::ZERO, layout, hidden, zoom) {
            if seg.points.len() < 2 {
                continue;
            }
            let mut d = format!("M {:.1} {:.1}", seg.points[0].x, seg.points[0].y);
            for q in &seg.points[1..] {
                d.push_str(&format!(" L {:.1} {:.1}", q.x, q.y));
            }
            out.push_str(&format!(
                "<path d=\"{d}\" fill=\"none\" stroke=\"{}\" stroke-width=\"{:.1}\" stroke-linecap=\"round\" stroke-linejoin=\"round\"/>",
                css(seg.color), seg.width
            ));
        }
        return;
    }
    for (i, n) in layout.metas.iter().enumerate() {
        let Some(parent) = n.parent else { continue };
        if hidden[i] || hidden[parent] {
            continue;
        }
        // 双列组织图不画中心主题到一级分支的连线。
        if style.skeleton == MindSkeleton::OrgDouble && n.depth == 1 {
            continue;
        }
        // 经典组织结构图：按父节点整体导出加粗横梁 + 细分垂线。
        if style.skeleton == MindSkeleton::OrgDown {
            if layout.metas[..i]
                .iter()
                .enumerate()
                .any(|(j, m)| m.parent == Some(parent) && !hidden[j])
            {
                continue;
            }
            let mut kids: Vec<usize> = (0..layout.metas.len())
                .filter(|&j| layout.metas[j].parent == Some(parent) && !hidden[j])
                .collect();
            if kids.is_empty() {
                continue;
            }
            kids.sort_by(|&l, &r| {
                layout.nodes[l]
                    .center
                    .x
                    .partial_cmp(&layout.nodes[r].center.x)
                    .unwrap_or(std::cmp::Ordering::Equal)
            });
            let pr = Rect::from_center_size(layout.nodes[parent].center, layout.nodes[parent].size);
            let top = kids.iter().fold(f32::INFINITY, |m, &k| {
                m.min(layout.nodes[k].center.y - layout.nodes[k].size.y / 2.0)
            });
            let mid = (pr.bottom() + top) / 2.0;
            let color_of = |branch: usize| {
                if style.rainbow {
                    rainbow_color(
                        style.rainbow_palette,
                        org_rainbow_index(style.skeleton, branch),
                    )
                } else {
                    style.line.unwrap_or_else(|| {
                        let canvas = style.canvas_color();
                        mix(canvas, theme.text, 0.26)
                    })
                }
            };
            let bus_w = (style.line_width * 2.2).max(1.8) * zoom;
            let drop_w = (style.line_width * 0.9).max(0.9) * zoom;
            let px = pr.center().x;
            let mut push = |d: String, color: Color32, w: f32| {
                out.push_str(&format!(
                    "<path d=\"{d}\" fill=\"none\" stroke=\"{}\" stroke-width=\"{w:.1}\" stroke-linecap=\"round\" stroke-linejoin=\"round\"/>",
                    css(color)
                ));
            };
            if kids.len() == 1 {
                let k = kids[0];
                let kt = layout.nodes[k].center.y - layout.nodes[k].size.y / 2.0;
                push(
                    format!("M {px:.1} {:.1} L {px:.1} {kt:.1}", pr.bottom()),
                    color_of(layout.metas[k].branch),
                    bus_w,
                );
            } else {
                push(
                    format!("M {px:.1} {:.1} L {px:.1} {mid:.1}", pr.bottom()),
                    color_of(layout.metas[parent].branch),
                    bus_w,
                );
                let xs: Vec<f32> = kids.iter().map(|&k| layout.nodes[k].center.x).collect();
                let r = (10.0 * zoom).min((xs[xs.len() - 1] - xs[0]).abs() * 0.15);
                for k in 0..xs.len() - 1 {
                    let x0 = if k == 0 { xs[0] + r } else { xs[k] };
                    let x1 = if k + 1 == xs.len() - 1 {
                        xs[k + 1] - r
                    } else {
                        xs[k + 1]
                    };
                    if x1 > x0 {
                        push(
                            format!("M {x0:.1} {mid:.1} L {x1:.1} {mid:.1}"),
                            color_of(layout.metas[kids[k]].branch),
                            bus_w,
                        );
                    }
                }
                let last = kids.len() - 1;
                for (x, dir, color) in [
                    (xs[0], 1.0, color_of(layout.metas[kids[0]].branch)),
                    (xs[last], -1.0, color_of(layout.metas[kids[last]].branch)),
                ] {
                    push(
                        format!(
                            "M {:.1} {mid:.1} Q {x:.1} {mid:.1} {x:.1} {:.1}",
                            x + dir * r,
                            mid + r
                        ),
                        color,
                        bus_w,
                    );
                }
                for (idx, &k) in kids.iter().enumerate() {
                    let kt = layout.nodes[k].center.y - layout.nodes[k].size.y / 2.0;
                    let start = if idx == 0 || idx == last {
                        mid + r
                    } else {
                        mid
                    };
                    if kt > start {
                        push(
                            format!("M {:.1} {start:.1} L {:.1} {kt:.1}", xs[idx], xs[idx]),
                            color_of(layout.metas[k].branch),
                            drop_w,
                        );
                    }
                }
            }
            continue;
        }
        let a = layout.nodes[parent].center;
        let b = layout.nodes[i].center;
        let pw = layout.nodes[parent].size.x / 2.0;
        let cw = layout.nodes[i].size.x / 2.0;
        let color = if style.skeleton.is_basic() {
            style.line.unwrap_or_else(|| {
                style
                    .theme
                    .color(n.branch, mind_palette_color(theme, n.branch))
            })
        } else if style.rainbow {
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
        // 导出与画布共用同一套骨架走线，避免 SVG 里组织结构图被画成逻辑图。
        let stroke_scale = 1.0_f32;
        let d = if style.skeleton.is_fishbone() && n.depth == 1 {
            let dir = if style.skeleton.fixed_left() {
                -1.0
            } else {
                1.0
            };
            let dy = (b.y - a.y).abs();
            let anchor = Pos2::new(b.x - dir * dy * 0.55, a.y);
            let ch = layout.nodes[i].size.y / 2.0;
            let end = Pos2::new(b.x, if b.y < a.y { b.y + ch } else { b.y - ch });
            format!(
                "M {:.1} {:.1} L {:.1} {:.1}",
                anchor.x, anchor.y, end.x, end.y
            )
        } else if style.skeleton.is_fishbone() && n.depth == 2 {
            // 二级主题挂在主刺上：从主刺上的对应高度横向连到节点。
            let dir = if style.skeleton.fixed_left() {
                -1.0
            } else {
                1.0
            };
            let spine_y = layout
                .metas
                .iter()
                .position(|m| m.parent.is_none())
                .map(|ri| layout.nodes[ri].center.y)
                .unwrap_or(a.y);
            let dy = (a.y - spine_y).abs();
            let anchor_x = a.x - dir * dy * 0.55;
            let denom = a.y - spine_y;
            let t = if denom.abs() > 0.01 {
                ((b.y - spine_y) / denom).clamp(0.0, 1.0)
            } else {
                0.5
            };
            let bone_x = anchor_x + (a.x - anchor_x) * t;
            format!(
                "M {:.1} {:.1} L {:.1} {:.1}",
                bone_x,
                b.y,
                b.x - dir * cw,
                b.y
            )
        } else if style.skeleton.vertical() {
            let ph = layout.nodes[parent].size.y / 2.0;
            let ch = layout.nodes[i].size.y / 2.0;
            let up = style.skeleton.upward();
            let (start, end) = if up {
                (Pos2::new(a.x, a.y - ph), Pos2::new(b.x, b.y + ch))
            } else {
                (Pos2::new(a.x, a.y + ph), Pos2::new(b.x, b.y - ch))
            };
            if matches!(
                style.skeleton,
                MindSkeleton::OrgRound | MindSkeleton::OrgGroup
            ) {
                let mid = (start.y + end.y) / 2.0;
                let dir = (end.x - start.x).signum();
                let r = (12.0 * zoom).min((end.x - start.x).abs() * 0.4);
                format!(
                    "M {:.1} {:.1} L {:.1} {:.1} Q {:.1} {:.1} {:.1} {:.1} L {:.1} {:.1} Q {:.1} {:.1} {:.1} {:.1} L {:.1} {:.1}",
                    start.x,
                    start.y,
                    start.x,
                    mid - r,
                    start.x,
                    mid,
                    start.x + dir * r,
                    mid,
                    end.x - dir * r,
                    mid,
                    end.x,
                    mid,
                    end.x,
                    mid + r,
                    end.x,
                    end.y
                )
            } else if matches!(
                style.skeleton,
                MindSkeleton::TimelineDown | MindSkeleton::TimelineUp
            ) {
                format!(
                    "M {:.1} {:.1} L {:.1} {:.1}",
                    start.x, start.y, end.x, end.y
                )
            } else if matches!(
                style.skeleton,
                MindSkeleton::TreeDown | MindSkeleton::TreeUp | MindSkeleton::TreeTableDown
            ) {
                let mid = (start.y + end.y) / 2.0;
                format!(
                    "M {:.1} {:.1} L {:.1} {:.1} L {:.1} {:.1} L {:.1} {:.1}",
                    start.x, start.y, start.x, mid, end.x, mid, end.x, end.y
                )
            } else {
                let mid = (start.y + end.y) / 2.0;
                format!(
                    "M {:.1} {:.1} L {:.1} {:.1} L {:.1} {:.1} L {:.1} {:.1}",
                    start.x, start.y, start.x, mid, end.x, mid, end.x, end.y
                )
            }
        } else if style.skeleton.is_timeline() {
            // 时间轴：轴线直连，一级主题的子树上下折出，更深层用横向折线。
            if n.depth == 1 {
                format!("M {:.1} {:.1} L {:.1} {:.1}", a.x + pw, a.y, b.x - cw, b.y)
            } else if n.depth == 2 {
                let ph = layout.nodes[parent].size.y / 2.0;
                let sy = if b.y > a.y { a.y + ph } else { a.y - ph };
                format!(
                    "M {:.1} {:.1} L {:.1} {:.1} L {:.1} {:.1}",
                    a.x,
                    sy,
                    a.x,
                    b.y,
                    b.x - cw,
                    b.y
                )
            } else {
                let sx = a.x + pw;
                let ex = b.x - cw;
                let mid = (sx + ex) / 2.0;
                format!(
                    "M {sx:.1} {:.1} L {mid:.1} {:.1} L {mid:.1} {:.1} L {ex:.1} {:.1}",
                    a.y, a.y, b.y, b.y
                )
            }
        } else if matches!(
            style.skeleton,
            MindSkeleton::Radial | MindSkeleton::Network | MindSkeleton::Star
        ) {
            format!("M {:.1} {:.1} L {:.1} {:.1}", a.x, a.y, b.x, b.y)
        } else {
            let (sx, ex) = if n.side >= 0 {
                (a.x + pw, b.x - cw)
            } else {
                (a.x - pw, b.x + cw)
            };
            let straight = matches!(
                style.skeleton,
                MindSkeleton::LogicLine | MindSkeleton::TreeFan
            );
            if straight {
                format!("M {:.1} {:.1} L {:.1} {:.1}", sx, a.y, ex, b.y)
            } else {
                let orth = matches!(
                    style.skeleton,
                    MindSkeleton::TreeRight
                        | MindSkeleton::TreeLeft
                        | MindSkeleton::TreeBoth
                        | MindSkeleton::TreeTableRight
                        | MindSkeleton::BracketRight
                        | MindSkeleton::BracketLeft
                        | MindSkeleton::FishboneRight
                        | MindSkeleton::FishboneLeft
                );
                if orth {
                    let mid = (sx + ex) / 2.0;
                    format!(
                        "M {:.1} {:.1} L {:.1} {:.1} L {:.1} {:.1} L {:.1} {:.1}",
                        sx, a.y, mid, a.y, mid, b.y, ex, b.y
                    )
                } else {
                    let pts = connector_points(
                        style.connector,
                        Pos2::new(sx, a.y),
                        Pos2::new(ex, b.y),
                        zoom,
                    );
                    let mut d = format!("M {:.1} {:.1}", pts[0].x, pts[0].y);
                    for q in &pts[1..] {
                        d.push_str(&format!(" L {:.1} {:.1}", q.x, q.y));
                    }
                    d
                }
            }
        };
        out.push_str(&format!(
            "<path d=\"{d}\" fill=\"none\" stroke=\"{}\" stroke-width=\"{:.1}\" stroke-linecap=\"round\" stroke-linejoin=\"round\"/>",
            css(color),
            if n.depth <= 1 {
                style.line_width * 1.35
            } else {
                style.line_width
            }
            .max(0.6)
                * zoom
                * stroke_scale,
        ));
    }
}
