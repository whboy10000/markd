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

    /// 顶部旋转手柄的屏幕坐标（与 draw_rotate_handle 的绘制位置一致：top-32）。
    pub(crate) fn rotate_handle_pos(rect: Rect) -> Pos2 {
        let r = rect.expand(4.0);
        pos2(r.center().x, r.top() - 32.0)
    }

    /// 命中主选中节点的旋转手柄。
    pub(crate) fn hit_rotate_handle(
        &self,
        graph: &ArchitectureGraph,
        pointer: Pos2,
    ) -> Option<NodeId> {
        let id = self.selected?;
        let node = graph.node(id)?;
        // 锁定旋转后不再响应旋转手柄。
        if node.style.lock_flags.unwrap_or(0) & crate::LOCK_ROTATION != 0 {
            return None;
        }
        let min = rect_min(self);
        let rect = Rect::from_min_size(self.world_to_screen(min, node.pos), node.size * self.zoom);
        let hp = Self::rotate_handle_pos(rect);
        let hp = crate::rotate_point_by(hp, node.style.rotation, rect.center());
        if (hp - pointer).length() <= 11.0 {
            Some(id)
        } else {
            None
        }
    }

    /// 四边中点外侧的圆形连接点屏幕坐标（与方形手柄错开 CONNECTOR_OFFSET）。
    pub(crate) fn connector_positions(rect: Rect) -> [(AnchorSide, Pos2); 4] {
        let c = rect.center();
        [
            (
                AnchorSide::Right,
                pos2(rect.right() + CONNECTOR_OFFSET, c.y),
            ),
            (
                AnchorSide::Bottom,
                pos2(c.x, rect.bottom() + CONNECTOR_OFFSET),
            ),
            (AnchorSide::Left, pos2(rect.left() - CONNECTOR_OFFSET, c.y)),
            (AnchorSide::Top, pos2(c.x, rect.top() - CONNECTOR_OFFSET)),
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
            // 所有选中节点都可缩放（选中框四角/四边中点的方形手柄）。
            let screen =
                Rect::from_min_size(self.world_to_screen(min, node.pos), node.size * self.zoom)
                    .expand(4.0);
            let rot = node.style.rotation;
            let center = screen.center();
            for (handle, pos) in Self::resize_handle_positions(screen) {
                // 手柄绘制时随节点整体旋转，命中坐标也要同样旋转。
                let pos = crate::rotate_point_by(pos, rot, center);
                if (pos - pointer).length() <= radius {
                    return Some((id, handle));
                }
            }
        }
        None
    }

    /// 命中选中框外侧的圆形连接点，返回节点与该连接点代表的锚边。
    /// 只在当前单选节点上查找（选中框也只画主选中节点）。
    pub(crate) fn hit_connector(
        &self,
        graph: &ArchitectureGraph,
        min: Pos2,
        pointer: Pos2,
        radius: f32,
    ) -> Option<(NodeId, AnchorSide)> {
        let id = self.selected?;
        let node = graph.node(id)?;
        // 纯文本节点不提供连接点：点它只会选中文字，不会拉出连线。
        if node.shape == crate::NodeShape::Text {
            return None;
        }
        let screen =
            Rect::from_min_size(self.world_to_screen(min, node.pos), node.size * self.zoom)
                .expand(4.0);
        let rot = node.style.rotation;
        let center = screen.center();
        for (side, pos) in Self::connector_positions(screen) {
            let pos = crate::rotate_point_by(pos, rot, center);
            if (pos - pointer).length() <= radius {
                return Some((id, side));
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
        let font_id = FontId::new(
            font_size,
            arch_font_family(node.style.font_family.as_deref()),
        );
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
        let font_size =
            node.style.font_size.unwrap_or(13.0).clamp(8.0, 24.0) * zoom.clamp(0.5, 2.0);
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

    /// 表格节点：画内部网格线与逐格文字（外框由节点绘制流程负责）。
    /// 网格线用浅灰细线；单元格文字居中，字号随节点样式与缩放。
    /// 图片节点：把 data URI 解码成纹理（按 URI 缓存），画图片 + 底部可编辑文字。
    /// 用 egui 的 ctx.data 做全局缓存，避免每帧重复解码 Base64/WebP。
    pub(crate) fn draw_image(
        painter: &egui::Painter,
        rect: Rect,
        node: &crate::ArchNode,
        image: &crate::ArchImage,
        style: &ArchitectureStyle,
        zoom: f32,
    ) {
        const CACHE_ID: &str = "markd_architecture_image_textures";
        let ctx = painter.ctx();

        let caption_h = if node.text.trim().is_empty() {
            0.0
        } else {
            26.0 * zoom
        };
        let img_rect = Rect::from_min_max(rect.min, pos2(rect.right(), rect.bottom() - caption_h));

        // 纹理缓存：key 用网络 URL。必须先只读查、再在闭包外加载+load_texture、
        // 最后才写回——在 data_mut 闭包里调 load_texture 会重入 ctx 锁导致死锁。
        let uri = image.url.clone();
        let cache_id = egui::Id::unique(CACHE_ID);
        let cached = ctx.data(|d| {
            d.get_temp::<HashMap<String, egui::TextureHandle>>(cache_id)
                .and_then(|m| m.get(&uri).cloned())
        });
        let tex = if let Some(h) = cached {
            Some(h)
        } else {
            let decoded = if uri.starts_with("data:image/") {
                crate::decode_image_uri(&uri)
            } else {
                markd_core_media::image_host::fetch_remote_image(&uri)
            };
            match decoded {
                Some(color) => {
                    let handle = ctx.load_texture(
                        format!("arch_img_{:x}", {
                            use std::hash::{Hash, Hasher};
                            let mut hasher = std::collections::hash_map::DefaultHasher::new();
                            uri.hash(&mut hasher);
                            hasher.finish()
                        }),
                        color,
                        egui::TextureOptions::LINEAR,
                    );
                    ctx.data_mut(|d| {
                        let map = d
                            .get_temp_mut_or_default::<HashMap<String, egui::TextureHandle>>(
                                cache_id,
                            );
                        map.insert(uri, handle.clone());
                    });
                    Some(handle)
                }
                None => None,
            }
        };

        if let Some(tex) = tex {
            let uv = egui::Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
            painter.image(tex.id(), img_rect, uv, egui::Color32::WHITE);
        } else {
            // 解码失败：画占位提示。
            painter.rect_filled(img_rect, 4.0, Color32::from_gray(230));
            painter.text(
                img_rect.center(),
                egui::Align2::CENTER_CENTER,
                "图片解码失败",
                FontId::proportional(13.0),
                Color32::from_gray(120),
            );
        }

        // 底部文字：复用 node.text，双击可编辑。
        if caption_h > 0.0 {
            let text = node.text.trim();
            let color = node.style.text_color.unwrap_or(style.text);
            let font = FontId::new(
                node.style.font_size.unwrap_or(style.font_size).max(8.0) * zoom,
                arch_font_family(node.style.font_family.as_deref()),
            );
            let galley = painter.layout(text.to_string(), font, color, img_rect.width());
            let pos = pos2(
                rect.center().x - galley.size().x * 0.5,
                rect.bottom() - caption_h + 2.0,
            );
            painter.galley(pos, galley, color);
        }
    }

    pub(crate) fn draw_table(
        painter: &egui::Painter,
        rect: Rect,
        node: &crate::ArchNode,
        table: &crate::ArchTable,
        style: &ArchitectureStyle,
        zoom: f32,
    ) {
        if table.rows == 0 || table.cols == 0 {
            return;
        }
        let cw = rect.width() / table.cols as f32;
        let ch = rect.height() / table.rows as f32;
        let grid = Color32::from_gray(170).gamma_multiply(0.9);
        let stroke = egui::Stroke::new(1.0, grid);

        // 内部竖线（不含最左/最右外框）。
        for col in 1..table.cols {
            let x = rect.left() + cw * col as f32;
            painter.line_segment([pos2(x, rect.top()), pos2(x, rect.bottom())], stroke);
        }
        // 内部横线（不含最上/最下外框）。
        for row in 1..table.rows {
            let y = rect.top() + ch * row as f32;
            painter.line_segment([pos2(rect.left(), y), pos2(rect.right(), y)], stroke);
        }

        let font_size = node
            .style
            .font_size
            .unwrap_or(style.font_size)
            .max(8.0)
            .min(72.0)
            * zoom.clamp(0.4, 2.4);
        let color = node.style.text_color.unwrap_or(style.text);
        for row in 0..table.rows {
            for col in 0..table.cols {
                let text = table.cell(row, col);
                if text.trim().is_empty() {
                    continue;
                }
                let cell = Rect::from_min_size(
                    pos2(rect.left() + cw * col as f32, rect.top() + ch * row as f32),
                    vec2(cw, ch),
                );
                let font = arch_font_family(node.style.font_family.as_deref());
                let galley = layout_text(
                    painter,
                    text.to_string(),
                    FontId::new(font_size, font),
                    color,
                    (cw - 8.0).max(8.0),
                    0.0,
                );
                let text_pos = cell.center() - galley.size() * 0.5;
                painter.galley(text_pos, galley, color);
            }
        }
    }

    pub(crate) fn draw_map(
        painter: &egui::Painter,
        rect: Rect,
        map: &crate::ArchMap,
        style: &ArchitectureStyle,
        zoom: f32,
    ) {
        for shape in crate::map_shapes(&map.map_id, rect, style, zoom) {
            shape.paint(painter);
        }
    }

    pub(crate) fn draw_chart(
        painter: &egui::Painter,
        rect: Rect,
        chart: &crate::ArchChart,
        style: &ArchitectureStyle,
        zoom: f32,
    ) {
        for shape in crate::chart_shapes(chart, rect, style, zoom) {
            shape.paint(painter);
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

        if let Some(source) = node.formula_source() {
            crate::formula::draw_formula(painter, rect, source, node, style, zoom);
            return;
        }

        if let Some(table) = &node.table {
            Self::draw_table(painter, rect, node, table, style, zoom);
            return;
        }

        if let Some(image) = &node.image {
            Self::draw_image(painter, rect, node, image, style, zoom);
            return;
        }

        if let Some(map) = &node.map {
            Self::draw_map(painter, rect, map, style, zoom);
            return;
        }

        if let Some(chart) = &node.chart {
            Self::draw_chart(painter, rect, chart, style, zoom);
            return;
        }

        if node.style.vector_text == Some(true) {
            super::vector_text::draw_vector_text(painter, rect, node, style, zoom);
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
        let is_link = node.link.is_some();
        let color = node
            .style
            .text_color
            .unwrap_or(if is_link { style.link } else { style.text });
        let highlight = node.style.highlight;
        let letter_spacing = node.style.letter_spacing.unwrap_or(0.0) * zoom;
        // 字体名 → 真实 egui 族：已注册族选中即换字体；默认/普惠体走 Proportional
        // 的完整兜底链（普惠体没装自动退回系统字体）。见 canvas/font.rs。
        let font_for =
            |size: f32| FontId::new(size, arch_font_family(node.style.font_family.as_deref()));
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
        // 自动换行：关闭时不限制行宽（`layout_text` 得到 INFINITY 即单行不折行）。
        // 代码块走自己的 code_word_wrap 分支，这里只处理普通节点。
        let wrap = if direction == TextDirection::Horizontal && node.text_wrap {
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
        let underline = node.style.underline.unwrap_or(is_link);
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

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn draw_nodes(
        painter: &egui::Painter,
        graph: &ArchitectureGraph,
        style: &ArchitectureStyle,
        canvas: &Self,
        editing_id: Option<crate::NodeId>,
        hovered_id: Option<crate::NodeId>,
        hover_pos: Option<Pos2>,
        show_anchors: bool,
        mut bpmn_atlas: Option<&mut markd_ui_icons::bpmn::BpmnAtlas>,
        mut dataviz_cache: Option<&mut markd_ui_icons::dataviz::DataVizCache>,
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
            // 旋转：记录本节点内容绘制的 shape 起点，画完内容后整体旋转；
            // 选中框/手柄在这之后画，不跟着转。
            let shape_start = crate::shape_count(painter.ctx(), painter.layer_id());
            let node_rotation = node.style.rotation.unwrap_or(0.0);
            let node_center_screen = rect.center();
            let code_fill = Color32::from_rgb(0xF3, 0xF5, 0xF9);
            let fill = if node.is_code_block {
                code_fill
            } else {
                // 默认节点无背景色：只有带显式 fill 的预设节点（UML/ER/BPMN 等）才上色；
                // 图表节点自带随主题变化的卡片底色。
                node.style.fill.unwrap_or_else(|| {
                    if node.chart.is_some() {
                        crate::chart_surface(style)
                    } else {
                        Color32::TRANSPARENT
                    }
                })
            };
            let stroke_color = node
                .style
                .stroke
                // 默认节点用深色线条框（跟随主题文字色，暗色主题下自动变浅）。
                .unwrap_or(style.text);
            let shadow_color =
                if node.is_code_block || (node.style.fill.is_none() && node.chart.is_none()) {
                    // 代码块与默认无色节点都不画阴影，保持「只有线条框」的干净外观。
                    Color32::TRANSPARENT
                } else {
                    node.style.shadow.unwrap_or(style.shadow)
                };
            let stroke = if node.is_code_block {
                Stroke::NONE
            } else {
                Stroke::new(
                    node.style
                        .stroke_width
                        .unwrap_or(crate::DEFAULT_NODE_STROKE_WIDTH),
                    stroke_color,
                )
            };
            let scale = canvas.zoom.clamp(0.6, 1.4);
            let shadow_shift = node
                .style
                .shadow_offset
                .unwrap_or_else(|| vec2(0.0, style.shadow_offset))
                * scale;
            if node.map.is_some() {
                // 地图节点：不画卡片底色/外框/阴影，只画地图轮廓。
            } else if let Some(glyph) = node.glyph {
                // 基本图形形状：阴影按外接矩形，轮廓走参数化绘制，文字沿用下方统一逻辑。
                let shadow_rect =
                    Rect::from_min_max(rect.min + shadow_shift, rect.max + shadow_shift);
                painter.add(Shape::rect_filled(shadow_rect, 2.0, shadow_color));
                crate::paint_glyph(&painter, rect, glyph, stroke, fill);
            } else {
                match node.shape {
                    // 纯文本节点：不画背景/边框/阴影，只留下方统一绘制的文字。
                    crate::NodeShape::Text => {}
                    crate::NodeShape::Rect
                    | crate::NodeShape::Rounded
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
                            crate::NodeShape::Rounded => style.corner_radius,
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
                            painter.add(Shape::rect_stroke(
                                rect,
                                radius,
                                stroke,
                                StrokeKind::Inside,
                            ));
                        }
                        match node.shape {
                            crate::NodeShape::Note
                            | crate::NodeShape::Document
                            | crate::NodeShape::DocumentMark
                            | crate::NodeShape::DocumentGear => {
                                let fold = pos2(rect.right() - 14.0 * scale, rect.top());
                                painter
                                    .line_segment([fold, fold + vec2(0.0, 14.0 * scale)], stroke);
                                painter
                                    .line_segment([fold, fold + vec2(14.0 * scale, 0.0)], stroke);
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
                                painter.add(Shape::ellipse_stroke(
                                    top,
                                    vec2(r.x, 7.0 * scale),
                                    stroke,
                                ));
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
                                painter.line_segment(
                                    [tip, tip + vec2(-7.0 * scale, 4.0 * scale)],
                                    stroke,
                                );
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
                            let shades =
                                [crate::shade(fill, 0.28), fill, crate::shade(fill, -0.14)];
                            for (band, color) in bands.iter().zip(shades) {
                                painter.add(Shape::convex_polygon(
                                    band.clone(),
                                    color,
                                    Stroke::NONE,
                                ));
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

            // 数据可视化图表节点：多色 SVG（自带标题），铺满节点框绘制。
            let mut dataviz_no_text = false;
            if let Some(name) = node.dataviz.as_deref()
                && let Some(cache) = dataviz_cache.as_deref_mut()
            {
                let pad = 4.0 * canvas.zoom.clamp(0.6, 1.4);
                cache.paint_fit(painter.ctx(), &painter, rect.shrink(pad), name);
                // 图表自带标题：用户文字压到底部一小条；没写文字就完全跳过。
                if !node.text.trim().is_empty() {
                    text_rect = Rect::from_min_max(
                        pos2(rect.min.x, rect.bottom() - rect.height() * 0.22),
                        rect.max,
                    );
                } else {
                    dataviz_no_text = true;
                }
            }

            // 编辑中的节点只显示 TextEdit，不再画静态文字，避免双层文字；
            // 表格/图片例外：编辑单元格或底部文字时，表格/图片本身仍要画。
            let is_table_or_image = node.table.is_some()
                || node.image.is_some()
                || node.chart.is_some()
                || node.map.is_some();
            if (editing_id != Some(id) || is_table_or_image) && !dataviz_no_text {
                Self::draw_node_text(&painter, text_rect, node, style, canvas.zoom);
            }

            // 镜像：节点内容绘制完成、选中框之前，按水平/垂直翻转标记镜像已画出的内容。
            // 文字在 flip_shape 里原样保留，保持可读；选中框/手柄不跟着镜像。
            let node_flip_h = node.style.flip_h.unwrap_or(false);
            let node_flip_v = node.style.flip_v.unwrap_or(false);
            if node_flip_h || node_flip_v {
                let content_end = crate::shape_count(painter.ctx(), painter.layer_id());
                crate::flip_shape_range(
                    painter.ctx(),
                    painter.layer_id(),
                    shape_start,
                    content_end,
                    node_center_screen,
                    node_flip_h,
                    node_flip_v,
                );
            }

            // 双击编辑态：只画直角虚线框（不画手柄/连接点/旋转），框内是 TextEdit 光标。
            // 单击选中态：虚线框 + 8 方形手柄 + 顶部旋转手柄 + 四边外侧圆形连接点。
            // 旧的圆角实线蓝框（用户说的「蓝色圈圈」）已去掉，统一成标准图形编辑器样式。
            // 所有选中节点都画虚线选中框（多选可见），但手柄/旋转/连接点只画在主选中节点上，
            // 避免多选时每节点都冒出手柄互相干扰。
            let is_selected = canvas.selected_nodes.contains(&id) || canvas.selected == Some(id);
            let is_primary = canvas.selected == Some(id);
            let is_editing = editing_id == Some(id);
            if is_selected || is_editing {
                let sel = rect.expand(4.0);
                let line = Stroke::new(1.2, style.selection);
                Self::draw_selection_dashes(&painter, sel, line);
                if is_primary && is_selected && !is_editing {
                    // 四角 + 四边中点的方形手柄；命中逻辑对所有节点本就生效，这里只补绘制。
                    for (_, pos) in Self::resize_handle_positions(sel) {
                        let handle = Rect::from_center_size(
                            pos,
                            vec2(RESIZE_HANDLE_SIZE, RESIZE_HANDLE_SIZE),
                        );
                        painter.rect_filled(handle, 0.0, Color32::WHITE);
                        painter.rect_stroke(handle, 0.0, line, StrokeKind::Inside);
                    }
                    // 顶部旋转手柄：短竖线 + 圆圈 + 圆内旋转箭头（锁定旋转时隐藏）。
                    if node.style.lock_flags.unwrap_or(0) & crate::LOCK_ROTATION == 0 {
                        Self::draw_rotate_handle(&painter, pos2(sel.center().x, sel.top()), line);
                    }
                    // 四边中点外侧的圆形连接点：点击拖动即可拉出箭头连线。
                    // 纯文本节点不提供连接点（用户要求"无需连接点按钮"）。
                    if node.shape != crate::NodeShape::Text {
                        for (_, pos) in Self::connector_positions(sel) {
                            let hit_pos =
                                crate::rotate_point_by(pos, Some(node_rotation), sel.center());
                            let hovered = hover_pos
                                .map(|hp| (hp - hit_pos).length() <= CONNECTOR_HIT_RADIUS)
                                .unwrap_or(false);
                            if hovered {
                                painter.circle_filled(pos, CONNECTOR_RADIUS, style.selection);
                            } else {
                                painter.circle_filled(pos, CONNECTOR_RADIUS, Color32::WHITE);
                                painter.circle_stroke(pos, CONNECTOR_RADIUS, line);
                            }
                        }
                    }
                }
            }

            // 把本节点画出的内容（描边/文字/glyph/图标）+ 选中框（虚线/方手柄/旋转手柄/连接点）
            // 一起绕中心旋转，让手柄跟着节点转（用户要求「别只节点转」）。
            // egui 0.37 无旋转变换，用 rotate_shape_range 就地旋转这一段 shape。
            // hover 锚点圆点在下方之后画，其位置已由 anchor_pos 正旋转过，不能再转一次。
            // 命中侧 hit_* 函数对各自手柄坐标做同样的 rotate_point，保持口径一致。
            if node_rotation.abs() > 1e-6 {
                let shape_end = crate::shape_count(painter.ctx(), painter.layer_id());
                crate::rotate_shape_range(
                    painter.ctx(),
                    painter.layer_id(),
                    shape_start,
                    shape_end,
                    node_rotation,
                    node_center_screen,
                );
            }

            // 评论徽标：节点右上角外侧的小气泡，提示该节点附带评论。
            let has_comment = node
                .comment
                .as_deref()
                .is_some_and(|c| !c.trim().is_empty());
            if has_comment {
                let badge_scale = canvas.zoom.clamp(0.7, 1.35);
                let r = 8.5 * badge_scale;
                let center = pos2(rect.right() + r * 0.15, rect.top() - r * 0.8);
                let badge_stroke = style.line;
                painter.circle_filled(center, r, Color32::WHITE);
                painter.circle_stroke(center, r, Stroke::new(1.3 * badge_scale, badge_stroke));
                // 气泡里的三个小点，和插入评论的 message-3-line 语义一致。
                for dx in [-2.6_f32, 0.0, 2.6] {
                    painter.circle_filled(
                        center + vec2(dx * badge_scale, 0.0),
                        1.15 * badge_scale,
                        badge_stroke,
                    );
                }
            }

            // 注释徽标：节点右上角外侧的圆角方块 + 手绘铅笔，提示该节点附带注释。
            if node
                .annotation
                .as_ref()
                .is_some_and(|a| !a.text.trim().is_empty())
            {
                let badge_scale = canvas.zoom.clamp(0.7, 1.35);
                let r = 8.5 * badge_scale;
                let x_shift = if has_comment { -r * 2.3 } else { 0.0 };
                let center = pos2(rect.right() + r * 0.15 + x_shift, rect.top() - r * 0.8);
                let badge_stroke = style.line;
                let badge = Rect::from_center_size(center, vec2(r * 2.0, r * 2.0));
                painter.rect_filled(badge, 3.5 * badge_scale, Color32::WHITE);
                painter.rect_stroke(
                    badge,
                    3.5 * badge_scale,
                    Stroke::new(1.2 * badge_scale, badge_stroke),
                    StrokeKind::Inside,
                );
                // 铅笔：斜向笔杆 + 笔尖 + 底部横线。
                let p = |dx: f32, dy: f32| center + vec2(dx * badge_scale, dy * badge_scale);
                painter.line_segment(
                    [p(-3.4, 2.2), p(2.6, -3.8)],
                    Stroke::new(1.8 * badge_scale, badge_stroke),
                );
                painter.line_segment(
                    [p(-4.0, 3.2), p(-3.4, 2.2)],
                    Stroke::new(1.2 * badge_scale, badge_stroke),
                );
                painter.line_segment(
                    [p(-3.8, 4.4), p(4.2, 4.4)],
                    Stroke::new(1.2 * badge_scale, badge_stroke),
                );
            }

            // 锚点圆点：只在鼠标悬停该节点时显示（提示连线入口）；
            // 鼠标离开即消失，选中/编辑态让位给方形手柄与外侧连接点。
            if show_anchors
                && !node.is_code_block
                && node.shape != crate::NodeShape::Text
                && hovered_id == Some(id)
                && !is_selected
                && !is_editing
            {
                for side in AnchorSide::all() {
                    let w = crate::anchor_pos(node, side);
                    let p = canvas.world_to_screen(min, w);
                    let r = 4.0 * canvas.zoom.clamp(0.7, 1.3);
                    // 指针停在这个锚点上：实心蓝色。半径与 hit_anchor 的命中口径(9px)一致，
                    // 保证「看着变实心」和「真的能拖出线」是同一个范围。
                    let hovered = hover_pos
                        .map(|hp| (hp - p).length() <= 9.0)
                        .unwrap_or(false);
                    if hovered {
                        painter.circle_filled(p, r, style.anchor_stroke);
                    } else {
                        painter.circle_filled(p, r, style.anchor_fill);
                        painter.circle_stroke(p, r, Stroke::new(1.5, style.anchor_stroke));
                    }
                }
            }
        }
    }

    /// 选中框：细密虚线（短划 4 / 间隔 3），对齐目标图的点划观感。
    /// 内置的 `draw_dashed_rect` 划长 9 / 间隔 6 太稀，故这里单独画。
    fn draw_selection_dashes(painter: &egui::Painter, rect: Rect, stroke: Stroke) {
        let (dash, gap) = (4.0, 3.0);
        let edge = |a: Pos2, b: Pos2| {
            let len = (b - a).length();
            let dir = (b - a) / len.max(1e-6);
            let mut at = 0.0;
            while at < len {
                let end = (at + dash).min(len);
                painter.line_segment([a + dir * at, a + dir * end], stroke);
                at += dash + gap;
            }
        };
        edge(rect.left_top(), rect.right_top());
        edge(rect.right_top(), rect.right_bottom());
        edge(rect.right_bottom(), rect.left_bottom());
        edge(rect.left_bottom(), rect.left_top());
    }

    /// 选中框顶部的旋转手柄：悬浮的 ↻ 圆弧箭头（无连接线、无外圈），
    /// 位于顶边中点正上方，用线段绘制、不依赖字体字形。
    fn draw_rotate_handle(painter: &egui::Painter, top_center: Pos2, stroke: Stroke) {
        // 顶部从下往上依次是：方形手柄(y=0) → 圆形连接点(y=-14) → 旋转手柄(y=-32)。
        let center = pos2(top_center.x, top_center.y - 32.0);
        let r = 4.5;
        let a0 = -0.5_f32;
        let a1 = std::f32::consts::TAU * 0.80 + a0;
        let steps = 14;
        let pt = |a: f32| pos2(center.x + r * a.cos(), center.y + r * a.sin());
        for i in 0..steps {
            let t0 = a0 + (a1 - a0) * i as f32 / steps as f32;
            let t1 = a0 + (a1 - a0) * (i + 1) as f32 / steps as f32;
            painter.line_segment([pt(t0), pt(t1)], stroke);
        }
        // 箭头头：在弧末端沿切线 forward，两翼向后张开。
        let tip = pt(a1);
        let tangent = vec2(-a1.sin(), a1.cos());
        let radial = vec2(a1.cos(), a1.sin());
        let back = tip - tangent * 3.0;
        painter.line_segment([tip, back + radial * 1.8], stroke);
        painter.line_segment([tip, back - radial * 1.8], stroke);
    }
}
