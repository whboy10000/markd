use super::*;

impl ArchitectureCanvas {
    pub(crate) fn resize_handle_positions(rect: Rect) -> [(ResizeHandle, Pos2); 8] {
        let left = rect.left();
        let right = rect.right();
        let top = rect.top();
        let bottom = rect.bottom();
        let cx = rect.center().x;
        let cy = rect.center().y;
        [
            (ResizeHandle::NorthWest, pos2(left, top)),
            (ResizeHandle::North, pos2(cx, top)),
            (ResizeHandle::NorthEast, pos2(right, top)),
            (ResizeHandle::East, pos2(right, cy)),
            (ResizeHandle::SouthEast, pos2(right, bottom)),
            (ResizeHandle::South, pos2(cx, bottom)),
            (ResizeHandle::SouthWest, pos2(left, bottom)),
            (ResizeHandle::West, pos2(left, cy)),
        ]
    }

    pub(crate) fn hit_resize_handle(
        &self,
        graph: &ArchitectureGraph,
        min: Pos2,
        pointer: Pos2,
        radius: f32,
    ) -> Option<(NodeId, ResizeHandle)> {
        for id in self.selected_nodes.iter().copied().chain(self.selected) {
            let node = graph.node(id)?;
            if !node.is_code_block {
                continue;
            }
            let screen = Rect::from_min_size(
                self.world_to_screen(min, node.pos),
                node.size * self.zoom,
            )
            .expand(4.0);
            for (handle, pos) in Self::resize_handle_positions(screen) {
                if (pos - pointer).length() <= radius {
                    return Some((id, handle));
                }
            }
        }
        None
    }

    pub(crate) fn warp_point(kind: crate::TextWarp, rect: Rect, pad: f32, t: f32) -> Pos2 {
        let left = rect.left() + pad;
        let right = rect.right() - pad;
        let top = rect.top() + pad;
        let bottom = rect.bottom() - pad;
        let cx = rect.center().x;
        let cy = rect.center().y;
        let w = right - left;
        let h = bottom - top;
        let t = t.clamp(0.0, 1.0);
        let lerp = |a: f32, b: f32, t: f32| a + (b - a) * t;
        match kind {
            crate::TextWarp::None | crate::TextWarp::Line => pos2(lerp(left, right, t), cy),
            crate::TextWarp::ArchUp => pos2(
                lerp(left, right, t),
                cy - (std::f32::consts::PI * t).sin() * h * 0.45,
            ),
            crate::TextWarp::ArchDown => pos2(
                lerp(left, right, t),
                cy + (std::f32::consts::PI * t).sin() * h * 0.45,
            ),
            crate::TextWarp::TentUp => pos2(
                lerp(left, right, t),
                cy - (1.0 - (2.0 * t - 1.0).abs()) * h * 0.45,
            ),
            crate::TextWarp::ArcUp => pos2(
                lerp(left, right, t),
                cy - (std::f32::consts::PI * t).sin() * h * 0.22,
            ),
            crate::TextWarp::ArcDown => pos2(
                lerp(left, right, t),
                cy + (std::f32::consts::PI * t).sin() * h * 0.22,
            ),
            crate::TextWarp::Wave => pos2(
                lerp(left, right, t),
                cy + (4.0 * std::f32::consts::PI * t).sin() * h * 0.20,
            ),
            crate::TextWarp::CircleCw
            | crate::TextWarp::CircleCcw
            | crate::TextWarp::CircleTopCw
            | crate::TextWarp::CircleTopCcw => {
                let r = w.min(h) * 0.42;
                let angle = match kind {
                    crate::TextWarp::CircleCw => {
                        -std::f32::consts::FRAC_PI_2 + std::f32::consts::TAU * t
                    }
                    crate::TextWarp::CircleCcw => {
                        -std::f32::consts::FRAC_PI_2 - std::f32::consts::TAU * t
                    }
                    crate::TextWarp::CircleTopCw => {
                        std::f32::consts::FRAC_PI_2 - std::f32::consts::TAU * t
                    }
                    crate::TextWarp::CircleTopCcw => {
                        std::f32::consts::FRAC_PI_2 + std::f32::consts::TAU * t
                    }
                    _ => unreachable!(),
                };
                pos2(cx + r * angle.cos(), cy + r * angle.sin())
            }
            crate::TextWarp::QuarterUpRight => {
                pos2(lerp(left, right, t), bottom - t.powf(0.72) * h)
            }
            crate::TextWarp::QuarterUpLeft => pos2(lerp(right, left, t), bottom - t.powf(0.72) * h),
            crate::TextWarp::QuarterDownRight => pos2(lerp(left, right, t), top + t.powf(0.72) * h),
            crate::TextWarp::QuarterDownLeft => pos2(lerp(right, left, t), top + t.powf(0.72) * h),
        }
    }

