use super::*;

impl ArchitectureDialog {
    pub(crate) fn draw_ribbon(
        &mut self,
        ui: &mut egui::Ui,
        style: &markd_ui_architecture::ArchitectureStyle,
        export_status: &mut Option<String>,
    ) {
        let button_count: usize = match self.ribbon_tab {
            0 => 8,
            1 => 16,
            2 => 7,
            3 => 5,
            _ => 0,
        };
        let (box_w, box_h) = if self.ribbon_tab == 1 {
            (INSERT_BOX_W, INSERT_BOX_H)
        } else {
            (RIBBON_BOX_W, RIBBON_BOX_H)
        };
        let row_width = if self.ribbon_tab == 0 {
            ui.available_width().max(900.0)
        } else {
            button_count as f32 * box_w + button_count.saturating_sub(1) as f32 * RIBBON_GAP
        };
        ui.horizontal(|ui| {
            ui.add_space((ui.available_width() - row_width).max(0.0) * 0.5);
            ui.allocate_ui_with_layout(
                egui::vec2(row_width, box_h + 4.0),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(RIBBON_GAP, RIBBON_GAP);
                    match self.ribbon_tab {
                        0 => {
                            egui::ScrollArea::horizontal()
                                .id_salt("architecture_start_ribbon")
                                .show(ui, |ui| {
                                    if let Some(action) =
                                        history_actions_box(ui, &mut self.icon_cache)
                                    {
                                        match action {
                                            QuickAction::Undo => {
                                                self.canvas.undo(&mut self.graph);
                                            }
                                            QuickAction::Redo => {
                                                self.canvas.redo(&mut self.graph);
                                            }
                                            QuickAction::Copy => {
                                                if self.canvas.copy_selection(&self.graph) {
                                                    let text =
                                                        self.canvas.selected_text(&self.graph);
                                                    markd_ui_architecture::copy_text_to_system(
                                                        ui.ctx(),
                                                        &text,
                                                    );
                                                }
                                            }
                                            QuickAction::Paste => {
                                                self.canvas.paste_at_view_center(&mut self.graph);
                                            }
                                            QuickAction::FormatPainter => {
                                                let ids: Vec<_> = self
                                                    .canvas
                                                    .selected_nodes
                                                    .iter()
                                                    .copied()
                                                    .collect();
                                                if let Some(style) = self.format_brush.take() {
                                                    if !ids.is_empty() {
                                                        self.canvas.push_history(&self.graph);
                                                        for id in ids {
                                                            if let Some(node) =
                                                                self.graph.node_mut(id)
                                                            {
                                                                node.style = style.clone();
                                                            }
                                                        }
                                                    }
                                                } else if let Some(id) = ids.first() {
                                                    self.format_brush = self
                                                        .graph
                                                        .node(*id)
                                                        .map(|node| node.style.clone());
                                                }
                                            }
                                            QuickAction::Cut => {
                                                if self.canvas.copy_selection(&self.graph) {
                                                    let text =
                                                        self.canvas.selected_text(&self.graph);
                                                    markd_ui_architecture::copy_text_to_system(
                                                        ui.ctx(),
                                                        &text,
                                                    );
                                                    self.canvas
                                                        .delete_selected_nodes(&mut self.graph);
                                                }
                                            }
                                            QuickAction::Delete => {
                                                self.canvas.delete_selected_nodes(&mut self.graph);
                                            }
                                        }
                                    }
                                    self.draw_typography_box(ui, style);

                                    let shape_tool = match self.shape_tool {
                                        1 => ShapeTool::Ellipse,
                                        2 => ShapeTool::Line,
                                        3 => ShapeTool::Bezier,
                                        _ => ShapeTool::Rect,
                                    };
                                    if let Some(action) = tools_box(
                                        ui,
                                        &mut self.icon_cache,
                                        self.auto_wrap,
                                        self.canvas.auto_avoid,
                                        self.canvas.repeat_connector,
                                        shape_tool,
                                        self.active_tool,
                                    ) {
                                        match action {
                                            ToolsAction::SetActiveTool(tool) => {
                                                self.active_tool = tool;
                                            }
                                            ToolsAction::Select | ToolsAction::LassoSelect => {
                                                self.canvas.clear_selection();
                                            }
                                            ToolsAction::SelectAll => {
                                                self.canvas.select_all(&self.graph)
                                            }
                                            ToolsAction::SelectAllEdges => {
                                                self.canvas.clear_selection();
                                                self.canvas.selected_edge =
                                                    self.graph.edges().first().cloned();
                                            }
                                            ToolsAction::SelectAllShapes => {
                                                self.canvas.clear_selection();
                                                for (id, node) in self.graph.nodes() {
                                                    if node.shape
                                                        != markd_ui_architecture::NodeShape::Text
                                                    {
                                                        self.canvas.selected_nodes.insert(id);
                                                    }
                                                }
                                                self.canvas.selected = self
                                                    .canvas
                                                    .selected_nodes
                                                    .iter()
                                                    .next()
                                                    .copied();
                                            }
                                            ToolsAction::SelectAllText => {
                                                self.canvas.clear_selection();
                                                for (id, node) in self.graph.nodes() {
                                                    if node.shape
                                                        == markd_ui_architecture::NodeShape::Text
                                                    {
                                                        self.canvas.selected_nodes.insert(id);
                                                    }
                                                }
                                                self.canvas.selected = self
                                                    .canvas
                                                    .selected_nodes
                                                    .iter()
                                                    .next()
                                                    .copied();
                                            }
                                            ToolsAction::MoreSelections => {}
                                            ToolsAction::Shape(tool) => {
                                                self.shape_tool = match tool {
                                                    ShapeTool::Rect => 0,
                                                    ShapeTool::Ellipse => 1,
                                                    ShapeTool::Line => 2,
                                                    ShapeTool::Bezier => 3,
                                                };
                                                let (text, shape, size) = match tool {
                                                    ShapeTool::Rect => (
                                                        "矩形",
                                                        markd_ui_architecture::NodeShape::Rect,
                                                        egui::vec2(140.0, 60.0),
                                                    ),
                                                    ShapeTool::Ellipse => (
                                                        "椭圆",
                                                        markd_ui_architecture::NodeShape::Ellipse,
                                                        egui::vec2(100.0, 100.0),
                                                    ),
                                                    ShapeTool::Line => (
                                                        "线条",
                                                        markd_ui_architecture::NodeShape::Rect,
                                                        egui::vec2(120.0, 8.0),
                                                    ),
                                                    ShapeTool::Bezier => (
                                                        "曲线",
                                                        markd_ui_architecture::NodeShape::Rect,
                                                        egui::vec2(140.0, 12.0),
                                                    ),
                                                };
                                                self.canvas.add_preset_node(
                                                    &mut self.graph,
                                                    text,
                                                    shape,
                                                    size,
                                                    Default::default(),
                                                    None,
                                                );
                                            }
                                            ToolsAction::RepeatShape => {
                                                let shape = match shape_tool {
                                                    ShapeTool::Ellipse => (
                                                        "椭圆",
                                                        markd_ui_architecture::NodeShape::Ellipse,
                                                        egui::vec2(100.0, 100.0),
                                                    ),
                                                    ShapeTool::Line => (
                                                        "线条",
                                                        markd_ui_architecture::NodeShape::Rect,
                                                        egui::vec2(120.0, 8.0),
                                                    ),
                                                    ShapeTool::Bezier => (
                                                        "曲线",
                                                        markd_ui_architecture::NodeShape::Rect,
                                                        egui::vec2(140.0, 12.0),
                                                    ),
                                                    ShapeTool::Rect => (
                                                        "矩形",
                                                        markd_ui_architecture::NodeShape::Rect,
                                                        egui::vec2(140.0, 60.0),
                                                    ),
                                                };
                                                self.canvas.add_preset_node(
                                                    &mut self.graph,
                                                    shape.0,
                                                    shape.1,
                                                    shape.2,
                                                    Default::default(),
                                                    None,
                                                );
                                            }
                                            ToolsAction::InsertText => {
                                                // 激活文本工具并插入纯文本节点、立即进入画布内联编辑。
                                                self.active_tool = ActiveTool::Text;
                                                let id = self.canvas.add_node_at_center(
                                                    &mut self.graph,
                                                    "",
                                                    markd_ui_architecture::NodeShape::Text,
                                                );
                                                self.canvas.start_editing(&self.graph, id);
                                            }
                                            ToolsAction::TextNoAutoSize => self.auto_wrap = false,
                                            ToolsAction::TextFitToText => {
                                                let ids: Vec<_> = self
                                                    .canvas
                                                    .selected_nodes
                                                    .iter()
                                                    .copied()
                                                    .collect();
                                                if !ids.is_empty() {
                                                    self.canvas.push_history(&self.graph);
                                                    for id in ids {
                                                        if let Some(node) = self.graph.node_mut(id)
                                                        {
                                                            let font = node
                                                                .style
                                                                .font_size
                                                                .unwrap_or(style.font_size)
                                                                .clamp(8.0, 72.0);
                                                            let cols = node
                                                                .text
                                                                .lines()
                                                                .map(|line| line.chars().count())
                                                                .max()
                                                                .unwrap_or(1)
                                                                .max(1)
                                                                as f32;
                                                            let rows =
                                                                node.text.lines().count().max(1)
                                                                    as f32;
                                                            node.size = egui::vec2(
                                                                (cols * font * 0.95 + 24.0)
                                                                    .clamp(60.0, 480.0),
                                                                (rows * font * 1.5 + 16.0)
                                                                    .clamp(32.0, 320.0),
                                                            );
                                                        }
                                                    }
                                                }
                                            }
                                            ToolsAction::ToggleAutoWrap => {
                                                self.auto_wrap = !self.auto_wrap;
                                            }
                                            ToolsAction::Connector(tool) => {
                                                self.connector_tool = match tool {
                                                    ConnectorTool::Connector => 0,
                                                    ConnectorTool::Curved => 1,
                                                    ConnectorTool::Freeform => 2,
                                                };
                                                // 三种工具互斥：直线（可折叠）/ 曲线（一拉成 S）/ 手绘。
                                                self.canvas.freehand_mode =
                                                    tool == ConnectorTool::Freeform;
                                                self.canvas.curve_mode =
                                                    tool == ConnectorTool::Curved;
                                                self.canvas.free_arrow_mode =
                                                    tool == ConnectorTool::Connector;
                                                self.canvas.default_edge_style = match tool {
                                                    // 连接线：直线（中部可拖成直角折线）。
                                                    ConnectorTool::Connector => {
                                                        markd_ui_architecture::EdgeStyle::Straight
                                                    }
                                                    // 曲线连接线：贝塞尔曲线。
                                                    ConnectorTool::Curved => {
                                                        markd_ui_architecture::EdgeStyle::Bezier
                                                    }
                                                    ConnectorTool::Freeform => {
                                                        markd_ui_architecture::EdgeStyle::Straight
                                                    }
                                                };
                                            }
                                            ToolsAction::ConnectorPoint => {
                                                self.connector_tool = 0;
                                                self.canvas.free_arrow_mode = false;
                                                self.canvas.freehand_mode = false;
                                                self.canvas.curve_mode = false;
                                            }
                                            ToolsAction::ToggleRepeatConnector => {
                                                self.canvas.repeat_connector =
                                                    !self.canvas.repeat_connector;
                                            }
                                            ToolsAction::ToggleAutoAvoid => {
                                                self.canvas.auto_avoid = !self.canvas.auto_avoid;
                                            }
                                        }
                                    }

                                    let border_color = self
                                        .selected_style_nodes()
                                        .first()
                                        .and_then(|id| self.graph.node(*id))
                                        .map(|node| {
                                            node.style
                                                .stroke
                                                .unwrap_or_else(|| style.stroke(node.shape))
                                        })
                                        .unwrap_or_else(|| {
                                            style.stroke(markd_ui_architecture::NodeShape::Rounded)
                                        });
                                    if let Some(action) = style_box(
                                        ui,
                                        &mut self.icon_cache,
                                        &self.recent_colors,
                                        border_color,
                                        self.style_preset,
                                    ) {
                                        let mut ids: Vec<_> =
                                            self.canvas.selected_nodes.iter().copied().collect();
                                        if ids.is_empty()
                                            && let Some(id) = self.canvas.selected
                                        {
                                            ids.push(id);
                                        }
                                        if let StyleAction::FillColor(color)
                                        | StyleAction::StrokeColor(color) = action
                                        {
                                            remember_color(&mut self.recent_colors, color);
                                        }
                                        if !ids.is_empty() {
                                            match action {
                                                StyleAction::Preset(index) => {
                                                    self.style_preset = index;
                                                    let preset = style_presets()[index];
                                                    self.canvas.push_history(&self.graph);
                                                    for id in ids {
                                                        if let Some(node) = self.graph.node_mut(id)
                                                        {
                                                            node.style.fill = Some(preset.fill);
                                                            node.style.stroke = Some(preset.stroke);
                                                            node.style.text_color =
                                                                Some(preset.text);
                                                        }
                                                    }
                                                }
                                                StyleAction::FillColor(color) => {
                                                    self.canvas.push_history(&self.graph);
                                                    for id in ids {
                                                        if let Some(node) = self.graph.node_mut(id)
                                                        {
                                                            node.style.fill = Some(color);
                                                        }
                                                    }
                                                }
                                                StyleAction::NoFill => {
                                                    self.canvas.push_history(&self.graph);
                                                    for id in ids {
                                                        if let Some(node) = self.graph.node_mut(id)
                                                        {
                                                            node.style.fill =
                                                                Some(egui::Color32::TRANSPARENT);
                                                        }
                                                    }
                                                }
                                                StyleAction::StrokeColor(color) => {
                                                    self.canvas.push_history(&self.graph);
                                                    for id in ids {
                                                        if let Some(node) = self.graph.node_mut(id)
                                                        {
                                                            node.style.stroke = Some(color);
                                                        }
                                                    }
                                                }
                                                StyleAction::NoStroke => {
                                                    self.canvas.push_history(&self.graph);
                                                    for id in ids {
                                                        if let Some(node) = self.graph.node_mut(id)
                                                        {
                                                            node.style.stroke =
                                                                Some(egui::Color32::TRANSPARENT);
                                                        }
                                                    }
                                                }
                                                StyleAction::StrokeWidth(width) => {
                                                    self.canvas.push_history(&self.graph);
                                                    for id in ids {
                                                        if let Some(node) = self.graph.node_mut(id)
                                                        {
                                                            node.style.stroke_width = Some(width);
                                                        }
                                                    }
                                                }
                                                StyleAction::Shadow(preset) => {
                                                    self.canvas.push_history(&self.graph);
                                                    for id in ids {
                                                        if let Some(node) = self.graph.node_mut(id)
                                                        {
                                                            node.style.shadow = Some(preset.color);
                                                            node.style.shadow_offset =
                                                                Some(preset.offset);
                                                        }
                                                    }
                                                }
                                                StyleAction::NoShadow => {
                                                    self.canvas.push_history(&self.graph);
                                                    for id in ids {
                                                        if let Some(node) = self.graph.node_mut(id)
                                                        {
                                                            node.style.shadow =
                                                                Some(egui::Color32::TRANSPARENT);
                                                            node.style.shadow_offset =
                                                                Some(egui::Vec2::ZERO);
                                                        }
                                                    }
                                                }
                                                StyleAction::Eyedropper
                                                | StyleAction::FillOptions
                                                | StyleAction::StrokeOptions
                                                | StyleAction::ShadowOptions => {}
                                            }
                                        }
                                    }

                                    let arrange_ids = self.selected_style_nodes();
                                    let lock_flags = arrange_ids
                                        .first()
                                        .and_then(|id| self.graph.node(*id))
                                        .and_then(|node| node.style.lock_flags)
                                        .unwrap_or(0);
                                    if let Some(action) = arrange_box(ui, lock_flags) {
                                        let ids = self.selected_style_nodes();
                                        match action {
                                            ArrangeAction::ZOrder(value) => {
                                                if !ids.is_empty() {
                                                    self.canvas.push_history(&self.graph);
                                                    let zs: Vec<i32> = ids
                                                        .iter()
                                                        .filter_map(|id| self.graph.node(*id))
                                                        .map(|n| n.style.z_order.unwrap_or(0))
                                                        .collect();
                                                    let (min, max) =
                                                        zs.iter().copied().fold(
                                                            (i32::MAX, i32::MIN),
                                                            |(a, b), v| (a.min(v), b.max(v)),
                                                        );
                                                    let target = match value {
                                                        100 => max + 1,
                                                        -100 => min - 1,
                                                        1 => max + 1,
                                                        _ => min - 1,
                                                    };
                                                    for id in ids {
                                                        if let Some(node) = self.graph.node_mut(id)
                                                        {
                                                            node.style.z_order = Some(target);
                                                        }
                                                    }
                                                }
                                            }
                                            ArrangeAction::Group => {
                                                self.canvas.group_selection(&mut self.graph);
                                            }
                                            ArrangeAction::Ungroup => {
                                                self.canvas.ungroup_selected(&mut self.graph);
                                            }
                                            ArrangeAction::FlipH | ArrangeAction::FlipV => {
                                                self.canvas.push_history(&self.graph);
                                                let h = matches!(action, ArrangeAction::FlipH);
                                                for id in ids {
                                                    if let Some(node) = self.graph.node_mut(id) {
                                                        if h {
                                                            node.style.flip_h = Some(
                                                                !node.style.flip_h.unwrap_or(false),
                                                            );
                                                        } else {
                                                            node.style.flip_v = Some(
                                                                !node.style.flip_v.unwrap_or(false),
                                                            );
                                                        }
                                                    }
                                                }
                                            }
                                            ArrangeAction::Rotate(delta) => {
                                                self.canvas.push_history(&self.graph);
                                                for id in ids {
                                                    if let Some(node) = self.graph.node_mut(id) {
                                                        let current =
                                                            node.style.rotation.unwrap_or(0.0);
                                                        node.style.rotation = Some(
                                                            if delta.abs() <= 180.0
                                                                && (delta - 90.0).abs() > 0.1
                                                                && (delta + 90.0).abs() > 0.1
                                                            {
                                                                delta
                                                            } else {
                                                                (current + delta).rem_euclid(360.0)
                                                            },
                                                        );
                                                    }
                                                }
                                            }
                                            ArrangeAction::Align(mode) => {
                                                if ids.len() >= 2 {
                                                    self.canvas.push_history(&self.graph);
                                                    self.graph.align_nodes(&ids, mode);
                                                }
                                            }
                                            ArrangeAction::Distribute(horizontal) => {
                                                if ids.len() >= 3 {
                                                    self.canvas.push_history(&self.graph);
                                                    self.graph.distribute_nodes(&ids, horizontal);
                                                }
                                            }
                                            ArrangeAction::Spacing(gap, horizontal) => {
                                                let mut nodes: Vec<_> = ids
                                                    .iter()
                                                    .filter_map(|id| {
                                                        self.graph
                                                            .node(*id)
                                                            .map(|n| (*id, n.pos, n.size))
                                                    })
                                                    .collect();
                                                nodes.sort_by(|a, b| {
                                                    a.1.x
                                                        .partial_cmp(&b.1.x)
                                                        .unwrap()
                                                        .then(a.1.y.partial_cmp(&b.1.y).unwrap())
                                                });
                                                self.canvas.push_history(&self.graph);
                                                let mut cursor = if horizontal {
                                                    nodes
                                                        .first()
                                                        .map(|(_, p, _)| p.x)
                                                        .unwrap_or(0.0)
                                                } else {
                                                    nodes
                                                        .first()
                                                        .map(|(_, p, _)| p.y)
                                                        .unwrap_or(0.0)
                                                };
                                                for (id, _pos, size) in nodes {
                                                    if let Some(node) = self.graph.node_mut(id) {
                                                        if horizontal {
                                                            node.pos.x = cursor;
                                                            cursor += size.x + gap;
                                                        } else {
                                                            node.pos.y = cursor;
                                                            cursor += size.y + gap;
                                                        }
                                                    }
                                                }
                                            }
                                            ArrangeAction::Size(value, is_width) => {
                                                self.canvas.push_history(&self.graph);
                                                for id in ids {
                                                    if let Some(node) = self.graph.node_mut(id) {
                                                        if is_width {
                                                            node.size.x = value.max(8.0);
                                                        } else {
                                                            node.size.y = value.max(8.0);
                                                        }
                                                    }
                                                }
                                            }
                                            ArrangeAction::Position(value, is_x) => {
                                                self.canvas.push_history(&self.graph);
                                                for id in ids {
                                                    if let Some(node) = self.graph.node_mut(id) {
                                                        if is_x {
                                                            node.pos.x = value;
                                                        } else {
                                                            node.pos.y = value;
                                                        }
                                                    }
                                                }
                                            }
                                            ArrangeAction::EqualSize(mode) => {
                                                let sizes: Vec<_> = ids
                                                    .iter()
                                                    .filter_map(|id| {
                                                        self.graph.node(*id).map(|n| n.size)
                                                    })
                                                    .collect();
                                                let w = sizes
                                                    .iter()
                                                    .map(|s| s.x)
                                                    .fold(0.0f32, f32::max);
                                                let h = sizes
                                                    .iter()
                                                    .map(|s| s.y)
                                                    .fold(0.0f32, f32::max);
                                                self.canvas.push_history(&self.graph);
                                                for id in ids {
                                                    if let Some(node) = self.graph.node_mut(id) {
                                                        match mode {
                                                            0 => node.size.x = w,
                                                            1 => node.size.y = h,
                                                            2 => node.size = egui::vec2(w, h),
                                                            _ => {
                                                                let ratio = node.size.y
                                                                    / node.size.x.max(1.0);
                                                                node.size =
                                                                    egui::vec2(w, w * ratio);
                                                            }
                                                        }
                                                    }
                                                }
                                            }
                                            ArrangeAction::Lock(bit, enabled) => {
                                                self.canvas.push_history(&self.graph);
                                                for id in ids {
                                                    if let Some(node) = self.graph.node_mut(id) {
                                                        let mut flags =
                                                            node.style.lock_flags.unwrap_or(0);
                                                        if enabled {
                                                            flags |= bit;
                                                        } else {
                                                            flags &= !bit;
                                                        }
                                                        node.style.lock_flags = Some(flags);
                                                    }
                                                }
                                            }
                                            ArrangeAction::ReplaceShape(shape) => {
                                                self.canvas.push_history(&self.graph);
                                                for id in ids {
                                                    if let Some(node) = self.graph.node_mut(id) {
                                                        node.shape = shape;
                                                    }
                                                }
                                            }
                                        }
                                    }
                                });
                        }
                        1 => {
                            let mut clicked = Vec::new();
                            let insert_size = egui::vec2(INSERT_BOX_W, INSERT_BOX_H);
                            if svg_ribbon_button_sized(
                                ui,
                                &mut self.icon_cache,
                                "arch:file-3-line",
                                InsertKind::BlankPage.label(),
                                insert_size,
                                true,
                            ) {
                                clicked.push(InsertKind::BlankPage);
                            }

                            let grouped = [
                                InsertKind::CodeBlock,
                                InsertKind::Latex,
                                InsertKind::Link,
                                InsertKind::Template,
                                InsertKind::Image,
                                InsertKind::Chart,
                                InsertKind::Timeline,
                                InsertKind::Map,
                                InsertKind::Mermaid,
                            ];
                            let group_size = egui::vec2(
                                grouped.len() as f32 * INSERT_BOX_W
                                    + (grouped.len() - 1) as f32 * RIBBON_GAP,
                                INSERT_BOX_H,
                            );
                            let padding = INSERT_GROUP_PADDING;
                            let inner_size = egui::vec2(
                                (group_size.x
                                    - padding * 2.0
                                    - (grouped.len() - 1) as f32 * RIBBON_GAP)
                                    / grouped.len() as f32,
                                group_size.y - padding * 2.0,
                            );
                            let group_clicked = ribbon_group(ui, group_size, padding, |ui| {
                                let mut clicked = Vec::new();
                                for kind in grouped {
                                    let clicked_button = if kind == InsertKind::CodeBlock {
                                        svg_ribbon_button_sized(
                                            ui,
                                            &mut self.icon_cache,
                                            "arch:code-s-line",
                                            kind.label(),
                                            inner_size,
                                            true,
                                        )
                                    } else {
                                        ribbon_button_sized(
                                            ui,
                                            kind.glyph(),
                                            kind.label(),
                                            inner_size,
                                            true,
                                        )
                                    };
                                    if clicked_button {
                                        clicked.push(kind);
                                    }
                                }
                                clicked
                            });
                            clicked.extend(group_clicked);

                            for kind in [
                                InsertKind::MindMap,
                                InsertKind::Note,
                                InsertKind::Data,
                                InsertKind::Comment,
                                InsertKind::Watermark,
                                InsertKind::Table,
                            ] {
                                if ribbon_button_sized(
                                    ui,
                                    kind.glyph(),
                                    kind.label(),
                                    insert_size,
                                    true,
                                ) {
                                    clicked.push(kind);
                                }
                            }

                            for kind in clicked {
                                if kind == InsertKind::BlankPage {
                                    self.apply_insert(InsertKind::BlankPage, "", None);
                                } else if kind == InsertKind::CodeBlock {
                                    self.apply_insert(InsertKind::CodeBlock, "", None);
                                } else if kind == InsertKind::Image {
                                    if let Some(path) = rfd::FileDialog::new()
                                        .set_title("选择图片")
                                        .add_filter(
                                            "图片",
                                            &["png", "jpg", "jpeg", "gif", "webp", "svg"],
                                        )
                                        .pick_file()
                                    {
                                        let label = path
                                            .file_name()
                                            .map(|name| name.to_string_lossy().to_string())
                                            .unwrap_or_else(|| "图片".to_string());
                                        let text = format!("图片：{label}");
                                        self.apply_insert(InsertKind::Image, &text, None);
                                    }
                                } else {
                                    self.insert_kind = Some(kind);
                                    self.insert_text = kind.default_text().to_string();
                                    if kind == InsertKind::Template {
                                        self.insert_template =
                                            Some(markd_ui_architecture::TemplateKind::Layered);
                                    }
                                }
                            }
                        }
                        2 => {
                            if ribbon_button(ui, "▨", self.canvas.background.label(), true) {
                                self.canvas.background = self.canvas.background.next();
                            }
                            if ribbon_button(ui, "✓", "智能对齐吸附", true) {
                                self.canvas.snap_enabled = !self.canvas.snap_enabled;
                            }
                            if ribbon_button(ui, "▦", "网格吸附", true) {
                                self.canvas.grid_snap_enabled = !self.canvas.grid_snap_enabled;
                            }
                            if ribbon_button(ui, "◉", "显示小地图", true) {
                                self.canvas.minimap_open = !self.canvas.minimap_open;
                            }
                            if ribbon_button(ui, "取", "取样式", true) {
                                self.canvas.copy_style_from_selection(&self.graph);
                            }
                            if ribbon_button(ui, "刷", "刷样式", true) {
                                self.canvas.apply_style_brush(&mut self.graph);
                            }
                            if ribbon_button(ui, "清", "清样式", true) {
                                self.canvas.clear_node_style(&mut self.graph);
                            }
                        }
                        3 => {
                            let svg = self.graph.to_svg(style, true);
                            if ribbon_button(ui, "S", "导出 SVG", true) {
                                if let Some(path) = rfd::FileDialog::new()
                                    .set_file_name("architecture.svg")
                                    .add_filter("SVG", &["svg"])
                                    .save_file()
                                {
                                    *export_status =
                                        Some(match std::fs::write(&path, svg.as_bytes()) {
                                            Ok(()) => format!("已导出 SVG：{}", path.display()),
                                            Err(err) => format!("导出 SVG 失败：{err}"),
                                        });
                                }
                            }
                            if ribbon_button(ui, "P", "导出 PNG", true) {
                                if let Some(path) = rfd::FileDialog::new()
                                    .set_file_name("architecture.png")
                                    .add_filter("PNG", &["png"])
                                    .save_file()
                                {
                                    let result = markd_ui_architecture::export_png(&svg, 2.0)
                                        .and_then(|bytes| std::fs::write(&path, bytes).ok());
                                    *export_status = Some(match result {
                                        Some(()) => format!("已导出 PNG：{}", path.display()),
                                        None => "导出 PNG 失败：无法渲染".to_string(),
                                    });
                                }
                            }
                            if ribbon_button(ui, "M", "导出源码", true) {
                                if let Some(path) = rfd::FileDialog::new()
                                    .set_file_name("architecture.md")
                                    .add_filter("Markdown", &["md"])
                                    .save_file()
                                {
                                    let source = format!(
                                        "```architecture\n{}\n```\n",
                                        self.graph.to_source()
                                    );
                                    *export_status =
                                        Some(match std::fs::write(&path, source.as_bytes()) {
                                            Ok(()) => format!("已导出源码：{}", path.display()),
                                            Err(err) => format!("导出源码失败：{err}"),
                                        });
                                }
                            }
                            if ribbon_button(ui, "J", "导出 JSON", true) {
                                if let Some(path) = rfd::FileDialog::new()
                                    .set_file_name("architecture.json")
                                    .add_filter("JSON", &["json"])
                                    .save_file()
                                {
                                    let data = self.graph.to_json();
                                    *export_status =
                                        Some(match std::fs::write(&path, data.as_bytes()) {
                                            Ok(()) => format!("已导出 JSON：{}", path.display()),
                                            Err(err) => format!("导出 JSON 失败：{err}"),
                                        });
                                }
                            }
                            if ribbon_button(ui, "»", "导出 Mermaid", true) {
                                self.mermaid_text = self.graph.to_mermaid();
                            }
                        }
                        _ => {}
                    }
                },
            );
        });
    }

    pub(crate) fn selected_style_nodes(&self) -> Vec<markd_ui_architecture::NodeId> {
        let mut ids: Vec<_> = self.canvas.selected_nodes.iter().copied().collect();
        if ids.is_empty() {
            if let Some(id) = self.canvas.selected {
                ids.push(id);
            }
        }
        ids
    }

    pub(crate) fn apply_text_style<F>(&mut self, mutate: F)
    where
        F: FnOnce(&mut markd_ui_architecture::NodeStyleOverride),
    {
        let ids = self.selected_style_nodes();
        let Some(first) = ids
            .first()
            .and_then(|id| self.graph.node(*id))
            .map(|node| node.style.clone())
        else {
            return;
        };
        let mut next = first.clone();
        mutate(&mut next);
        if next == first {
            return;
        }
        self.canvas.push_history(&self.graph);
        for id in ids {
            if let Some(node) = self.graph.node_mut(id) {
                node.style = next.clone();
            }
        }
    }
}
