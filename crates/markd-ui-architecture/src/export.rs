//! 架构图导出：SVG（可内嵌源码）、PNG，以及 Mermaid flowchart 互转。
//!
//! SVG 由数据模型直接生成，不依赖 egui 的屏幕坐标，所以文档块里也能复用。

use crate::{
    ArchitectureGraph, ArchitectureStyle, ArrowEnd, EdgeRoute, FrameKind, NodeShape, edge_route,
    glyph_polygon, route_midpoint, shade, shape_polygon,
    ShapeGlyph as NodeShapeGlyph,
};
use egui::Color32;
use std::collections::HashMap;

impl ArchitectureGraph {
    /// 生成自包含 SVG；`embed_source` 为 true 时把当前围栏源码写进 metadata。
    pub fn to_svg(&self, style: &ArchitectureStyle, embed_source: bool) -> String {
        let bounds = self.bounds_or_default().expand(24.0);
        let w = bounds.width().max(320.0);
        let h = bounds.height().max(200.0);
        let map = |p: egui::Pos2| (p.x - bounds.min.x, p.y - bounds.min.y);
        let mut out = Vec::new();
        out.push(format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w:.0}\" height=\"{h:.0}\" viewBox=\"0 0 {w:.0} {h:.0}\">"
        ));
        out.push(format!(
            "<rect x=\"0\" y=\"0\" width=\"{w:.0}\" height=\"{h:.0}\" fill=\"{}\"/>",
            hex(style.background)
        ));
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
            let fill = node.style.fill.unwrap_or_else(|| style.fill(node.shape));
            let stroke = node
                .style
                .stroke
                .unwrap_or_else(|| style.stroke(node.shape));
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
                                    x + w / 2.0, y + h / 2.0, w / 2.0, h / 2.0, hex(fill), hex(stroke), sw
                                )];
                                if ring {
                                    parts.push(format!(
                                        "<ellipse cx=\"{:.1}\" cy=\"{:.1}\" rx=\"{:.1}\" ry=\"{:.1}\" fill=\"none\" stroke=\"{}\" stroke-width=\"{}\"/>",
                                        x + w / 2.0, y + h / 2.0, w * 0.33, h * 0.33, hex(stroke), sw
                                    ));
                                }
                                parts
                            }
                            NodeShapeGlyph::Rect { round } | NodeShapeGlyph::DoubleRect { round } => {
                                let r = (w.min(h) / 2.0) * (round as f32 / 100.0);
                                let mut parts = vec![format!(
                                    "<rect x=\"{:.1}\" y=\"{:.1}\" width=\"{:.1}\" height=\"{:.1}\" rx=\"{:.1}\" fill=\"{}\" stroke=\"{}\" stroke-width=\"2\"/>",
                                    x, y, w, h, r, hex(fill), hex(stroke)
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
                                        x, y, w, h, hex(fill), hex(stroke)
                                    )]
                                } else {
                                    let points = pts.iter().map(|p| format!("{:.1},{:.1}", p.x, p.y)).collect::<Vec<_>>().join(" ");
                                    vec![format!(
                                        "<polygon points=\"{points}\" fill=\"{}\" stroke=\"{}\" stroke-width=\"2\"/>",
                                        hex(fill), hex(stroke)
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
            out.push(text_svg(
                x + w / 2.0,
                y + h / 2.0 + 5.0,
                &node.text,
                node.style.font_size.unwrap_or(style.font_size),
                style.text,
            ));
        }

        if embed_source {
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

fn hex(c: Color32) -> String {
    format!("#{:02x}{:02x}{:02x}", c.r(), c.g(), c.b())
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
            "\"vAlign\":{},\"lineHeight\":{},\"letterSpacing\":{}}}"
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
            nodes.push(format!(
                concat!(
                    "{{\"id\":{},\"x\":{},\"y\":{},\"w\":{},\"h\":{},",
                    "\"shape\":{},\"glyph\":{},\"text\":{},\"style\":{}}}"
                ),
                index,
                node.pos.x,
                node.pos.y,
                node.size.x,
                node.size.y,
                json_str(node.shape.label()),
                glyph_json,
                json_str(&node.text),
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
                format!(
                    concat!(
                        "{{\"x1\":{},\"y1\":{},\"x2\":{},\"y2\":{},",
                        "\"bendY\":{},\"inset\":{}}}"
                    ),
                    arrow.start.x,
                    arrow.start.y,
                    arrow.end.x,
                    arrow.end.y,
                    bend_y,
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
                    concat!(
                        "{{\"kind\":{},\"x\":{},\"y\":{},\"w\":{},\"h\":{},\"label\":{}}}"
                    ),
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
        format!(
            concat!(
                "{{\n  \"version\": 1,\n  \"nodes\": [{}],\n  \"edges\": [{}],\n",
                "  \"arrows\": [{}],\n  \"groups\": [{}],\n  \"frames\": [{}]\n}}\n"
            ),
            nodes.join(",\n    "),
            edges.join(",\n    "),
            free_arrows.join(",\n    "),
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