    pub(crate) fn draw_warped_text(
        painter: &egui::Painter,
        rect: Rect,
        node: &crate::ArchNode,
        style: &ArchitectureStyle,
        zoom: f32,
        warp: crate::TextWarp,
    ) {
        let font_size = node
            .style
            .font_size
            .unwrap_or(style.font_size)
            .max(8.0)
            .min(72.0)
            * zoom.clamp(0.4, 2.4);
        let color = node.style.text_color.unwrap_or(style.text);
        let highlight = node.style.highlight;
        let letter_spacing = node.style.letter_spacing.unwrap_or(0.0) * zoom;
        let font_id = if node.style.font_family.as_deref() == Some("等宽字体") {
            FontId::monospace(font_size)
        } else {
            FontId::proportional(font_size)
        };
        let pad = style.node_padding * zoom;
        let text = decorated_text(node);
        let chars: Vec<char> = text.chars().filter(|c| !c.is_control()).collect();
        if chars.is_empty() {
            return;
        }
        for (i, ch) in chars.iter().enumerate() {
            let t = (i as f32 + 0.5) / chars.len() as f32;
            let point = Self::warp_point(warp, rect, pad, t);
            let ahead = Self::warp_point(warp, rect, pad, (t + 0.01).min(1.0));
            let behind = Self::warp_point(warp, rect, pad, (t - 0.01).max(0.0));
            let angle = (ahead.y - behind.y).atan2(ahead.x - behind.x);
            let galley = layout_text(
                painter,
                ch.to_string(),
                font_id.clone(),
                color,
                f32::INFINITY,
                letter_spacing,
            );
            let half = galley.size() * 0.5;
            let cos = angle.cos();
            let sin = angle.sin();
            let offset = vec2(half.x * cos - half.y * sin, half.x * sin + half.y * cos);
            let text_pos = pos2(point.x - offset.x, point.y - offset.y);
            if let Some(highlight) = highlight {
                painter.rect_filled(
                    Rect::from_min_size(text_pos, galley.size() + vec2(2.0, 2.0)),
                    2.0,
                    highlight,
                );
            }
            let mut text_shape = egui::epaint::TextShape::new(text_pos, galley, color);
            text_shape.angle = angle;
            painter.add(Shape::Text(text_shape));
        }
    }

    pub(crate) fn draw_code_text(
        painter: &egui::Painter,
        rect: Rect,
        node: &crate::ArchNode,
        style: &ArchitectureStyle,
        zoom: f32,
    ) {
        let font_size = node
            .style
            .font_size
            .unwrap_or(13.0)
            .clamp(8.0, 24.0)
            * zoom.clamp(0.5, 2.0);
        let color = node.style.text_color.unwrap_or(style.text);
        let font = FontId::monospace(font_size);
        let padding = 6.0 * zoom;
        let gutter = if node.code_show_line_numbers {
            28.0 * zoom
        } else {
            padding
        };
        let text_left = rect.left() + gutter;
        let wrap = if node.code_word_wrap {
            (rect.right() - text_left - padding).max(20.0)
        } else {
            f32::INFINITY
        };
        let mut y = rect.top() + padding;
        for (index, line) in node.text.lines().enumerate() {
            if node.code_show_line_numbers {
                painter.text(
                    pos2(rect.left() + padding, y),
                    Align2::LEFT_TOP,
                    (index + 1).to_string(),
                    FontId::monospace(font_size * 0.85),
                    color.gamma_multiply(0.5),
                );
            }
            let galley = layout_text(painter, line.to_string(), font.clone(), color, wrap, 0.0);
            painter.galley(pos2(text_left, y), galley.clone(), color);
            y += galley.size().y.max(font_size * 1.4);
            if y > rect.bottom() - padding {
                break;
            }
        }
    }

