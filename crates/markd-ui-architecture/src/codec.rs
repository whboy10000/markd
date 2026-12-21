//! 架构图围栏正文的编解码。
//!
//! 格式刻意保持「一行一条指令」，方便 diff / 手工改：
//!   @node n0 <x> <y> <w> <h> <shape> <text...>
//!   @edge n0 n1 <style> <arrow> <label...>
//!   @waypoint n0 n1 <x> <y>
//!
//! 文档里存顺序 id（n0/n1），不存 SlotMap 原始 key；反序列化时按行顺序重新插入节点，
//! 再把 n0/n1 映射回新的 NodeId。这样删除节点后旧 key 不会复用到别的节点上。

use crate::{
    AnnotationList, ArchAnnotation, ArchFreeArrow, ArchitectureGraph, ArrowEnd, EdgeStyle,
    FrameKind, JumpLogic, JumpStyle, ListStyle, NodeId, NodeShape, NodeStyleOverride, TextAlignH,
    TextAlignV, TextDirection, TextWarp,
};
use egui::{Color32, Rect, Vec2, pos2};
use std::collections::BTreeMap;

impl NodeShape {
    fn as_token(self) -> &'static str {
        match self {
            Self::Rounded => "rounded",
            Self::Rect => "rect",
            Self::Diamond => "diamond",
            Self::Ellipse => "ellipse",
            Self::Triangle => "triangle",
            Self::RightTriangle => "right_triangle",
            Self::Pentagon => "pentagon",
            Self::Hexagon => "hexagon",
            Self::Octagon => "octagon",
            Self::Star => "star",
            Self::Cloud => "cloud",
            Self::Cylinder => "cylinder",
            Self::Note => "note",
            Self::Text => "text",
            Self::Pyramid => "pyramid",
            Self::Document => "document",
            Self::Dashed => "dashed",
            Self::Bracket => "bracket",
            Self::Envelope => "envelope",
            Self::DocumentMark => "document_mark",
            Self::DocumentGear => "document_gear",
            Self::HexagonLock => "hexagon_lock",
            Self::Class => "class",
            Self::Interface => "interface",
            Self::Enum => "enum",
            Self::Package => "package",
            Self::Actor => "actor",
            Self::Lifeline => "lifeline",
            Self::Participant => "participant",
            Self::Message => "message",
            Self::Lane => "lane",
            Self::Pool => "pool",
            Self::Phase => "phase",
            Self::Gate => "gate",
        }
    }

    fn from_token(token: &str) -> Option<Self> {
        match token.trim().to_ascii_lowercase().as_str() {
            "rounded" => Some(Self::Rounded),
            "rect" | "rectangle" => Some(Self::Rect),
            "diamond" => Some(Self::Diamond),
            "ellipse" | "circle" => Some(Self::Ellipse),
            "triangle" => Some(Self::Triangle),
            "right_triangle" | "right-triangle" => Some(Self::RightTriangle),
            "pentagon" => Some(Self::Pentagon),
            "hexagon" => Some(Self::Hexagon),
            "octagon" => Some(Self::Octagon),
            "star" => Some(Self::Star),
            "cloud" => Some(Self::Cloud),
            "cylinder" => Some(Self::Cylinder),
            "note" => Some(Self::Note),
            "text" => Some(Self::Text),
            "pyramid" => Some(Self::Pyramid),
            "document" => Some(Self::Document),
            "dashed" => Some(Self::Dashed),
            "bracket" => Some(Self::Bracket),
            "envelope" => Some(Self::Envelope),
            "document_mark" | "document-mark" => Some(Self::DocumentMark),
            "document_gear" | "document-gear" => Some(Self::DocumentGear),
            "hexagon_lock" | "hexagon-lock" => Some(Self::HexagonLock),
            "class" => Some(Self::Class),
            "interface" => Some(Self::Interface),
            "enum" => Some(Self::Enum),
            "package" => Some(Self::Package),
            "actor" => Some(Self::Actor),
            "lifeline" => Some(Self::Lifeline),
            "participant" => Some(Self::Participant),
            "message" => Some(Self::Message),
            "lane" => Some(Self::Lane),
            "pool" => Some(Self::Pool),
            "phase" => Some(Self::Phase),
            "gate" => Some(Self::Gate),
            _ => None,
        }
    }
}

fn escape_formula_text(source: &str) -> String {
    let mut out = String::with_capacity(source.len() + 4);
    for ch in source.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => {}
            _ => out.push(ch),
        }
    }
    out
}

fn unescape_formula_text(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut chars = raw.chars();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            match chars.next() {
                Some('\\') => out.push('\\'),
                Some('n') => out.push('\n'),
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                }
                None => out.push('\\'),
            }
        } else {
            out.push(ch);
        }
    }
    out
}

impl ArchitectureGraph {
    /// 序列化成 ```architecture 围栏正文。
    pub fn to_source(&self) -> String {
        let mut lines = Vec::new();
        if let Some(theme) = self.theme_id() {
            lines.push(format!("@theme {theme}"));
        }
        if self.jump_logic() != JumpLogic::default() {
            lines.push(format!("@jump_logic {}", self.jump_logic().token()));
        }
        if self.jump_style() != JumpStyle::default() {
            lines.push(format!("@jump_style {}", self.jump_style().token()));
        }
        let mut ids: BTreeMap<NodeId, String> = BTreeMap::new();
        for (i, (id, node)) in self.nodes().enumerate() {
            let local = format!("n{i}");
            ids.insert(id, local.clone());
            lines.push(format!(
                "@node {} {} {} {} {} {} {}",
                local,
                fmt_f32(node.pos.x),
                fmt_f32(node.pos.y),
                fmt_f32(node.size.x),
                fmt_f32(node.size.y),
                node.shape.as_token(),
                if node.is_code_block {
                    "代码块"
                } else if node.text.trim().is_empty() {
                    "节点"
                } else {
                    node.text.trim()
                }
            ));
            if node.is_code_block {
                lines.push(format!(
                    "@code {local} {} {} {} {}",
                    node.code_language.replace(' ', "_"),
                    if node.code_show_line_numbers {
                        "on"
                    } else {
                        "off"
                    },
                    if node.code_word_wrap { "on" } else { "off" },
                    node.text.replace('\n', "\\n")
                ));
            }
            if let Some(table) = &node.table {
                lines.push(format!("@table {local} {} {}", table.rows, table.cols));
                for (i, text) in table.cells.iter().enumerate() {
                    if !text.is_empty() {
                        // @cell {local} {row} {col} {text}：仅非空格写行，文本含空格用 splitn 保留。
                        lines.push(format!(
                            "@cell {local} {} {} {}",
                            i / table.cols,
                            i % table.cols,
                            text.replace('\n', "\\n")
                        ));
                    }
                }
            }
            if let Some(image) = &node.image {
                // 图床 URL 是一整行，splitn 保留全部内容。
                lines.push(format!("@image {local} {}", image.url));
            }
            if let Some(link) = &node.link {
                // 链接地址是一整行，splitn 保留全部内容。
                lines.push(format!("@link {local} {link}"));
            }
            if let Some(formula) = &node.formula {
                lines.push(format!("@formula {local} {}", escape_formula_text(formula)));
            }
            if let Some(map) = &node.map {
                lines.push(format!("@map {local} {}", map.map_id));
            }
            if let Some(comment) = &node.comment {
                lines.push(format!(
                    "@comment {local} {}",
                    comment.replace('\\', "\\\\").replace('\n', "\\n")
                ));
            }
            if let Some(annotation) = &node.annotation {
                let font = annotation
                    .font_family
                    .as_deref()
                    .map(|f| f.replace(' ', "_"))
                    .unwrap_or_else(|| "-".to_string());
                let size = annotation
                    .font_size
                    .map(fmt_f32)
                    .unwrap_or_else(|| "-".to_string());
                let flags = (annotation.bold as u8)
                    | ((annotation.italic as u8) << 1)
                    | ((annotation.underline as u8) << 2)
                    | ((annotation.strikethrough as u8) << 3);
                let color = annotation
                    .color
                    .map(color_token)
                    .unwrap_or_else(|| "-".to_string());
                let align = match annotation.align {
                    TextAlignH::Left => "left",
                    TextAlignH::Center => "center",
                    TextAlignH::Right => "right",
                };
                lines.push(format!(
                    "@annotation {local} {font} {size} {flags} {color} {align} {} {}",
                    annotation.list.token(),
                    annotation.text.replace('\\', "\\\\").replace('\n', "\\n")
                ));
            }
            if let Some(chart) = &node.chart {
                lines.push(format!("@chart {local} {}", chart.kind.token()));
                if !chart.title.is_empty() {
                    lines.push(format!(
                        "@charttitle {local} {}",
                        chart.title.replace('\\', "\\\\").replace('\n', "\\n")
                    ));
                }
                for row in chart.data.lines() {
                    if row.trim().is_empty() {
                        continue;
                    }
                    lines.push(format!(
                        "@chartrow {local} {}",
                        row.replace('\\', "\\\\").replace('\n', "\\n")
                    ));
                }
            }
            // 文本节点尺寸/换行策略：与默认值不同的才写，保持老文档兼容。
            if !node.is_code_block && (!node.text_auto_size || !node.text_wrap) {
                lines.push(format!(
                    "@textopts {local} {} {}",
                    if node.text_auto_size { "fit" } else { "fixed" },
                    if node.text_wrap { "on" } else { "off" },
                ));
            }
            if let Some(glyph) = node.glyph {
                lines.push(format!("@glyph {local} {}", glyph.as_token()));
            }
            if let Some(bpmn) = &node.bpmn {
                lines.push(format!("@bpmn {local} {bpmn}"));
            }
            if let Some(dataviz) = &node.dataviz {
                lines.push(format!("@dataviz {local} {dataviz}"));
            }
            if let Some(rot) = node.style.rotation {
                lines.push(format!("@rotate {local} {}", fmt_f32(rot)));
            }
            if !node.style.is_empty() {
                lines.push(format!(
                    "@style {local} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {}",
                    color_token_opt(node.style.fill),
                    color_token_opt(node.style.stroke),
                    f32_token_opt(node.style.corner_radius),
                    color_token_opt(node.style.shadow),
                    f32_token_opt(node.style.font_size),
                    string_token_opt(node.style.font_family.as_deref()),
                    color_token_opt(node.style.text_color),
                    color_token_opt(node.style.highlight),
                    bool_token_opt(node.style.bold),
                    bool_token_opt(node.style.italic),
                    bool_token_opt(node.style.underline),
                    bool_token_opt(node.style.strikethrough),
                    bool_token_opt(node.style.superscript),
                    bool_token_opt(node.style.subscript),
                    warp_token_opt(node.style.text_warp),
                    list_token_opt(node.style.list_style),
                    direction_token_opt(node.style.text_direction),
                    h_align_token_opt(node.style.h_align),
                    v_align_token_opt(node.style.v_align),
                    f32_token_opt(node.style.line_height),
                    f32_token_opt(node.style.letter_spacing),
                    bool_token_opt(node.style.flip_h),
                    bool_token_opt(node.style.flip_v),
                    bool_token_opt(node.style.vector_text),
                ));
            }
        }
        for (i, (_, frame)) in self.frames().enumerate() {
            let r = frame.rect;
            let label = if frame.label.trim().is_empty() {
                "-"
            } else {
                frame.label.trim()
            };
            lines.push(format!(
                "@frame f{i} {} {} {} {} {} {label}",
                frame.kind.token(),
                fmt_f32(r.min.x),
                fmt_f32(r.min.y),
                fmt_f32(r.width()),
                fmt_f32(r.height()),
            ));
        }
        for (arrow_index, arrow) in self.free_arrows().iter().enumerate() {
            lines.push(format!(
                "@arrow {} {} {} {} {} {} {}",
                fmt_f32(arrow.start.x),
                fmt_f32(arrow.start.y),
                fmt_f32(arrow.end.x),
                fmt_f32(arrow.end.y),
                arrow.bend_y.map(fmt_f32).unwrap_or_else(|| "-".to_string()),
                fmt_f32(arrow.inset),
                arrow.bend_x.map(fmt_f32).unwrap_or_else(|| "-".to_string()),
            ));
            if !arrow.text.is_empty() {
                lines.push(format!("@arrowtext {arrow_index} {}", arrow.text));
            }
        }
        for (curve_index, curve) in self.curves().iter().enumerate() {
            lines.push(format!(
                "@curve {} {} {} {} {} {} {} {}",
                fmt_f32(curve.p0.x),
                fmt_f32(curve.p0.y),
                fmt_f32(curve.p1.x),
                fmt_f32(curve.p1.y),
                fmt_f32(curve.p2.x),
                fmt_f32(curve.p2.y),
                fmt_f32(curve.p3.x),
                fmt_f32(curve.p3.y),
            ));
            if !curve.text.is_empty() {
                lines.push(format!("@curvetext {curve_index} {}", curve.text));
            }
        }
        for (i, line) in self.lines().iter().enumerate() {
            lines.push(format!(
                "@line {} {} {} {}",
                fmt_f32(line.start.x),
                fmt_f32(line.start.y),
                fmt_f32(line.end.x),
                fmt_f32(line.end.y),
            ));
            if !line.text.is_empty() {
                lines.push(format!("@linetext {i} {}", line.text));
            }
        }
        for (i, bezier) in self.beziers().iter().enumerate() {
            lines.push(format!(
                "@bezier {} {} {} {} {} {} {} {}",
                fmt_f32(bezier.p0.x),
                fmt_f32(bezier.p0.y),
                fmt_f32(bezier.p1.x),
                fmt_f32(bezier.p1.y),
                fmt_f32(bezier.p2.x),
                fmt_f32(bezier.p2.y),
                fmt_f32(bezier.p3.x),
                fmt_f32(bezier.p3.y),
            ));
            if !bezier.text.is_empty() {
                lines.push(format!("@beziertext {i} {}", bezier.text));
            }
        }
        for (sketch_index, sketch) in self.sketches().iter().enumerate() {
            if sketch.points.len() < 2 {
                continue;
            }
            let pts: Vec<String> = sketch
                .points
                .iter()
                .flat_map(|p| [fmt_f32(p.x), fmt_f32(p.y)])
                .collect();
            lines.push(format!("@sketch {}", pts.join(" ")));
            if !sketch.text.is_empty() {
                lines.push(format!("@sketchtext {sketch_index} {}", sketch.text));
            }
        }
        for edge in self.edges() {
            if let (Some(a), Some(b)) = (ids.get(&edge.from), ids.get(&edge.to)) {
                let label = if edge.label.trim().is_empty() {
                    "-"
                } else {
                    edge.label.trim()
                };
                lines.push(format!(
                    "@edge {a} {b} {} {} {label}",
                    edge.style.token(),
                    edge.arrow.token()
                ));
                for p in &edge.waypoints {
                    lines.push(format!(
                        "@waypoint {a} {b} {} {}",
                        fmt_f32(p.x),
                        fmt_f32(p.y)
                    ));
                }
                if !edge.avoid_obstacles {
                    lines.push(format!("@avoid {a} {b} off"));
                }
            }
        }
        for (i, (_, group)) in self.groups().enumerate() {
            let members: Vec<&str> = group
                .members
                .iter()
                .filter_map(|id| ids.get(id).map(String::as_str))
                .collect();
            if members.is_empty() {
                continue;
            }
            let label = if group.label.trim().is_empty() {
                "-"
            } else {
                group.label.trim()
            };
            lines.push(format!(
                "@group g{i} {} {} {label}",
                if group.collapsed { "collapse" } else { "open" },
                members.join(",")
            ));
        }
        lines.join("\n")
    }