    pub(crate) fn draw_node_text(
        painter: &egui::Painter,
        rect: Rect,
        node: &crate::ArchNode,
        style: &ArchitectureStyle,
        zoom: f32,
    ) {
        use crate::{TextAlignH, TextAlignV, TextDirection, TextWarp};

        if node.is_code_block {
            Self::draw_code_text(painter, rect, node, style, zoom);
            return;
        }

        if let Some(warp) = node.style.text_warp
            && warp != TextWarp::None
        {
            Self::draw_warped_text(painter, rect, node, style, zoom, warp);
            return;
        }

        let font_size = node
            .style
            .font_size
            .unwrap_or(style.font_size)
            .max(8.0)
            .min(72.0)
            * zoom.clamp(0.4, 2.4);
        let color = node.style.text_color.unwrap_or(style.text);
        let highlight = node.style.highlight;
        let letter_spacing = node.style.letter_spacing.unwrap_or(0.0) * zoom;
        // egui 0.37 内置只有 proportional / monospace 两族；免费商用字体名先做语义分组，
        // 后续加载真实字体时这里直接换成 FontFamily::Name 即可。
        let font_for = |size: f32| match node.style.font_family.as_deref() {
            Some("等宽字体") | Some("思源等宽") => FontId::monospace(size),
            Some("衬线字体") | Some("思源宋体") | Some("霞鹜文楷") => {
                FontId::proportional(size)
            }
            _ => FontId::proportional(size),
        };
        let direction = node
            .style
            .text_direction
            .unwrap_or(TextDirection::Horizontal);
        let h_align = node.style.h_align.unwrap_or(TextAlignH::Center);
        let v_align = node.style.v_align.unwrap_or(TextAlignV::Center);
        let line_height = node.style.line_height.unwrap_or(1.25).clamp(0.8, 3.0);
        let strikethrough = node.style.strikethrough.unwrap_or(false);
        let superscript = node.style.superscript.unwrap_or(false);
        let subscript = node.style.subscript.unwrap_or(false);

        let text = decorated_text(node);
        let raw_lines: Vec<String> = match direction {
            TextDirection::Horizontal => text.lines().map(str::to_string).collect(),
            TextDirection::VerticalLtr => text.chars().map(|c| c.to_string()).collect(),
            TextDirection::VerticalRtl => text.chars().rev().map(|c| c.to_string()).collect(),
        };
        let wrap = if direction == TextDirection::Horizontal {
            (rect.width() - style.node_padding * 2.0 * zoom).max(24.0)
        } else {
            f32::INFINITY
        };
        let script_scale = if superscript || subscript { 0.72 } else { 1.0 };
        let mut galleys = Vec::new();
        for line in raw_lines {
            galleys.push(layout_text(
                painter,
                line,
                font_for(font_size * script_scale),
                color,
                wrap,
                letter_spacing,
            ));
        }
        if galleys.is_empty() {
            return;
        }

        let extra = font_size * (line_height - 1.0);
        let total_h: f32 = galleys.iter().map(|g| g.rect.height()).sum::<f32>()
            + extra * (galleys.len().saturating_sub(1) as f32);
        let pad = style.node_padding * zoom;
        let mut y = match v_align {
            TextAlignV::Top => rect.top() + pad,
            TextAlignV::Center => rect.center().y - total_h * 0.5,
            TextAlignV::Bottom => rect.bottom() - pad - total_h,
        };
        let bold = node.style.bold.unwrap_or(false);
        let italic = node.style.italic.unwrap_or(false);
        let underline = node.style.underline.unwrap_or(false);
        let underline_stroke = Stroke::new(1.0, color);
        for galley in galleys {
            let x = match h_align {
                TextAlignH::Left => rect.left() + pad,
                TextAlignH::Center => rect.center().x - galley.rect.width() * 0.5,
                TextAlignH::Right => rect.right() - pad - galley.rect.width(),
            };
            let draw_x = x + if italic { 1.0 } else { 0.0 };
            if let Some(highlight) = highlight {
                painter.rect_filled(
                    Rect::from_min_size(
                        pos2(draw_x - 2.0, y - 1.0),
                        galley.size() + vec2(4.0, 2.0),
                    ),
                    2.0,
                    highlight,
                );
            }
            let draw_y = if superscript {
                y - font_size * 0.28
            } else if subscript {
                y + font_size * 0.20
            } else {
                y
            };
            if bold {
                painter.galley(pos2(draw_x + 0.6, draw_y), galley.clone(), color);
            }
            painter.galley(pos2(draw_x, draw_y), galley.clone(), color);
            if underline {
                let bottom = draw_y + galley.rect.height() - 1.0;
                painter.line_segment(
                    [
                        pos2(draw_x, bottom),
                        pos2(draw_x + galley.rect.width(), bottom),
                    ],
                    underline_stroke,
                );
            }
            if strikethrough {
                let middle = draw_y + galley.rect.height() * 0.52;
                painter.line_segment(
                    [
                        pos2(draw_x, middle),
                        pos2(draw_x + galley.rect.width(), middle),
                    ],
                    underline_stroke,
                );
            }
            y += galley.rect.height() + extra;
        }
    }

    pub(crate) fn draw_nodes(
        painter: &egui::Painter,
        graph: &ArchitectureGraph,
        style: &ArchitectureStyle,
        canvas: &Self,
        editing_id: Option<crate::NodeId>,
        show_anchors: bool,
        mut bpmn_atlas: Option<&mut markd_ui_icons::bpmn::BpmnAtlas>,
    ) {
        let min = rect_min(canvas);
        let mut nodes: Vec<_> = graph.nodes().collect();
        nodes.sort_by_key(|(_, node)| node.style.z_order.unwrap_or(0));
        for (id, node) in nodes {
            if graph.is_node_hidden(id) {
                continue;
            }
            let top_left = canvas.world_to_screen(min, node.pos);
            let rect = Rect::from_min_size(top_left, node.size * canvas.zoom);
            let code_fill = Color32::from_rgb(0xF3, 0xF5, 0xF9);
            let fill = if node.is_code_block {
                code_fill
            } else {
                node.style.fill.unwrap_or_else(|| style.fill(node.shape))
            };
            let stroke_color = node
                .style
                .stroke
                .unwrap_or_else(|| style.stroke(node.shape));
            let shadow_color = if node.is_code_block {
                Color32::TRANSPARENT
            } else {
                node.style.shadow.unwrap_or(style.shadow)
            };
            let stroke = if node.is_code_block {
                Stroke::NONE
            } else {
                Stroke::new(node.style.stroke_width.unwrap_or(2.0), stroke_color)
            };
            let scale = canvas.zoom.clamp(0.6, 1.4);
            let shadow_shift = node
                .style
                .shadow_offset
                .unwrap_or_else(|| vec2(0.0, style.shadow_offset))
                * scale;
            if let Some(glyph) = node.glyph {
                // 基本图形形状：阴影按外接矩形，轮廓走参数化绘制，文字沿用下方统一逻辑。
                let shadow_rect =
                    Rect::from_min_max(rect.min + shadow_shift, rect.max + shadow_shift);
                painter.add(Shape::rect_filled(shadow_rect, 2.0, shadow_color));
                crate::paint_glyph(&painter, rect, glyph, stroke, fill);
            } else {
            match node.shape {
                crate::NodeShape::Rect
                | crate::NodeShape::Rounded
                | crate::NodeShape::Text
                | crate::NodeShape::Note
                | crate::NodeShape::Cylinder
                | crate::NodeShape::Document
                | crate::NodeShape::Dashed
                | crate::NodeShape::Bracket
                | crate::NodeShape::Envelope
                | crate::NodeShape::DocumentMark
                | crate::NodeShape::DocumentGear
                | crate::NodeShape::Class
                | crate::NodeShape::Interface
                | crate::NodeShape::Enum
                | crate::NodeShape::Package
                | crate::NodeShape::Actor
                | crate::NodeShape::Lifeline
                | crate::NodeShape::Participant
                | crate::NodeShape::Message
                | crate::NodeShape::Lane
                | crate::NodeShape::Pool
                | crate::NodeShape::Phase
                | crate::NodeShape::Gate => {
                    let default_radius = match node.shape {
                        crate::NodeShape::Rounded | crate::NodeShape::Text => style.corner_radius,
                        _ => 2.0,
                    };
                    let radius = node.style.corner_radius.unwrap_or(default_radius) * scale;
                    let shadow_rect =
                        Rect::from_min_max(rect.min + shadow_shift, rect.max + shadow_shift);
                    painter.add(Shape::rect_filled(shadow_rect, radius, shadow_color));
                    painter.add(Shape::rect_filled(rect, radius, fill));
                    if node.shape == crate::NodeShape::Dashed {
                        Self::draw_dashed_rect(&painter, rect, stroke);
                    } else {
                        painter.add(Shape::rect_stroke(rect, radius, stroke, StrokeKind::Inside));
                    }
                    match node.shape {
                        crate::NodeShape::Note
                        | crate::NodeShape::Document
                        | crate::NodeShape::DocumentMark
                        | crate::NodeShape::DocumentGear => {
                            let fold = pos2(rect.right() - 14.0 * scale, rect.top());
                            painter.line_segment([fold, fold + vec2(0.0, 14.0 * scale)], stroke);
                            painter.line_segment([fold, fold + vec2(14.0 * scale, 0.0)], stroke);
                            if node.shape == crate::NodeShape::DocumentMark {
                                painter.circle_filled(
                                    rect.center() + vec2(0.0, 12.0 * scale),
                                    3.0 * scale,
                                    stroke_color,
                                );
                            } else if node.shape == crate::NodeShape::DocumentGear {
                                let c = rect.center() + vec2(0.0, 12.0 * scale);
                                painter.circle_stroke(c, 4.0 * scale, stroke);
                                for i in 0..8 {
                                    let a = i as f32 * std::f32::consts::TAU / 8.0;
                                    let dir = vec2(a.cos(), a.sin());
                                    painter.line_segment(
                                        [c + dir * 4.0 * scale, c + dir * 7.0 * scale],
                                        stroke,
                                    );
                                }
                            }
                        }
                        crate::NodeShape::Bracket => {
                            let inset = 10.0 * scale;
                            painter.line_segment(
                                [pos2(rect.left() + inset, rect.top()), rect.left_top()],
                                stroke,
                            );
                            painter.line_segment(
                                [rect.left_top(), pos2(rect.left() + inset, rect.bottom())],
                                stroke,
                            );
                            painter.line_segment(
                                [pos2(rect.right() - inset, rect.top()), rect.right_top()],
                                stroke,
                            );
                            painter.line_segment(
                                [rect.right_top(), pos2(rect.right() - inset, rect.bottom())],
                                stroke,
                            );
                        }
                        crate::NodeShape::Envelope => {
                            painter.line_segment([rect.left_top(), rect.center()], stroke);
                            painter.line_segment([rect.right_top(), rect.center()], stroke);
                            painter.line_segment([rect.left_bottom(), rect.center()], stroke);
                            painter.line_segment([rect.right_bottom(), rect.center()], stroke);
                        }
                        crate::NodeShape::Cylinder => {
                            let c = rect.center();
                            let r = rect.size() * 0.5;
                            let top = pos2(c.x, rect.top() + 7.0 * scale);
                            let bottom = pos2(c.x, rect.bottom() - 7.0 * scale);
                            painter.add(Shape::ellipse_stroke(top, vec2(r.x, 7.0 * scale), stroke));
                            painter.add(Shape::ellipse_stroke(
                                bottom,
                                vec2(r.x, 7.0 * scale),
                                stroke,
                            ));
                        }
                        crate::NodeShape::Class
                        | crate::NodeShape::Interface
                        | crate::NodeShape::Enum => {
                            for y in [
                                rect.top() + rect.height() / 3.0,
                                rect.top() + rect.height() * 2.0 / 3.0,
                            ] {
                                painter.line_segment(
                                    [pos2(rect.left(), y), pos2(rect.right(), y)],
                                    stroke,
                                );
                            }
                        }
                        crate::NodeShape::Package => {
                            let tab = pos2(rect.left() + 24.0 * scale, rect.top());
                            painter.line_segment([rect.left_top(), tab], stroke);
                            painter.line_segment([tab, tab + vec2(0.0, 10.0 * scale)], stroke);
                        }
                        crate::NodeShape::Actor => {
                            let c = rect.center();
                            painter.add(Shape::circle_stroke(
                                c - vec2(0.0, 14.0 * scale),
                                7.0 * scale,
                                stroke,
                            ));
                            painter.line_segment(
                                [c - vec2(0.0, 7.0 * scale), c + vec2(0.0, 14.0 * scale)],
                                stroke,
                            );
                            painter.line_segment(
                                [c + vec2(-14.0 * scale, 0.0), c + vec2(14.0 * scale, 0.0)],
                                stroke,
                            );
                            painter.line_segment(
                                [
                                    c + vec2(0.0, 14.0 * scale),
                                    c + vec2(-10.0 * scale, 26.0 * scale),
                                ],
                                stroke,
                            );
                            painter.line_segment(
                                [
                                    c + vec2(0.0, 14.0 * scale),
                                    c + vec2(10.0 * scale, 26.0 * scale),
                                ],
                                stroke,
                            );
                        }
                        crate::NodeShape::Lifeline => {
                            let c = rect.center();
                            painter.add(Shape::circle_stroke(
                                pos2(c.x, rect.top() + 10.0 * scale),
                                6.0 * scale,
                                stroke,
                            ));
                            let mut y = rect.top() + 22.0 * scale;
                            while y < rect.bottom() - 4.0 * scale {
                                painter.line_segment(
                                    [
                                        pos2(c.x, y),
                                        pos2(c.x, (y + 7.0 * scale).min(rect.bottom())),
                                    ],
                                    stroke,
                                );
                                y += 12.0 * scale;
                            }
                        }
                        crate::NodeShape::Participant => {
                            let y = rect.top() + 16.0 * scale;
                            painter.line_segment(
                                [pos2(rect.left(), y), pos2(rect.right(), y)],
                                stroke,
                            );
                        }
                        crate::NodeShape::Message => {
                            let y = rect.center().y;
                            painter.line_segment(
                                [
                                    pos2(rect.left() + 8.0 * scale, y),
                                    pos2(rect.right() - 8.0 * scale, y),
                                ],
                                stroke,
                            );
                            let tip = pos2(rect.right() - 8.0 * scale, y);
                            painter.line_segment(
                                [tip, tip + vec2(-7.0 * scale, -4.0 * scale)],
                                stroke,
                            );
                            painter
                                .line_segment([tip, tip + vec2(-7.0 * scale, 4.0 * scale)], stroke);
                        }
                        crate::NodeShape::Lane => {
                            let x = rect.left() + rect.width() * 0.32;
                            let mut y = rect.top() + 4.0 * scale;
                            while y < rect.bottom() - 4.0 * scale {
                                painter.line_segment(
                                    [pos2(x, y), pos2(x, (y + 8.0 * scale).min(rect.bottom()))],
                                    stroke,
                                );
                                y += 13.0 * scale;
                            }
                        }
                        crate::NodeShape::Pool => {
                            let x = rect.left() + 36.0 * scale;
                            painter.line_segment(
                                [pos2(x, rect.top()), pos2(x, rect.bottom())],
                                stroke,
                            );
                        }
                        crate::NodeShape::Phase => {
                            let y = rect.top() + 14.0 * scale;
                            painter.line_segment(
                                [pos2(rect.left(), y), pos2(rect.right(), y)],
                                stroke,
                            );
                            let c = rect.center();
                            painter.line_segment(
                                [pos2(c.x, y), pos2(c.x - 5.0 * scale, y + 6.0 * scale)],
                                stroke,
                            );
                            painter.line_segment(
                                [pos2(c.x, y), pos2(c.x + 5.0 * scale, y + 6.0 * scale)],
                                stroke,
                            );
                        }
                        crate::NodeShape::Gate => {
                            let c = rect.center();
                            let r = 9.0 * scale;
                            let pts = vec![
                                pos2(c.x, c.y - r),
                                pos2(c.x + r, c.y),
                                pos2(c.x, c.y + r),
                                pos2(c.x - r, c.y),
                            ];
                            painter.add(Shape::convex_polygon(pts, fill, stroke));
                        }
                        _ => {}
                    }
                }
                crate::NodeShape::Ellipse => {
                    let c = rect.center();
                    let r = rect.size() * 0.5;
                    painter.add(Shape::ellipse_filled(c + shadow_shift, r, shadow_color));
                    painter.add(Shape::ellipse_filled(c, r, fill));
                    painter.add(Shape::ellipse_stroke(c, r, stroke));
                }
                shape if shape.is_polygon() => {
                    let pts = crate::shape_polygon(shape, rect);
                    let shadow_pts = pts.iter().map(|p| *p + shadow_shift).collect();
                    if shape == crate::NodeShape::Pyramid {
                        painter.add(Shape::convex_polygon(
                            shadow_pts,
                            shadow_color,
                            Stroke::NONE,
                        ));
                        let bands = crate::pyramid_bands(rect);
                        let shades = [crate::shade(fill, 0.28), fill, crate::shade(fill, -0.14)];
                        for (band, color) in bands.iter().zip(shades) {
                            painter.add(Shape::convex_polygon(band.clone(), color, Stroke::NONE));
                        }
                        let mut outline = pts;
                        outline.push(outline[0]);
                        painter.add(Shape::line(outline, stroke));
                    } else if shape == crate::NodeShape::HexagonLock {
                        painter.add(Shape::convex_polygon(
                            shadow_pts,
                            shadow_color,
                            Stroke::NONE,
                        ));
                        painter.add(Shape::convex_polygon(pts, fill, stroke));
                        Self::draw_lock(&painter, rect.center(), scale, stroke);
                    } else if shape == crate::NodeShape::Star {
                        let outer: Vec<Pos2> = pts
                            .iter()
                            .enumerate()
                            .filter(|(i, _)| i % 2 == 0)
                            .map(|(_, p)| *p)
                            .collect();
                        painter.add(Shape::convex_polygon(
                            outer.iter().map(|p| *p + shadow_shift).collect(),
                            shadow_color,
                            Stroke::NONE,
                        ));
                        painter.add(Shape::convex_polygon(outer, fill, Stroke::NONE));
                        let mut outline = pts;
                        outline.push(outline[0]);
                        painter.add(Shape::line(outline, stroke));
                    } else {
                        painter.add(Shape::convex_polygon(
                            shadow_pts,
                            shadow_color,
                            Stroke::NONE,
                        ));
                        painter.add(Shape::convex_polygon(pts, fill, stroke));
                    }
                }
                _ => {}
            }
            }

            // BPMN 图标节点：在框内上半部画预光栅化图标，文字挤到下半部。
            // 图集纹理零解析、零栅格化，tint 用节点描边色跟随主题。
            let mut text_rect = rect;
            if let Some(name) = node.bpmn.as_deref()
                && let Some(atlas) = bpmn_atlas.as_deref_mut()
            {
                let has_text = !node.text.trim().is_empty();
                let icon_area = if has_text {
                    // 上 62% 画图标，下 38% 留给标签。
                    Rect::from_min_max(
                        rect.min,
                        pos2(rect.max.x, rect.min.y + rect.height() * 0.64),
                    )
                } else {
                    rect
                };
                let pad = 8.0 * canvas.zoom.clamp(0.6, 1.4);
                let icon_rect = icon_area.shrink(pad);
                atlas.paint_fit(painter.ctx(), &painter, icon_rect, name, stroke_color);
                if has_text {
                    text_rect = Rect::from_min_max(
                        pos2(rect.min.x, rect.min.y + rect.height() * 0.60),
                        rect.max,
                    );
                }
            }

            // 编辑中的节点只显示 TextEdit，不再画静态文字，避免双层文字。
            if editing_id != Some(id) {
                Self::draw_node_text(&painter, text_rect, node, style, canvas.zoom);
            }

            if canvas.selected == Some(id) {
                if node.is_code_block {
                    Self::draw_dashed_rect(
                        &painter,
                        rect.expand(4.0),
                        Stroke::new(1.5, style.selection),
                    );
                } else {
                    painter.rect_stroke(
                        rect.expand(4.0),
                        style.corner_radius + 3.0,
                        Stroke::new(2.0, style.selection),
                        StrokeKind::Outside,
                    );
                }
            }

            if show_anchors && !node.is_code_block {
                for side in AnchorSide::all() {
                    let w = crate::anchor_pos(node, side);
                    let p = canvas.world_to_screen(min, w);
                    let r = 4.0 * canvas.zoom.clamp(0.7, 1.3);
                    painter.circle_filled(p, r, style.anchor_fill);
                    painter.circle_stroke(p, r, Stroke::new(1.5, style.anchor_stroke));
                }
            }
            if node.is_code_block && canvas.selected == Some(id) {
                for (_, pos) in Self::resize_handle_positions(rect.expand(4.0)) {
                    let handle = Rect::from_center_size(pos, vec2(RESIZE_HANDLE_SIZE, RESIZE_HANDLE_SIZE));
                    painter.rect_filled(handle, 0.0, Color32::WHITE);
                    painter.rect_stroke(
                        handle,
                        0.0,
                        Stroke::new(1.5, style.selection),
                        StrokeKind::Inside,
                    );
                }
            }
        }
    }

}