    /// 从围栏正文还原图。未知指令、坏行都跳过，不因为一段手改坏掉整篇文档。
    pub fn from_source(source: &str) -> Self {
        let mut graph = Self::new();
        let mut ids: BTreeMap<String, NodeId> = BTreeMap::new();
        let mut edge_lines: Vec<(&str, &str, EdgeStyle, ArrowEnd, String)> = Vec::new();
        let mut waypoint_lines: Vec<(&str, &str, Vec2)> = Vec::new();
        let mut avoid_off_lines: Vec<(&str, &str)> = Vec::new();
        let mut frame_lines: Vec<(&str, FrameKind, Vec2, Vec2, String)> = Vec::new();
        let mut group_lines: Vec<(&str, bool, Vec<&str>, String)> = Vec::new();
        let mut style_lines: Vec<(&str, NodeStyleOverride)> = Vec::new();
        let mut code_lines: Vec<(&str, String, bool, bool, String)> = Vec::new();
        let mut table_lines: Vec<(&str, usize, usize)> = Vec::new();
        let mut cell_lines: Vec<(&str, usize, usize, String)> = Vec::new();
        let mut image_lines: Vec<(&str, String)> = Vec::new();
        let mut link_lines: Vec<(&str, String)> = Vec::new();
        let mut comment_lines: Vec<(&str, String)> = Vec::new();
        let mut annotation_lines: Vec<(&str, ArchAnnotation)> = Vec::new();
        let mut chart_lines: Vec<(&str, crate::ChartKind)> = Vec::new();
        let mut chart_title_lines: Vec<(&str, String)> = Vec::new();
        let mut chart_row_lines: Vec<(&str, String)> = Vec::new();
        let mut map_lines: Vec<(&str, String)> = Vec::new();
        let mut formula_lines: Vec<(&str, String)> = Vec::new();
        let mut textopts_lines: Vec<(&str, bool, bool)> = Vec::new();
        let mut glyph_lines: Vec<(&str, crate::ShapeGlyph)> = Vec::new();
        let mut bpmn_lines: Vec<(&str, &str)> = Vec::new();
        let mut dataviz_lines: Vec<(&str, &str)> = Vec::new();
        let mut rotate_lines: Vec<(&str, f32)> = Vec::new();
        let mut arrow_lines: Vec<ArchFreeArrow> = Vec::new();
        // 自由图元的文字：@xxxtext {index} {text}，独立行以支持含空格的文本。
        let mut curve_texts: Vec<(usize, String)> = Vec::new();
        let mut sketch_texts: Vec<(usize, String)> = Vec::new();
        let mut arrow_texts: Vec<(usize, String)> = Vec::new();
        let mut line_texts: Vec<(usize, String)> = Vec::new();
        let mut bezier_texts: Vec<(usize, String)> = Vec::new();

        // @curve 固定 8 个数、@sketch 点数不固定，都先单独扫一遍（主循环 splitn(8) 容不下）。
        let curve_lines: Vec<crate::ArchCurve> = source
            .lines()
            .filter(|line| line.trim_start().starts_with("@curve "))
            .filter_map(|line| {
                let nums: Vec<f32> = line.trim_start()[7..]
                    .split_whitespace()
                    .filter_map(|s| s.parse::<f32>().ok())
                    .collect();
                if nums.len() < 8 {
                    return None;
                }
                Some(crate::ArchCurve {
                    p0: egui::vec2(nums[0], nums[1]),
                    p1: egui::vec2(nums[2], nums[3]),
                    p2: egui::vec2(nums[4], nums[5]),
                    p3: egui::vec2(nums[6], nums[7]),
                    text: String::new(),
                })
            })
            .collect();
        let line_lines: Vec<crate::ArchLine> = source
            .lines()
            .filter(|line| line.trim_start().starts_with("@line "))
            .filter_map(|line| {
                let nums: Vec<f32> = line.trim_start()[6..]
                    .split_whitespace()
                    .filter_map(|s| s.parse::<f32>().ok())
                    .collect();
                if nums.len() < 4 {
                    return None;
                }
                Some(crate::ArchLine {
                    start: egui::vec2(nums[0], nums[1]),
                    end: egui::vec2(nums[2], nums[3]),
                    text: String::new(),
                })
            })
            .collect();
        let bezier_lines: Vec<crate::ArchBezier> = source
            .lines()
            .filter(|line| line.trim_start().starts_with("@bezier "))
            .filter_map(|line| {
                let nums: Vec<f32> = line.trim_start()[8..]
                    .split_whitespace()
                    .filter_map(|s| s.parse::<f32>().ok())
                    .collect();
                if nums.len() < 8 {
                    return None;
                }
                Some(crate::ArchBezier {
                    p0: egui::vec2(nums[0], nums[1]),
                    p1: egui::vec2(nums[2], nums[3]),
                    p2: egui::vec2(nums[4], nums[5]),
                    p3: egui::vec2(nums[6], nums[7]),
                    text: String::new(),
                })
            })
            .collect();
        let sketch_lines: Vec<crate::ArchSketch> = source
            .lines()
            .filter(|line| line.trim_start().starts_with("@sketch "))
            .filter_map(|line| {
                let mut nums = line.trim_start()[8..].split_whitespace();
                let mut points = Vec::new();
                while let (Some(x), Some(y)) = (nums.next(), nums.next()) {
                    if let (Ok(x), Ok(y)) = (x.parse::<f32>(), y.parse::<f32>()) {
                        points.push(egui::vec2(x, y));
                    }
                }
                (points.len() >= 2).then_some(crate::ArchSketch {
                    points,
                    text: String::new(),
                })
            })
            .collect();

        for line in source.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let mut parts = line.splitn(8, ' ');
            match parts.next() {
                Some("@theme") => {
                    if let Some(id) = parts.next()
                        && !id.is_empty()
                    {
                        graph.set_theme_id(Some(id));
                    }
                }
                Some("@jump_logic") => {
                    if let Some(logic) = parts.next().and_then(JumpLogic::from_token) {
                        graph.set_jump_logic(logic);
                    }
                }
                Some("@jump_style") => {
                    if let Some(style) = parts.next().and_then(JumpStyle::from_token) {
                        graph.set_jump_style(style);
                    }
                }
                Some("@node") => {
                    let Some(local) = parts.next() else { continue };
                    let (Some(x), Some(y), Some(w), Some(h), Some(shape), Some(text)) = (
                        parts.next().and_then(parse_f32),
                        parts.next().and_then(parse_f32),
                        parts.next().and_then(parse_f32),
                        parts.next().and_then(parse_f32),
                        parts.next().and_then(NodeShape::from_token),
                        parts.next(),
                    ) else {
                        continue;
                    };
                    // splitn(8) 的最后一个字段吃掉整段剩余文本，节点名里可以有空格。
                    let id = graph.add_node_with_size(
                        Vec2::new(x, y),
                        Vec2::new(w.max(48.0), h.max(32.0)),
                        text,
                        shape,
                    );
                    ids.insert(local.to_string(), id);
                }
                Some("@style") => {
                    let mut p = line.splitn(26, ' ');
                    p.next();
                    let Some(local) = p.next() else { continue };
                    let fill = p.next().and_then(parse_color_token);
                    let stroke = p.next().and_then(parse_color_token);
                    let corner_radius = p.next().and_then(parse_f32);
                    let shadow = p.next().and_then(parse_color_token);
                    let font_size = p.next().and_then(parse_f32);
                    let font_family = p.next().and_then(parse_string_token);
                    let text_color = p.next().and_then(parse_color_token);
                    let highlight = p.next().and_then(parse_color_token);
                    let bold = p.next().and_then(parse_bool_token);
                    let italic = p.next().and_then(parse_bool_token);
                    let underline = p.next().and_then(parse_bool_token);
                    let strikethrough = p.next().and_then(parse_bool_token);
                    let superscript = p.next().and_then(parse_bool_token);
                    let subscript = p.next().and_then(parse_bool_token);
                    let text_warp = p.next().and_then(parse_warp_token);
                    let list_style = p.next().and_then(parse_list_token);
                    let text_direction = p.next().and_then(parse_direction_token);
                    let h_align = p.next().and_then(parse_h_align_token);
                    let v_align = p.next().and_then(parse_v_align_token);
                    let line_height = p.next().and_then(parse_f32);
                    let letter_spacing = p.next().and_then(parse_f32);
                    let flip_h = p.next().and_then(parse_bool_token);
                    let flip_v = p.next().and_then(parse_bool_token);
                    let vector_text = p.next().and_then(parse_bool_token);
                    style_lines.push((
                        local,
                        NodeStyleOverride {
                            fill,
                            stroke,
                            stroke_width: None,
                            corner_radius,
                            shadow,
                            shadow_offset: None,
                            z_order: None,
                            rotation: None,
                            flip_h,
                            flip_v,
                            lock_flags: None,
                            font_size,
                            font_family,
                            text_color,
                            highlight,
                            bold,
                            italic,
                            underline,
                            strikethrough,
                            superscript,
                            subscript,
                            text_warp,
                            list_style,
                            text_direction,
                            h_align,
                            v_align,
                            line_height,
                            letter_spacing,
                            vector_text,
                        },
                    ));
                }
                Some("@curvetext") | Some("@sketchtext") | Some("@arrowtext")
                | Some("@linetext") | Some("@beziertext") => {
                    // splitn(3)：第一段指令、第二段索引、第三段整段文字（可含空格）。
                    let mut p = line.splitn(3, ' ');
                    let kind = p.next().unwrap_or("");
                    let (Some(index), Some(text)) = (p.next(), p.next()) else {
                        continue;
                    };
                    if let Ok(index) = index.parse::<usize>() {
                        let entry = (index, text.to_string());
                        match kind {
                            "@curvetext" => curve_texts.push(entry),
                            "@sketchtext" => sketch_texts.push(entry),
                            "@linetext" => line_texts.push(entry),
                            "@beziertext" => bezier_texts.push(entry),
                            _ => arrow_texts.push(entry),
                        }
                    }
                }
                Some("@code") => {
                    let mut p = line.splitn(6, ' ');
                    p.next();
                    let (Some(local), Some(language), Some(numbers), Some(wrap), Some(text)) =
                        (p.next(), p.next(), p.next(), p.next(), p.next())
                    else {
                        continue;
                    };
                    code_lines.push((
                        local,
                        language.replace('_', " "),
                        numbers == "on",
                        wrap == "on",
                        text.replace("\\n", "\n"),
                    ));
                }
                Some("@table") => {
                    let mut p = line.splitn(4, ' ');
                    p.next();
                    let (Some(local), Some(rows), Some(cols)) = (p.next(), p.next(), p.next())
                    else {
                        continue;
                    };
                    if let (Ok(rows), Ok(cols)) = (rows.parse(), cols.parse()) {
                        table_lines.push((local, rows, cols));
                    }
                }
                Some("@image") => {
                    let mut p = line.splitn(3, ' ');
                    p.next();
                    let (Some(local), Some(uri)) = (p.next(), p.next()) else {
                        continue;
                    };
                    // 接受内嵌 data URI（本地）或 http(s) 图床地址（网络），避免把任意文本当图片。
                    if uri.starts_with("data:image/")
                        || uri.starts_with("http://")
                        || uri.starts_with("https://")
                    {
                        image_lines.push((local, uri.to_string()));
                    }
                }
                Some("@link") => {
                    let mut p = line.splitn(3, ' ');
                    p.next();
                    let (Some(local), Some(url)) = (p.next(), p.next()) else {
                        continue;
                    };
                    let url = url.trim();
                    if !url.is_empty() {
                        link_lines.push((local, url.to_string()));
                    }
                }
                Some("@annotation") => {
                    let mut p = line.splitn(9, ' ');
                    p.next();
                    let Some(local) = p.next() else { continue };
                    let font = p.next().unwrap_or("-");
                    let font_family = if font == "-" {
                        None
                    } else {
                        Some(font.replace('_', " "))
                    };
                    let size = p
                        .next()
                        .and_then(|s| if s == "-" { None } else { parse_f32(s) });
                    let flags = p.next().and_then(|s| s.parse::<u8>().ok()).unwrap_or(0);
                    let color = p.next().and_then(parse_color_token);
                    let align = match p.next().unwrap_or("left") {
                        "center" => TextAlignH::Center,
                        "right" => TextAlignH::Right,
                        _ => TextAlignH::Left,
                    };
                    let list = AnnotationList::from_token(p.next().unwrap_or("none"));
                    let text = p
                        .next()
                        .unwrap_or("")
                        .replace("\\n", "\n")
                        .replace("\\\\", "\\");
                    annotation_lines.push((
                        local,
                        ArchAnnotation {
                            text,
                            font_family,
                            font_size: size,
                            bold: flags & 1 != 0,
                            italic: flags & 2 != 0,
                            underline: flags & 4 != 0,
                            strikethrough: flags & 8 != 0,
                            color,
                            align,
                            list,
                        },
                    ));
                }
                Some("@comment") => {
                    let mut p = line.splitn(3, ' ');
                    p.next();
                    let (Some(local), Some(comment)) = (p.next(), p.next()) else {
                        continue;
                    };
                    let comment = comment.replace("\\n", "\n").replace("\\\\", "\\");
                    if !comment.trim().is_empty() {
                        comment_lines.push((local, comment));
                    }
                }
                Some("@formula") => {
                    let mut p = line.splitn(3, ' ');
                    p.next();
                    let (Some(local), Some(formula)) = (p.next(), p.next()) else {
                        continue;
                    };
                    formula_lines.push((local, unescape_formula_text(formula)));
                }
                Some("@map") => {
                    let mut p = line.splitn(3, ' ');
                    p.next();
                    let (Some(local), Some(map_id)) = (p.next(), p.next()) else {
                        continue;
                    };
                    let map_id = map_id.trim();
                    if !map_id.is_empty() {
                        map_lines.push((local, map_id.to_string()));
                    }
                }
                Some("@chart") => {
                    let mut p = line.splitn(3, ' ');
                    p.next();
                    let (Some(local), Some(token)) = (p.next(), p.next()) else {
                        continue;
                    };
                    if let Some(kind) = crate::ChartKind::from_token(token.trim()) {
                        chart_lines.push((local, kind));
                    }
                }
                Some("@charttitle") => {
                    let mut p = line.splitn(3, ' ');
                    p.next();
                    let (Some(local), Some(title)) = (p.next(), p.next()) else {
                        continue;
                    };
                    chart_title_lines
                        .push((local, title.replace("\\n", "\n").replace("\\\\", "\\")));
                }
                Some("@chartrow") => {
                    let mut p = line.splitn(3, ' ');
                    p.next();
                    let (Some(local), Some(row)) = (p.next(), p.next()) else {
                        continue;
                    };
                    chart_row_lines.push((local, row.replace("\\n", "\n").replace("\\\\", "\\")));
                }
                Some("@cell") => {
                    let mut p = line.splitn(5, ' ');
                    p.next();
                    let (Some(local), Some(row), Some(col), Some(text)) =
                        (p.next(), p.next(), p.next(), p.next())
                    else {
                        continue;
                    };
                    if let (Ok(row), Ok(col)) = (row.parse(), col.parse()) {
                        cell_lines.push((local, row, col, text.replace("\\n", "\n")));
                    }
                }
                Some("@textopts") => {
                    let mut p = line.splitn(4, ' ');
                    p.next();
                    let (Some(local), Some(size_mode), Some(wrap)) = (p.next(), p.next(), p.next())
                    else {
                        continue;
                    };
                    textopts_lines.push((local, size_mode == "fit", wrap == "on"));
                }
                Some("@glyph") => {
                    let mut p = line.splitn(3, ' ');
                    p.next();
                    let (Some(local), Some(token)) = (p.next(), p.next()) else {
                        continue;
                    };
                    if let Some(glyph) = crate::ShapeGlyph::from_token(token) {
                        glyph_lines.push((local, glyph));
                    }
                }
                Some("@bpmn") => {
                    let mut p = line.splitn(3, ' ');
                    p.next();
                    if let (Some(local), Some(name)) = (p.next(), p.next()) {
                        bpmn_lines.push((local, name));
                    }
                }
                Some("@dataviz") => {
                    let mut p = line.splitn(3, ' ');
                    p.next();
                    if let (Some(local), Some(name)) = (p.next(), p.next()) {
                        dataviz_lines.push((local, name));
                    }
                }
                Some("@rotate") => {
                    let mut p = line.splitn(3, ' ');
                    p.next();
                    if let (Some(local), Some(rot)) = (p.next(), p.next().and_then(parse_f32)) {
                        rotate_lines.push((local, rot));
                    }
                }
                Some("@arrow") => {
                    let (Some(x1), Some(y1), Some(x2), Some(y2), Some(bend), Some(inset)) = (
                        parts.next().and_then(parse_f32),
                        parts.next().and_then(parse_f32),
                        parts.next().and_then(parse_f32),
                        parts.next().and_then(parse_f32),
                        parts.next(),
                        parts.next().and_then(parse_f32),
                    ) else {
                        continue;
                    };
                    // 第 7 段 bend_x 是后加的，旧文档没有就当 None（向后兼容）。
                    let bend_x = parts.next();
                    arrow_lines.push(ArchFreeArrow {
                        start: Vec2::new(x1, y1),
                        end: Vec2::new(x2, y2),
                        bend_y: if bend == "-" { None } else { parse_f32(bend) },
                        bend_x: bend_x.and_then(|b| if b == "-" { None } else { parse_f32(b) }),
                        inset,
                        text: String::new(),
                    });
                }
                Some("@edge") => {
                    // 这里必须切 6 段：最后一个字段要完整吃掉带空格的标签。
                    let mut p = line.splitn(6, ' ');
                    p.next();
                    let (Some(from), Some(to)) = (p.next(), p.next()) else {
                        continue;
                    };
                    let style = p.next().and_then(EdgeStyle::from_token).unwrap_or_default();
                    let arrow = p.next().and_then(ArrowEnd::from_token).unwrap_or_default();
                    let label = p.next().unwrap_or("-");
                    let label = if label == "-" {
                        String::new()
                    } else {
                        label.to_string()
                    };
                    edge_lines.push((from, to, style, arrow, label));
                }
                Some("@frame") => {
                    let Some(local) = parts.next() else { continue };
                    let kind = parts
                        .next()
                        .and_then(FrameKind::from_token)
                        .unwrap_or_default();
                    let (Some(x), Some(y), Some(w), Some(h)) = (
                        parts.next().and_then(parse_f32),
                        parts.next().and_then(parse_f32),
                        parts.next().and_then(parse_f32),
                        parts.next().and_then(parse_f32),
                    ) else {
                        continue;
                    };
                    let label = parts.next().unwrap_or("-");
                    let label = if label == "-" {
                        String::new()
                    } else {
                        label.to_string()
                    };
                    frame_lines.push((
                        local,
                        kind,
                        Vec2::new(x, y),
                        Vec2::new(w.max(80.0), h.max(48.0)),
                        label,
                    ));
                }
                Some("@group") => {
                    let mut p = line.splitn(6, ' ');
                    p.next();
                    let Some(local) = p.next() else { continue };
                    let collapsed = p.next() == Some("collapse");
                    let members: Vec<&str> = p
                        .next()
                        .unwrap_or("")
                        .split(',')
                        .filter(|s| !s.is_empty())
                        .collect();
                    let label = p.next().unwrap_or("-");
                    let label = if label == "-" {
                        String::new()
                    } else {
                        label.to_string()
                    };
                    group_lines.push((local, collapsed, members, label));
                }
                Some("@avoid") => {
                    let (Some(from), Some(to)) = (parts.next(), parts.next()) else {
                        continue;
                    };
                    if parts.next() == Some("off") {
                        avoid_off_lines.push((from, to));
                    }
                }
                Some("@waypoint") => {
                    let (Some(from), Some(to)) = (parts.next(), parts.next()) else {
                        continue;
                    };
                    let (Some(x), Some(y)) = (
                        parts.next().and_then(parse_f32),
                        parts.next().and_then(parse_f32),
                    ) else {
                        continue;
                    };
                    waypoint_lines.push((from, to, Vec2::new(x, y)));
                }
                _ => {}
            }
        }
        for (local, style) in style_lines {
            if let Some(id) = ids.get(local) {
                if let Some(node) = graph.node_mut(*id) {
                    node.style = style;
                }
            }
        }
        for (local, language, numbers, wrap, text) in code_lines {
            if let Some(id) = ids.get(local) {
                if let Some(node) = graph.node_mut(*id) {
                    node.is_code_block = true;
                    node.code_language = language;
                    node.code_show_line_numbers = numbers;
                    node.code_word_wrap = wrap;
                    node.text = text;
                }
            }
        }
        for (local, uri) in image_lines {
            if let Some(id) = ids.get(local)
                && let Some(node) = graph.node_mut(*id)
            {
                node.image = Some(crate::ArchImage::new(uri));
            }
        }
        for (local, annotation) in annotation_lines {
            if let Some(id) = ids.get(local)
                && let Some(node) = graph.node_mut(*id)
            {
                node.annotation = Some(annotation);
            }
        }
        for (local, comment) in comment_lines {
            if let Some(id) = ids.get(local)
                && let Some(node) = graph.node_mut(*id)
            {
                node.comment = Some(comment);
            }
        }
        for (local, url) in link_lines {
            if let Some(id) = ids.get(local)
                && let Some(node) = graph.node_mut(*id)
            {
                node.link = Some(url);
            }
        }
        for (local, formula) in formula_lines {
            if let Some(id) = ids.get(local)
                && let Some(node) = graph.node_mut(*id)
            {
                node.formula = Some(crate::clean_latex_source(&formula));
                node.text.clear();
            }
        }
        for (local, map_id) in map_lines {
            if let Some(id) = ids.get(local)
                && let Some(node) = graph.node_mut(*id)
            {
                node.map = Some(crate::ArchMap::new(map_id));
            }
        }
        for (local, kind) in chart_lines {
            if let Some(id) = ids.get(local)
                && let Some(node) = graph.node_mut(*id)
            {
                node.chart = Some(crate::ArchChart {
                    kind,
                    title: String::new(),
                    data: String::new(),
                });
            }
        }
        for (local, title) in chart_title_lines {
            if let Some(id) = ids.get(local)
                && let Some(node) = graph.node_mut(*id)
                && let Some(chart) = node.chart.as_mut()
            {
                chart.title = title;
            }
        }
        for (local, row) in chart_row_lines {
            if let Some(id) = ids.get(local)
                && let Some(node) = graph.node_mut(*id)
                && let Some(chart) = node.chart.as_mut()
            {
                if !chart.data.is_empty() {
                    chart.data.push('\n');
                }
                chart.data.push_str(&row);
            }
        }
        for (local, rows, cols) in table_lines {
            if let Some(id) = ids.get(local)
                && let Some(node) = graph.node_mut(*id)
            {
                node.table = Some(crate::ArchTable::new(rows, cols));
            }
        }
        for (local, row, col, text) in cell_lines {
            if let Some(id) = ids.get(local)
                && let Some(node) = graph.node_mut(*id)
                && let Some(table) = node.table.as_mut()
            {
                table.set_cell(row, col, text);
            }
        }
        for (local, auto_size, wrap) in textopts_lines {
            if let Some(id) = ids.get(local)
                && let Some(node) = graph.node_mut(*id)
            {
                node.text_auto_size = auto_size;
                node.text_wrap = wrap;
            }
        }
        for (local, glyph) in glyph_lines {
            if let Some(id) = ids.get(local) {
                if let Some(node) = graph.node_mut(*id) {
                    node.glyph = Some(glyph);
                }
            }
        }
        for (local, name) in bpmn_lines {
            if let Some(id) = ids.get(local) {
                if let Some(node) = graph.node_mut(*id) {
                    node.bpmn = Some(name.to_string());
                }
            }
        }
        for (local, name) in dataviz_lines {
            if let Some(id) = ids.get(local)
                && let Some(node) = graph.node_mut(*id)
            {
                node.dataviz = Some(name.to_string());
            }
        }
        for (local, rot) in rotate_lines {
            if let Some(id) = ids.get(local)
                && let Some(node) = graph.node_mut(*id)
            {
                node.style.rotation = Some(rot);
            }
        }
        for arrow in arrow_lines {
            graph.add_free_arrow(arrow);
        }
        for sketch in sketch_lines {
            graph.add_sketch(sketch);
        }
        for curve in curve_lines {
            graph.add_curve(curve);
        }
        for line in line_lines {
            graph.add_line(line);
        }
        for bezier in bezier_lines {
            graph.add_bezier(bezier);
        }
        for (index, text) in arrow_texts {
            if let Some(arrow) = graph.free_arrow_mut(index) {
                arrow.text = text;
            }
        }
        for (index, text) in sketch_texts {
            if let Some(sketch) = graph.sketch_mut(index) {
                sketch.text = text;
            }
        }
        for (index, text) in curve_texts {
            if let Some(curve) = graph.curve_mut(index) {
                curve.text = text;
            }
        }
        for (index, text) in line_texts {
            if let Some(line) = graph.line_mut(index) {
                line.text = text;
            }
        }
        for (index, text) in bezier_texts {
            if let Some(bezier) = graph.bezier_mut(index) {
                bezier.text = text;
            }
        }
        for (from, to, style, arrow, label) in edge_lines {
            if let (Some(a), Some(b)) = (ids.get(from), ids.get(to)) {
                if graph.connect(*a, *b) {
                    if let Some(edge) = graph.edge_mut(*a, *b) {
                        edge.style = style;
                        edge.arrow = arrow;
                        edge.label = label;
                    }
                }
            }
        }
        for (from, to, pos) in waypoint_lines {
            if let (Some(a), Some(b)) = (ids.get(from), ids.get(to)) {
                graph.add_waypoint(*a, *b, pos);
            }
        }
        for (from, to) in avoid_off_lines {
            if let (Some(a), Some(b)) = (ids.get(from), ids.get(to)) {
                graph.set_edge_avoid_obstacles(*a, *b, false);
            }
        }
        for (_, kind, min, size, label) in frame_lines {
            graph.add_frame(kind, Rect::from_min_size(pos2(min.x, min.y), size), label);
        }
        for (_, collapsed, members, label) in group_lines {
            let members: Vec<NodeId> = members
                .iter()
                .filter_map(|m| ids.get(*m).copied())
                .collect();
            if members.is_empty() {
                continue;
            }
            let id = graph.add_group(label, &members);
            if let Some(group) = graph.group_mut(id) {
                group.collapsed = collapsed;
            }
        }
        graph
    }

    /// 所有节点的外接矩形；文档里渲染时用它做整体缩放居中。
    pub fn bounds(&self) -> Option<Rect> {
        let mut rects: Vec<Rect> = self.nodes().map(|(_, n)| n.rect()).collect();
        rects.extend(self.frames().map(|(_, frame)| frame.rect));
        for arrow in self.free_arrows() {
            for point in arrow.points() {
                rects.push(Rect::from_center_size(
                    pos2(point.x, point.y),
                    Vec2::splat(1.0),
                ));
            }
        }
        let mut it = rects.into_iter();
        let mut out = it.next()?;
        for r in it {
            out = out.union(r);
        }
        Some(out)
    }

    /// 空图也给一个占位矩形，渲染层不用特判。
    pub fn bounds_or_default(&self) -> Rect {
        self.bounds()
            .unwrap_or_else(|| Rect::from_min_size(pos2(0.0, 0.0), Vec2::new(320.0, 180.0)))
    }
}

fn fmt_f32(v: f32) -> String {
    let s = format!("{v:.2}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

fn f32_token_opt(v: Option<f32>) -> String {
    v.map(fmt_f32).unwrap_or_else(|| "-".to_string())
}

fn color_token(c: Color32) -> String {
    format!("#{:02x}{:02x}{:02x}{:02x}", c.r(), c.g(), c.b(), c.a())
}

fn color_token_opt(v: Option<Color32>) -> String {
    v.map(color_token).unwrap_or_else(|| "-".to_string())
}

fn parse_color_token(s: &str) -> Option<Color32> {
    let hex = s.strip_prefix('#')?;
    if hex.len() != 8 {
        return None;
    }
    let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
    let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
    let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
    let a = u8::from_str_radix(&hex[6..8], 16).ok()?;
    Some(Color32::from_rgba_unmultiplied(r, g, b, a))
}

fn parse_f32(s: &str) -> Option<f32> {
    s.parse::<f32>().ok().filter(|v| v.is_finite())
}

fn string_token_opt(v: Option<&str>) -> String {
    v.filter(|s| !s.is_empty() && !s.contains(' '))
        .unwrap_or("-")
        .to_string()
}

fn parse_string_token(s: &str) -> Option<String> {
    (s != "-").then(|| s.to_string())
}

fn bool_token_opt(v: Option<bool>) -> &'static str {
    match v {
        Some(true) => "1",
        Some(false) => "0",
        None => "-",
    }
}

fn parse_bool_token(s: &str) -> Option<bool> {
    match s {
        "1" => Some(true),
        "0" => Some(false),
        _ => None,
    }
}

fn warp_token_opt(v: Option<TextWarp>) -> &'static str {
    match v {
        Some(TextWarp::None) => "none",
        Some(TextWarp::ArchUp) => "arch_up",
        Some(TextWarp::ArchDown) => "arch_down",
        Some(TextWarp::TentUp) => "tent_up",
        Some(TextWarp::Line) => "line",
        Some(TextWarp::CircleCw) => "circle_cw",
        Some(TextWarp::CircleCcw) => "circle_ccw",
        Some(TextWarp::CircleTopCw) => "circle_top_cw",
        Some(TextWarp::CircleTopCcw) => "circle_top_ccw",
        Some(TextWarp::ArcUp) => "arc_up",
        Some(TextWarp::ArcDown) => "arc_down",
        Some(TextWarp::Wave) => "wave",
        Some(TextWarp::QuarterUpRight) => "quarter_ur",
        Some(TextWarp::QuarterUpLeft) => "quarter_ul",
        Some(TextWarp::QuarterDownRight) => "quarter_dr",
        Some(TextWarp::QuarterDownLeft) => "quarter_dl",
        None => "-",
    }
}

fn parse_warp_token(s: &str) -> Option<TextWarp> {
    match s {
        "none" => Some(TextWarp::None),
        "arch_up" => Some(TextWarp::ArchUp),
        "arch_down" => Some(TextWarp::ArchDown),
        "tent_up" => Some(TextWarp::TentUp),
        "line" => Some(TextWarp::Line),
        "circle_cw" => Some(TextWarp::CircleCw),
        "circle_ccw" => Some(TextWarp::CircleCcw),
        "circle_top_cw" => Some(TextWarp::CircleTopCw),
        "circle_top_ccw" => Some(TextWarp::CircleTopCcw),
        "arc_up" => Some(TextWarp::ArcUp),
        "arc_down" => Some(TextWarp::ArcDown),
        "wave" => Some(TextWarp::Wave),
        "quarter_ur" => Some(TextWarp::QuarterUpRight),
        "quarter_ul" => Some(TextWarp::QuarterUpLeft),
        "quarter_dr" => Some(TextWarp::QuarterDownRight),
        "quarter_dl" => Some(TextWarp::QuarterDownLeft),
        _ => None,
    }
}

fn list_token_opt(v: Option<ListStyle>) -> &'static str {
    let Some(v) = v else { return "-" };
    match v {
        ListStyle::None => "0",
        ListStyle::Bullet => "1",
        ListStyle::CircleBullet => "2",
        ListStyle::SquareBullet => "3",
        ListStyle::DecimalDot => "4",
        ListStyle::DecimalParen => "5",
        ListStyle::DecimalRightParen => "6",
        ListStyle::UpperRomanDot => "7",
        ListStyle::UpperRomanParen => "8",
        ListStyle::UpperRomanRightParen => "9",
        ListStyle::LowerRomanDot => "10",
        ListStyle::LowerRomanParen => "11",
        ListStyle::LowerRomanRightParen => "12",
        ListStyle::UpperLetterDot => "13",
        ListStyle::UpperLetterParen => "14",
        ListStyle::UpperLetterRightParen => "15",
        ListStyle::LowerLetterDot => "16",
        ListStyle::LowerLetterParen => "17",
        ListStyle::LowerLetterRightParen => "18",
    }
}

fn parse_list_token(s: &str) -> Option<ListStyle> {
    let all = ListStyle::all();
    s.parse::<usize>().ok().and_then(|i| all.get(i).copied())
}

fn direction_token_opt(v: Option<TextDirection>) -> &'static str {
    match v {
        Some(TextDirection::Horizontal) => "h",
        Some(TextDirection::VerticalLtr) => "v_ltr",
        Some(TextDirection::VerticalRtl) => "v_rtl",
        None => "-",
    }
}

fn parse_direction_token(s: &str) -> Option<TextDirection> {
    match s {
        "h" => Some(TextDirection::Horizontal),
        "v_ltr" => Some(TextDirection::VerticalLtr),
        "v_rtl" => Some(TextDirection::VerticalRtl),
        _ => None,
    }
}

fn h_align_token_opt(v: Option<TextAlignH>) -> &'static str {
    match v {
        Some(TextAlignH::Left) => "l",
        Some(TextAlignH::Center) => "c",
        Some(TextAlignH::Right) => "r",
        None => "-",
    }
}

fn parse_h_align_token(s: &str) -> Option<TextAlignH> {
    match s {
        "l" => Some(TextAlignH::Left),
        "c" => Some(TextAlignH::Center),
        "r" => Some(TextAlignH::Right),
        _ => None,
    }
}

fn v_align_token_opt(v: Option<TextAlignV>) -> &'static str {
    match v {
        Some(TextAlignV::Top) => "t",
        Some(TextAlignV::Center) => "c",
        Some(TextAlignV::Bottom) => "b",
        None => "-",
    }
}

fn parse_v_align_token(s: &str) -> Option<TextAlignV> {
    match s {
        "t" => Some(TextAlignV::Top),
        "c" => Some(TextAlignV::Center),
        "b" => Some(TextAlignV::Bottom),
        _ => None,
    }
}
