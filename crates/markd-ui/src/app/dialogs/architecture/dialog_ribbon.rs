use super::*;

/// 开始页 Ribbon 横向滚动条高度（egui 默认 10，调低一档更轻巧）。
const RIBBON_SCROLLBAR_WIDTH: f32 = 6.0;
/// 滚动条背景轨与白色的混合比例：0.78 表示 78% 白，把深色轨调浅。
const RIBBON_SCROLLBAR_LIGHTEN: f32 = 0.78;

/// 取节点旋转角（归一化到 0~360 度）。
fn node_rotation_deg(node: &markd_ui_architecture::ArchNode) -> f32 {
    node.style
        .rotation
        .unwrap_or(0.0)
        .to_degrees()
        .rem_euclid(360.0)
}

/// 按度设置节点旋转角；接近 0° 时清空，保持未旋转节点源码干净。
fn set_node_rotation_deg(node: &mut markd_ui_architecture::ArchNode, deg: f32) {
    let d = deg.rem_euclid(360.0);
    node.style.rotation = if d < 0.01 || 360.0 - d < 0.01 {
        None
    } else {
        Some(d.to_radians())
    };
}

/// 回显选中节点在指定轴上的当前间距（取排序后前两个节点的间隙，单位毫米）。
fn selection_gap_mm(
    graph: &markd_ui_architecture::ArchitectureGraph,
    ids: &[markd_ui_architecture::NodeId],
    horizontal: bool,
) -> f32 {
    let mut nodes: Vec<(f32, f32)> = ids
        .iter()
        .filter_map(|id| graph.node(*id))
        .map(|n| {
            if horizontal {
                (n.pos.x, n.size.x)
            } else {
                (n.pos.y, n.size.y)
            }
        })
        .collect();
    if nodes.len() < 2 {
        return 0.0;
    }
    nodes.sort_by(|a, b| {
        (a.0 + a.1 * 0.5)
            .partial_cmp(&(b.0 + b.1 * 0.5))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let gap = (nodes[1].0 - (nodes[0].0 + nodes[0].1)).max(0.0) / ARCH_PX_PER_MM;
    (gap * 10.0).round() / 10.0
}

/// 把 egui 滚动条背景轨颜色调浅：与白色按 `RIBBON_SCROLLBAR_LIGHTEN` 混合。
/// 与主题无关——深色轨变浅灰，浅色轨更接近白，都不再是扎眼的大黑条。
pub(crate) fn lighten_scrollbar_bg(base: egui::Color32) -> egui::Color32 {
    let mix = |c: u8| {
        (c as f32 * (1.0 - RIBBON_SCROLLBAR_LIGHTEN) + 255.0 * RIBBON_SCROLLBAR_LIGHTEN)
            .round()
            .clamp(0.0, 255.0) as u8
    };
    egui::Color32::from_rgb(mix(base.r()), mix(base.g()), mix(base.b()))
}

/// 校验「上传网络图片」所需的图床配置：未选择平台 / 字段不全都给出可操作的提示。
pub(crate) fn validate_network_host(
    config: &crate::workspace::Config,
) -> Result<crate::image_host::ImageHostConfig, String> {
    use crate::image_host;
    if !config.image_host.is_enabled() {
        return Err("请先在「设置 → 图像 → 平台」配置图床，才能上传网络图片。".to_string());
    }
    let cfg = image_host::ImageHostConfig::from_config(config);
    if let Err(e) = cfg.validate() {
        return Err(format!(
            "图床配置不完整：{e}（请到「设置 → 图像 → 平台」补全）"
        ));
    }
    Ok(cfg)
}

impl ArchitectureDialog {
    /// 插入一个纯文本节点并立即进入内联编辑（文本按钮主体点击的处理）。
    /// 应用文本菜单当前策略作为默认值：尺寸默认"不自动调整"（下拉第一项），换行默认开启。
    pub(crate) fn insert_text_node(&mut self) -> markd_ui_architecture::NodeId {
        self.activate_tool(ActiveTool::Text);
        let id = self.canvas.add_node_at_center(
            &mut self.graph,
            "",
            markd_ui_architecture::NodeShape::Text,
        );
        if let Some(node) = self.graph.node_mut(id) {
            node.text_auto_size = self.text_auto_size.unwrap_or(false);
            node.text_wrap = self.auto_wrap.unwrap_or(true);
        }
        self.canvas.start_editing(&self.graph, id);
        id
    }

    /// 应用文本框尺寸策略到当前选中的普通文本节点，并更新新节点默认值。
    /// `auto_size=true` 时立即按现有文字贴合尺寸；false 只切策略、保留用户尺寸。
    pub(crate) fn apply_text_size_mode(
        &mut self,
        auto_size: bool,
        style: &markd_ui_architecture::ArchitectureStyle,
    ) {
        self.text_auto_size = Some(auto_size);
        let ids: Vec<_> = self.canvas.selected_nodes.iter().copied().collect();
        if ids.is_empty() {
            return;
        }
        self.canvas.push_history(&self.graph);
        for id in ids {
            if let Some(node) = self.graph.node_mut(id)
                && !node.is_code_block
            {
                node.text_auto_size = auto_size;
                if auto_size {
                    node.fit_size_to_text(style.font_size);
                }
            }
        }
    }

    /// 应用自动换行开关到选中的普通文本节点，并更新新节点默认值。
    pub(crate) fn apply_text_wrap(&mut self, wrap: bool) {
        self.auto_wrap = Some(wrap);
        let ids: Vec<_> = self.canvas.selected_nodes.iter().copied().collect();
        if ids.is_empty() {
            return;
        }
        self.canvas.push_history(&self.graph);
        for id in ids {
            if let Some(node) = self.graph.node_mut(id)
                && !node.is_code_block
            {
                node.text_wrap = wrap;
            }
        }
    }

    /// 切换工具时完整同步 active_tool 与画布的所有绘制模式，保证四个按钮真正互斥。
    /// 之前 SetActiveTool 只改高亮、不切模式，导致"高亮变了但画布行为没变"。
    pub(crate) fn activate_tool(&mut self, tool: ActiveTool) {
        self.active_tool = tool;
        let c = &mut self.canvas;
        // 先全部关闭，再按目标工具开启，避免模式残留。
        c.shape_draw_mode = false;
        c.line_draw_mode = false;
        c.bezier_draw_mode = false;
        c.lasso_mode = false;
        c.curve_mode = false;
        c.freehand_mode = false;
        c.free_arrow_mode = false;
        match tool {
            ActiveTool::Select => {}
            ActiveTool::Shape => {
                c.shape_draw_mode = true;
                c.shape_draw_kind = markd_ui_architecture::NodeShape::Rounded;
            }
            ActiveTool::Text => {}
            ActiveTool::Connector => {
                c.free_arrow_mode = true;
            }
        }
    }

    pub(crate) fn draw_ribbon(
        &mut self,
        ui: &mut egui::Ui,
        style: &markd_ui_architecture::ArchitectureStyle,
        _export_status: &mut Option<String>,
        config: &crate::workspace::Config,
    ) {
        let button_count: usize = match self.ribbon_tab {
            0 => 8,
            1 => 15,
            2 => 13,
            3 => 8,
            4 => 11,
            _ => 0,
        };
        let (box_w, box_h) = if self.ribbon_tab == 1 {
            (INSERT_BOX_W, INSERT_BOX_H)
        } else {
            (RIBBON_BOX_W, RIBBON_BOX_H)
        };
        let row_width = if self.ribbon_tab == 0 {
            ui.available_width().max(900.0)
        } else if self.ribbon_tab == 2 {
            // 样式页的「主题样式」按钮比普通按钮宽 16px。
            button_count as f32 * box_w + button_count.saturating_sub(1) as f32 * RIBBON_GAP + 16.0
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
                            // 开始页 Ribbon 的横向滚动条：局部调低高度、调浅背景，不动全局主题。
                            // egui 的滚动条背景轨取 visuals.extreme_bg_color，默认偏深；这里与白色
                            // 按 78% 混合得到浅灰，明暗主题下都更轻，不再是一条扎眼的大黑条。
                            ui.scope(|ui| {
                                ui.spacing_mut().scroll.bar_width = RIBBON_SCROLLBAR_WIDTH;
                                // 背景轨 + 手柄都要调浅：egui 滚动条手柄取 widgets 的
                                // bg_fill（悬停用 active、平时用 inactive），只调轨会导致
                                // 悬停时仍是一条黑手柄。
                                let track = ui.visuals().extreme_bg_color;
                                ui.visuals_mut().extreme_bg_color = lighten_scrollbar_bg(track);
                                let active_bg = ui.visuals().widgets.active.bg_fill;
                                let inactive_bg = ui.visuals().widgets.inactive.bg_fill;
                                ui.visuals_mut().widgets.active.bg_fill =
                                    lighten_scrollbar_bg(active_bg);
                                ui.visuals_mut().widgets.inactive.bg_fill =
                                    lighten_scrollbar_bg(inactive_bg);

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
                                                    self.canvas
                                                        .paste_at_view_center(&mut self.graph);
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
                                                    self.canvas
                                                        .delete_selected_nodes(&mut self.graph);
                                                }
                                                QuickAction::BlankPage => {
                                                    self.apply_insert(
                                                        InsertKind::BlankPage,
                                                        "",
                                                        None,
                                                    );
                                                }
                                            }
                                        }
                                        self.draw_typography_box(ui, style);

                                        if let Some(action) = tools_box(
                                            ui,
                                            &mut self.icon_cache,
                                            self.auto_wrap.unwrap_or(true),
                                            self.canvas.auto_avoid,
                                            self.canvas.repeat_connector,
                                            self.canvas.repeat_shape,
                                            self.active_tool,
                                        ) {
                                            match action {
                                                ToolsAction::Select => {
                                                    // 下拉第一项"选择"：激活选择工具并清空选择。
                                                    self.activate_tool(ActiveTool::Select);
                                                    self.canvas.clear_selection();
                                                }
                                                ToolsAction::LassoSelect => {
                                                    // 套索选择：画布上自由圈选多个节点。
                                                    self.canvas.clear_selection();
                                                    self.canvas.lasso_mode = true;
                                                }
                                                ToolsAction::SelectAll => {
                                                    self.canvas.lasso_mode = false;
                                                    self.canvas.select_all(&self.graph)
                                                }
                                                ToolsAction::SelectAllEdges => {
                                                    self.canvas.lasso_mode = false;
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
                                                ToolsAction::Shape(tool) => {
                                                    // 激活形状工具并进入画布绘制模式：在空白处拖拽即可画出对应形状。
                                                    self.activate_tool(ActiveTool::Shape);
                                                    self.shape_tool = match tool {
                                                        ShapeTool::Rect => 0,
                                                        ShapeTool::Ellipse => 1,
                                                        ShapeTool::Line => 2,
                                                        ShapeTool::Bezier => 3,
                                                    };
                                                    self.canvas.shape_draw_kind = match tool {
                                                    ShapeTool::Rect => {
                                                        markd_ui_architecture::NodeShape::Rounded
                                                    }
                                                    ShapeTool::Ellipse => {
                                                        markd_ui_architecture::NodeShape::Ellipse
                                                    }
                                                    ShapeTool::Line | ShapeTool::Bezier => {
                                                        markd_ui_architecture::NodeShape::Rect
                                                    }
                                                };
                                                    // 线条/贝塞尔是独立图元，不再是扁 Rect 节点。
                                                    self.canvas.shape_draw_mode = !matches!(
                                                        tool,
                                                        ShapeTool::Line | ShapeTool::Bezier
                                                    );
                                                    self.canvas.line_draw_mode =
                                                        tool == ShapeTool::Line;
                                                    self.canvas.bezier_draw_mode =
                                                        tool == ShapeTool::Bezier;
                                                }
                                                ToolsAction::RepeatShape => {
                                                    // 切换"重复当前工具"：勾开画完保持绘制模式，关闭则画完退出。
                                                    self.canvas.repeat_shape =
                                                        !self.canvas.repeat_shape;
                                                }
                                                ToolsAction::InsertText => {
                                                    self.insert_text_node();
                                                }
                                                ToolsAction::TextNoAutoSize => {
                                                    // 固定尺寸：切策略但保留用户设定的尺寸。
                                                    self.apply_text_size_mode(false, style);
                                                }
                                                ToolsAction::TextFitToText => {
                                                    // 贴合文字：切策略并立即按内容调整尺寸。
                                                    self.apply_text_size_mode(true, style);
                                                }
                                                ToolsAction::ToggleAutoWrap => {
                                                    // 自动换行：切换并应用到已选文本节点。
                                                    let wrap = !self.auto_wrap.unwrap_or(true);
                                                    self.apply_text_wrap(wrap);
                                                }
                                                ToolsAction::Connector(tool) => {
                                                    self.active_tool = ActiveTool::Connector;
                                                    self.canvas.shape_draw_mode = false;
                                                    self.canvas.lasso_mode = false;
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
                                                    self.canvas.auto_avoid =
                                                        !self.canvas.auto_avoid;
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
                                                style.stroke(
                                                    markd_ui_architecture::NodeShape::Rounded,
                                                )
                                            });
                                        if let Some(action) = style_box(
                                            ui,
                                            &mut self.icon_cache,
                                            &self.recent_colors,
                                            border_color,
                                            self.style_preset,
                                        ) {
                                            let mut ids: Vec<_> = self
                                                .canvas
                                                .selected_nodes
                                                .iter()
                                                .copied()
                                                .collect();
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
                                                            if let Some(node) =
                                                                self.graph.node_mut(id)
                                                            {
                                                                node.style.fill = Some(preset.fill);
                                                                node.style.stroke =
                                                                    Some(preset.stroke);
                                                                node.style.text_color =
                                                                    Some(preset.text);
                                                            }
                                                        }
                                                    }
                                                    StyleAction::FillColor(color) => {
                                                        self.canvas.push_history(&self.graph);
                                                        for id in ids {
                                                            if let Some(node) =
                                                                self.graph.node_mut(id)
                                                            {
                                                                node.style.fill = Some(color);
                                                            }
                                                        }
                                                    }
                                                    StyleAction::NoFill => {
                                                        self.canvas.push_history(&self.graph);
                                                        for id in ids {
                                                            if let Some(node) =
                                                                self.graph.node_mut(id)
                                                            {
                                                                node.style.fill = Some(
                                                                    egui::Color32::TRANSPARENT,
                                                                );
                                                            }
                                                        }
                                                    }
                                                    StyleAction::StrokeColor(color) => {
                                                        self.canvas.push_history(&self.graph);
                                                        for id in ids {
                                                            if let Some(node) =
                                                                self.graph.node_mut(id)
                                                            {
                                                                node.style.stroke = Some(color);
                                                            }
                                                        }
                                                    }
                                                    StyleAction::NoStroke => {
                                                        self.canvas.push_history(&self.graph);
                                                        for id in ids {
                                                            if let Some(node) =
                                                                self.graph.node_mut(id)
                                                            {
                                                                node.style.stroke = Some(
                                                                    egui::Color32::TRANSPARENT,
                                                                );
                                                            }
                                                        }
                                                    }
                                                    StyleAction::StrokeWidth(width) => {
                                                        self.canvas.push_history(&self.graph);
                                                        for id in ids {
                                                            if let Some(node) =
                                                                self.graph.node_mut(id)
                                                            {
                                                                node.style.stroke_width =
                                                                    Some(width);
                                                            }
                                                        }
                                                    }
                                                    StyleAction::Shadow(preset) => {
                                                        self.canvas.push_history(&self.graph);
                                                        for id in ids {
                                                            if let Some(node) =
                                                                self.graph.node_mut(id)
                                                            {
                                                                node.style.shadow =
                                                                    Some(preset.color);
                                                                node.style.shadow_offset =
                                                                    Some(preset.offset);
                                                            }
                                                        }
                                                    }
                                                    StyleAction::NoShadow => {
                                                        self.canvas.push_history(&self.graph);
                                                        for id in ids {
                                                            if let Some(node) =
                                                                self.graph.node_mut(id)
                                                            {
                                                                node.style.shadow = Some(
                                                                    egui::Color32::TRANSPARENT,
                                                                );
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
                                        let (can_front, can_back) =
                                            self.graph.z_order_availability(&arrange_ids);
                                        let can_group = arrange_ids.len() >= 2;
                                        let can_ungroup = self.canvas.selected_group.is_some();
                                        let rotation_deg = self
                                            .canvas
                                            .selected
                                            .or_else(|| {
                                                self.canvas.selected_nodes.iter().next().copied()
                                            })
                                            .and_then(|id| self.graph.node(id))
                                            .map(node_rotation_deg)
                                            .unwrap_or(0.0);
                                        let gap_x_mm =
                                            selection_gap_mm(&self.graph, &arrange_ids, true);
                                        let gap_y_mm =
                                            selection_gap_mm(&self.graph, &arrange_ids, false);
                                        let (size_px, pos_px) = arrange_ids
                                            .first()
                                            .and_then(|id| self.graph.node(*id))
                                            .map(|n| (n.size, n.pos))
                                            .unwrap_or((egui::Vec2::ZERO, egui::Vec2::ZERO));
                                        let can_equal_size = arrange_ids.len() >= 2;
                                        let size_view_unit = self.size_view_unit;
                                        let size_view_precision = self.size_view_precision;
                                        let size_remember = self.size_remember;
                                        let size_lock_aspect = self.size_lock_aspect;
                                        if let Some(action) = arrange_box(
                                            ui,
                                            lock_flags,
                                            can_front,
                                            can_back,
                                            can_group,
                                            can_ungroup,
                                            rotation_deg,
                                            gap_x_mm,
                                            gap_y_mm,
                                            size_px,
                                            pos_px,
                                            size_view_unit,
                                            size_view_precision,
                                            size_remember,
                                            size_lock_aspect,
                                            can_equal_size,
                                        ) {
                                            let ids = self.selected_style_nodes();
                                            match action {
                                                ArrangeAction::ZOrder(mv) => {
                                                    let can_move = match mv {
                                                        markd_ui_architecture::ZOrderMove::Front
                                                        | markd_ui_architecture::ZOrderMove::Forward => {
                                                            can_front
                                                        }
                                                        _ => can_back,
                                                    };
                                                    if can_move && !ids.is_empty() {
                                                        self.canvas.push_history(&self.graph);
                                                        self.graph.apply_z_order(&ids, mv);
                                                    }
                                                }
                                                ArrangeAction::Group => {
                                                    self.canvas.group_selection(&mut self.graph);
                                                }
                                                ArrangeAction::Ungroup => {
                                                    self.canvas.ungroup_selected(&mut self.graph);
                                                }
                                                ArrangeAction::FlipH | ArrangeAction::FlipV => {
                                                    if !ids.is_empty() {
                                                        self.canvas.push_history(&self.graph);
                                                        let h = matches!(action, ArrangeAction::FlipH);
                                                        for id in ids {
                                                            if let Some(node) =
                                                                self.graph.node_mut(id)
                                                            {
                                                                if h {
                                                                    node.style.flip_h = Some(
                                                                        !node
                                                                            .style
                                                                            .flip_h
                                                                            .unwrap_or(false),
                                                                    );
                                                                } else {
                                                                    node.style.flip_v = Some(
                                                                        !node
                                                                            .style
                                                                            .flip_v
                                                                            .unwrap_or(false),
                                                                    );
                                                                }
                                                            }
                                                        }
                                                    }
                                                }
                                                ArrangeAction::Rotate(delta)
                                                | ArrangeAction::RotateTo(delta) => {
                                                    if !ids.is_empty() {
                                                        self.canvas.push_history(&self.graph);
                                                        let absolute =
                                                            matches!(action, ArrangeAction::RotateTo(_));
                                                        for id in ids {
                                                            if let Some(node) =
                                                                self.graph.node_mut(id)
                                                            {
                                                                if node
                                                                    .style
                                                                    .lock_flags
                                                                    .unwrap_or(0)
                                                                    & LOCK_ROTATION
                                                                    != 0
                                                                {
                                                                    continue;
                                                                }
                                                                let current =
                                                                    node_rotation_deg(node);
                                                                let next = if absolute {
                                                                    delta
                                                                } else {
                                                                    current + delta
                                                                };
                                                                set_node_rotation_deg(node, next);
                                                            }
                                                        }
                                                    }
                                                }
                                                ArrangeAction::RotateReset => {
                                                    if !ids.is_empty() {
                                                        self.canvas.push_history(&self.graph);
                                                        for id in ids {
                                                            if let Some(node) =
                                                                self.graph.node_mut(id)
                                                            {
                                                                if node
                                                                    .style
                                                                    .lock_flags
                                                                    .unwrap_or(0)
                                                                    & LOCK_ROTATION
                                                                    == 0
                                                                {
                                                                    node.style.rotation = None;
                                                                }
                                                            }
                                                        }
                                                    }
                                                }
                                                ArrangeAction::RotateAuto => {
                                                    if !ids.is_empty() {
                                                        self.canvas.push_history(&self.graph);
                                                        for id in ids {
                                                            if let Some(node) =
                                                                self.graph.node_mut(id)
                                                            {
                                                                if node
                                                                    .style
                                                                    .lock_flags
                                                                    .unwrap_or(0)
                                                                    & LOCK_ROTATION
                                                                    != 0
                                                                {
                                                                    continue;
                                                                }
                                                                let current =
                                                                    node_rotation_deg(node);
                                                                let snapped =
                                                                    ((current / 90.0).round()
                                                                        as i32
                                                                        * 90)
                                                                        .rem_euclid(360)
                                                                        as f32;
                                                                set_node_rotation_deg(node, snapped);
                                                            }
                                                        }
                                                    }
                                                }
                                                ArrangeAction::Align(mode) => {
                                                    if ids.len() >= 2 {
                                                        self.canvas.push_history(&self.graph);
                                                        self.graph.align_nodes(&ids, mode);
                                                    }
                                                }
                                                ArrangeAction::Distribute(mode, horizontal) => {
                                                    if ids.len() >= 3 {
                                                        self.canvas.push_history(&self.graph);
                                                        self.graph.distribute_nodes_with(
                                                            &ids,
                                                            horizontal,
                                                            mode,
                                                        );
                                                    }
                                                }
                                                ArrangeAction::Spacing(gap_mm, horizontal) => {
                                                    if ids.len() >= 2 {
                                                        let gap = gap_mm.max(0.0) * ARCH_PX_PER_MM;
                                                        let mut nodes: Vec<_> = ids
                                                            .iter()
                                                            .filter_map(|id| {
                                                                self.graph
                                                                    .node(*id)
                                                                    .map(|n| {
                                                                        (*id, n.pos, n.size)
                                                                    })
                                                            })
                                                            .collect();
                                                        nodes.sort_by(|a, b| {
                                                            if horizontal {
                                                                a.1.x
                                                                    .partial_cmp(&b.1.x)
                                                                    .unwrap_or(std::cmp::Ordering::Equal)
                                                                    .then(
                                                                        a.1.y
                                                                            .partial_cmp(&b.1.y)
                                                                            .unwrap_or(
                                                                                std::cmp::Ordering::Equal,
                                                                            ),
                                                                    )
                                                            } else {
                                                                a.1.y
                                                                    .partial_cmp(&b.1.y)
                                                                    .unwrap_or(std::cmp::Ordering::Equal)
                                                                    .then(
                                                                        a.1.x
                                                                            .partial_cmp(&b.1.x)
                                                                            .unwrap_or(
                                                                                std::cmp::Ordering::Equal,
                                                                            ),
                                                                    )
                                                            }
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
                                                            if let Some(node) =
                                                                self.graph.node_mut(id)
                                                            {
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
                                                }
                                                ArrangeAction::Size(
                                                    value,
                                                    is_width,
                                                    keep_aspect,
                                                ) => {
                                                    if !ids.is_empty() {
                                                        self.canvas.push_history(&self.graph);
                                                        let v = value.max(8.0);
                                                        for id in ids {
                                                            if let Some(node) =
                                                                self.graph.node_mut(id)
                                                            {
                                                                let flags = node
                                                                    .style
                                                                    .lock_flags
                                                                    .unwrap_or(0);
                                                                let lock_w =
                                                                    flags & LOCK_WIDTH != 0;
                                                                let lock_h =
                                                                    flags & LOCK_HEIGHT != 0;
                                                                let keep = keep_aspect
                                                                    || flags & LOCK_ASPECT != 0;
                                                                let old = node.size;
                                                                if is_width {
                                                                    if !lock_w {
                                                                        node.size.x = v;
                                                                        if keep
                                                                            && old.x > 0.0
                                                                        {
                                                                            node.size.y = (old.y
                                                                                * v
                                                                                / old.x)
                                                                                .max(8.0);
                                                                        }
                                                                    }
                                                                } else if !lock_h {
                                                                    node.size.y = v;
                                                                    if keep && old.y > 0.0 {
                                                                        node.size.x = (old.x * v
                                                                            / old.y)
                                                                            .max(8.0);
                                                                    }
                                                                }
                                                                // 锁定某一维时，等比约束下另一维也不能变。
                                                                if keep && (lock_w || lock_h) {
                                                                    node.size = old;
                                                                }
                                                            }
                                                        }
                                                    }
                                                }
                                                ArrangeAction::Position(value, is_x) => {
                                                    if !ids.is_empty() {
                                                        self.canvas.push_history(&self.graph);
                                                        for id in ids {
                                                            if let Some(node) =
                                                                self.graph.node_mut(id)
                                                            {
                                                                let flags = node
                                                                    .style
                                                                    .lock_flags
                                                                    .unwrap_or(0);
                                                                if is_x {
                                                                    if flags & LOCK_X == 0 {
                                                                        node.pos.x = value;
                                                                    }
                                                                } else if flags & LOCK_Y == 0 {
                                                                    node.pos.y = value;
                                                                }
                                                            }
                                                        }
                                                    }
                                                }
                                                ArrangeAction::EqualSize(mode) => {
                                                    if ids.len() >= 2 {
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
                                                        // 等角度：以主选中（ids 第一个）节点的旋转角为基准。
                                                        let rotation = ids.first().and_then(|id| {
                                                            self.graph.node(*id).map(|n| n.style.rotation)
                                                        });
                                                        self.canvas.push_history(&self.graph);
                                                        for id in ids {
                                                            if let Some(node) =
                                                                self.graph.node_mut(id)
                                                            {
                                                                let flags = node
                                                                    .style
                                                                    .lock_flags
                                                                    .unwrap_or(0);
                                                                match mode {
                                                                    0 => {
                                                                        if flags & LOCK_WIDTH == 0 {
                                                                            node.size.x = w;
                                                                        }
                                                                    }
                                                                    1 => {
                                                                        if flags & LOCK_HEIGHT == 0 {
                                                                            node.size.y = h;
                                                                        }
                                                                    }
                                                                    2 => {
                                                                        if flags & LOCK_WIDTH == 0 {
                                                                            node.size.x = w;
                                                                        }
                                                                        if flags & LOCK_HEIGHT == 0 {
                                                                            node.size.y = h;
                                                                        }
                                                                    }
                                                                    _ => {
                                                                        if flags & LOCK_ROTATION
                                                                            == 0
                                                                        {
                                                                            node.style.rotation =
                                                                                rotation.flatten();
                                                                        }
                                                                    }
                                                                }
                                                            }
                                                        }
                                                    }
                                                }
                                                ArrangeAction::SetSizeViewUnit(unit) => {
                                                    self.size_view_unit = unit.min(2);
                                                }
                                                ArrangeAction::SetSizeViewPrecision(prec) => {
                                                    self.size_view_precision = prec.min(2);
                                                }
                                                ArrangeAction::SetSizeRemember(remember) => {
                                                    self.size_remember = remember;
                                                }
                                                ArrangeAction::ToggleSizeAspect => {
                                                    self.size_lock_aspect = !self.size_lock_aspect;
                                                }
                                                ArrangeAction::Lock(bit, enabled) => {
                                                    self.canvas.push_history(&self.graph);
                                                    for id in ids {
                                                        if let Some(node) = self.graph.node_mut(id)
                                                        {
                                                            let mut flags =
                                                                node.style.lock_flags.unwrap_or(0);
                                                            if bit == LOCK_ALL {
                                                                if enabled {
                                                                    flags |= LOCK_ALL
                                                                        | LOCK_BASIC_MASK;
                                                                } else {
                                                                    flags &= !(LOCK_ALL
                                                                        | LOCK_BASIC_MASK);
                                                                }
                                                            } else if enabled {
                                                                flags |= bit;
                                                            } else {
                                                                flags &= !bit;
                                                                flags &= !LOCK_ALL;
                                                            }
                                                            node.style.lock_flags = Some(flags);
                                                        }
                                                    }
                                                }
                                                ArrangeAction::ReplaceShape {
                                                    shape,
                                                    glyph,
                                                    corner_radius,
                                                    square,
                                                } => {
                                                    self.canvas.push_history(&self.graph);
                                                    for id in ids {
                                                        if let Some(node) = self.graph.node_mut(id)
                                                        {
                                                            node.shape = shape;
                                                            // 参数化图形会覆盖 shape 绘制，替换时按选择重设。
                                                            node.glyph = glyph;
                                                            node.style.corner_radius =
                                                                corner_radius;
                                                            if square {
                                                                let side = node
                                                                    .size
                                                                    .x
                                                                    .min(node.size.y);
                                                                node.size = egui::vec2(side, side);
                                                            }
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    });
                            });
                        }
                        1 => {
                            let mut clicked = Vec::new();
                            let insert_size = egui::vec2(INSERT_BOX_W, INSERT_BOX_H);

                            // 这 9 项此前套在一个 ribbon_group 大盒子里，内部按钮被压小；
                            // 用户要求拆成独立小盒子，和后面一组一样逐个用 insert_size 渲染。
                            // 表格按用户要求移到插入页签最前面（原在第二组末尾）。
                            for kind in [
                                InsertKind::Table,
                                InsertKind::CodeBlock,
                                InsertKind::Latex,
                                InsertKind::Link,
                                InsertKind::Template,
                                InsertKind::Image,
                                InsertKind::Chart,
                                InsertKind::Timeline,
                                InsertKind::Map,
                                InsertKind::VectorText,
                                InsertKind::Comment,
                                InsertKind::Annotation,
                                InsertKind::VerticalText,
                            ] {
                                if kind == InsertKind::Chart {
                                    // 图表是下拉按钮：上半 line-chart-line 图标、下半「图表」，
                                    // 展开「图示图表 / 金融图表」两个选项。
                                    if let Some(choice) =
                                        chart_dropdown_button(ui, &mut self.icon_cache, insert_size)
                                    {
                                        match choice {
                                            ChartChoice::Diagram => {
                                                self.chart_dialog = Some(ChartDialogState::new(
                                                    markd_ui_architecture::ChartKind::Line,
                                                ));
                                            }
                                            ChartChoice::Financial => {
                                                self.finance_dialog = true;
                                            }
                                        }
                                    }
                                    continue;
                                }
                                let svg_icon = if kind == InsertKind::CodeBlock {
                                    // 代码块用 code-s-slash-line 矢量图（上半图标下半文字）。
                                    Some("arch:code-s-slash-line")
                                } else if kind == InsertKind::Table {
                                    // 表格用 layout-grid-2-line 矢量图（上半图标下半文字）。
                                    Some("arch:layout-grid-2-line")
                                } else if kind == InsertKind::Template {
                                    // 模板用 layout-2-line 矢量图（上半图标下半文字）。
                                    Some("arch:layout-2-line")
                                } else if kind == InsertKind::Latex {
                                    // 公式用 tex.svg 矢量图（上半图标下半文字）。
                                    Some("arch:tex")
                                } else if kind == InsertKind::Link {
                                    // 链接用 link-m.svg 矢量图（上半图标下半文字）。
                                    Some("arch:link-m")
                                } else if kind == InsertKind::Image {
                                    // 图片用 image-line.svg 矢量图（上半图标下半文字）。
                                    Some("arch:image-line")
                                } else if kind == InsertKind::Map {
                                    // 地图用 map-pin.svg 矢量图（上半图标下半文字）。
                                    Some("arch:map-pin")
                                } else if kind == InsertKind::Comment {
                                    // 评论用 message-3-line.svg 编译期嵌入矢量图。
                                    Some("arch:message-3-line")
                                } else {
                                    None
                                };
                                let clicked_button = if let Some(icon) = svg_icon {
                                    let label = if kind == InsertKind::Latex {
                                        "公式"
                                    } else {
                                        kind.label()
                                    };
                                    // 链接/图片按钮文字稍大一些（之前字形太小）。
                                    let font_size =
                                        if matches!(kind, InsertKind::Link | InsertKind::Image) {
                                            13.0
                                        } else {
                                            INSERT_FONT_SIZE
                                        };
                                    svg_ribbon_button_sized(
                                        ui,
                                        &mut self.icon_cache,
                                        icon,
                                        label,
                                        insert_size,
                                        true,
                                        font_size,
                                    )
                                } else {
                                    ribbon_button_sized(
                                        ui,
                                        kind.glyph(),
                                        kind.label(),
                                        insert_size,
                                        true,
                                    )
                                };
                                if clicked_button {
                                    clicked.push(kind);
                                }
                            }

                            for kind in [
                                InsertKind::Note,
                                InsertKind::Data,
                                InsertKind::Watermark,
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
                                if kind == InsertKind::Table {
                                    // 表格走专用弹窗：先输入行列数，确定后再创建节点。
                                    self.table_dialog = Some(Default::default());
                                } else if kind == InsertKind::Template {
                                    // 模板按钮弹模板选择窗（左分类 + 右示例卡片）。
                                    self.open_template_dialog();
                                } else if kind == InsertKind::Latex {
                                    // 公式按钮弹源码+预览窗。
                                    self.latex_dialog = Some(Default::default());
                                } else if kind == InsertKind::Link {
                                    // 链接按钮弹链接输入窗。
                                    self.link_dialog = Some(String::new());
                                } else if kind == InsertKind::CodeBlock {
                                    self.apply_insert(InsertKind::CodeBlock, "", None);
                                } else if kind == InsertKind::Image {
                                    // 弹出两个选项：上传本地图片（转 SVG 内嵌）/ 上传网络图片（图床）。
                                    self.image_menu_open = true;
                                    self.image_notice = None;
                                } else if kind == InsertKind::Map {
                                    // 地图按钮弹地图选择窗：世界 / 国家 / 中国省份 / 中国城市。
                                    self.map_dialog = Some(MapDialogState::new());
                                } else if kind == InsertKind::Timeline {
                                    // 时间线按钮弹模板选择窗：水平 / 垂直各 4 套现成模板。
                                    self.timeline_dialog = Some(TimelineDialogState::default());
                                } else if kind == InsertKind::VectorText {
                                    // 矢量文本按钮弹编辑窗：输入文字并设置字体/字号/字形。
                                    self.vector_text_dialog =
                                        Some(VectorTextDialogState::default());
                                } else if kind == InsertKind::Comment {
                                    // 评论：给当前选中的节点打开评论弹窗。
                                    self.open_comment_dialog_for_selection();
                                } else if kind == InsertKind::Annotation {
                                    // 注释：给当前选中的节点打开富文本注释弹窗。
                                    self.open_annotation_dialog_for_selection();
                                } else if kind == InsertKind::VerticalText {
                                    // 竖排文本按钮弹编辑窗：输入文字并设置字体/字号/字形。
                                    self.vertical_text_dialog =
                                        Some(VerticalTextDialogState::default());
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
                            // 一键美化：下拉提供 一键美化 / 一键调整布局 / 批量替换颜色 / 一键整理。
                            if let Some(action) = beautify_dropdown_button(
                                ui,
                                egui::vec2(RIBBON_BOX_W, RIBBON_BOX_H),
                            ) {
                                match action {
                                    BeautifyAction::Beautify => {
                                        let _ = self.apply_beautify();
                                    }
                                    BeautifyAction::AdjustLayout => {
                                        let _ = self.apply_quick_layout();
                                    }
                                    BeautifyAction::ReplaceColor => {
                                        self.open_replace_color_dialog(style);
                                    }
                                    BeautifyAction::Tidy => {
                                        let _ = self.apply_tidy_up();
                                    }
                                }
                            }
                            // 主题样式：下拉列表预览并选择内置主题。
                            let current_theme = self.graph.theme_id().map(str::to_string);
                            if let Some(pick) = theme_picker_button(
                                ui,
                                current_theme.as_deref(),
                                style,
                                &mut self.theme_category,
                                egui::vec2(66.0, RIBBON_BOX_H),
                            ) {
                                self.apply_theme_pick(pick);
                            }
                            // 右侧三个占位功能按钮：颜色 / 连接线 / 文本，暂未实现。
                            if ribbon_button(ui, "theme-color", "颜色", true) {
                                self.image_notice = Some("颜色设置暂未实现".to_string());
                            }
                            if ribbon_button(ui, "theme-line", "连接线", true) {
                                self.image_notice = Some("连接线设置暂未实现".to_string());
                            }
                            if ribbon_button(ui, "theme-text", "文本", true) {
                                self.image_notice = Some("文本设置暂未实现".to_string());
                            }
                            // 跳线样式：下拉选择跳线逻辑与交点样式。
                            if let Some(choice) = jump_dropdown_button(
                                ui,
                                self.graph.jump_logic(),
                                self.graph.jump_style(),
                                egui::vec2(RIBBON_BOX_W, RIBBON_BOX_H),
                            ) {
                                self.canvas.push_history(&self.graph);
                                match choice {
                                    JumpChoice::Logic(logic) => {
                                        self.graph.set_jump_logic(logic);
                                        self.image_notice =
                                            Some(format!("跳线逻辑：{}", logic.label()));
                                    }
                                    JumpChoice::Style(style) => {
                                        self.graph.set_jump_style(style);
                                        self.image_notice =
                                            Some(format!("交点样式：{}", style.label()));
                                    }
                                }
                            }
                        }
                        3 => {
                            // 画布页：画布大小 / 背景颜色 / 显示网格 / 网格大小 /
                            // 显示跨线 / 显示打印分隔线 / 水印设置 / 风格配色。
                            if ribbon_button(ui, "canvas-size", "画布大小", true) {
                                self.open_canvas_size_dialog();
                            }
                            if let Some(pick) = canvas_background_button(
                                ui,
                                self.canvas.background_color,
                                style,
                                egui::vec2(RIBBON_BOX_W, RIBBON_BOX_H),
                            ) {
                                match pick {
                                    BgPick::Themed => {
                                        self.canvas.background_color = None;
                                        self.image_notice =
                                            Some("背景颜色：跟随主题".to_string());
                                    }
                                    BgPick::Color(color) => {
                                        self.canvas.background_color = Some(color);
                                        self.image_notice = Some(format!(
                                            "背景颜色：#{:02X}{:02X}{:02X}",
                                            color.r(),
                                            color.g(),
                                            color.b()
                                        ));
                                    }
                                }
                            }
                            if ribbon_toggle_button(
                                ui,
                                "canvas-grid",
                                "显示网格",
                                true,
                                self.canvas.show_grid,
                            ) {
                                self.canvas.show_grid = !self.canvas.show_grid;
                                self.image_notice = Some(
                                    if self.canvas.show_grid {
                                        "已显示网格"
                                    } else {
                                        "已隐藏网格"
                                    }
                                    .to_string(),
                                );
                            }
                            if let Some(step) = canvas_grid_size_button(
                                ui,
                                self.canvas.grid_step,
                                egui::vec2(RIBBON_BOX_W, RIBBON_BOX_H),
                            ) {
                                self.canvas.grid_step = step;
                                self.image_notice = Some(format!("网格大小：{step:.0} px"));
                            }
                            let cross_on = !matches!(
                                self.graph.jump_logic(),
                                markd_ui_architecture::JumpLogic::None
                            );
                            if ribbon_toggle_button(
                                ui,
                                "canvas-cross",
                                "显示跨线",
                                true,
                                cross_on,
                            ) {
                                self.canvas.push_history(&self.graph);
                                if cross_on {
                                    self.graph.set_jump_logic(
                                        markd_ui_architecture::JumpLogic::None,
                                    );
                                    self.image_notice = Some("已隐藏跨线".to_string());
                                } else {
                                    self.graph.set_jump_logic(
                                        markd_ui_architecture::JumpLogic::Earlier,
                                    );
                                    self.image_notice =
                                        Some("已显示跨线（先添加的线跨过）".to_string());
                                }
                            }
                            if ribbon_toggle_button(
                                ui,
                                "canvas-print",
                                "显示打印分隔线",
                                true,
                                self.canvas.show_print_breaks,
                            ) {
                                self.canvas.show_print_breaks = !self.canvas.show_print_breaks;
                                self.image_notice = Some(
                                    if self.canvas.show_print_breaks {
                                        "已显示打印分隔线"
                                    } else {
                                        "已隐藏打印分隔线"
                                    }
                                    .to_string(),
                                );
                            }
                            if ribbon_button(ui, "canvas-watermark", "水印设置", true) {
                                self.open_canvas_watermark_dialog();
                            }
                            let current_theme = self.graph.theme_id().map(str::to_string);
                            if let Some(pick) = palette_picker_button(
                                ui,
                                current_theme.as_deref(),
                                style,
                                &mut self.theme_category,
                                egui::vec2(RIBBON_BOX_W, RIBBON_BOX_H),
                            ) {
                                self.apply_theme_pick(pick);
                            }
                        }
                        4 => {
                            // 导出页：PNG / JPG / POS文件 / VISIO文件 / Word / PPT /
                            // HTML / 高清PDF / SVG / 导出所选图形 / 高清PNG。
                            let has_selection =
                                has_export_selection(&self.canvas, &self.graph);
                            for kind in ExportKind::ALL {
                                let enabled = kind != ExportKind::Selection || has_selection;
                                if ribbon_button(ui, kind.glyph(), kind.label(), enabled) {
                                    self.open_export_dialog(kind);
                                }
                            }
                        }
                        _ => {}
                    }
                },
            );
        });
        // 图片菜单：点击图片按钮后弹出两个选项。
        // 用局部变量收集选择，避免闭包内借用 self。
        let mut pick_local = false;
        let mut pick_network = false;
        if self.image_menu_open {
            let mut open = self.image_menu_open;
            egui::Window::new("插入图片")
                .id(egui::Id::NULL.with("arch_image_menu"))
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .default_size(egui::vec2(360.0, 160.0))
                .show(ui.ctx(), |ui| {
                    // 引导用户优先用图床：本地转 SVG 对照片失真严重、体积也大。
                    ui.label(
                        egui::RichText::new("推荐：上传到图床，画质不失真、单文件分享更轻")
                            .size(style.font_size * 0.95)
                            .color(style.text.gamma_multiply(0.7)),
                    );
                    ui.add_space(6.0);
                    if ui
                        .add_sized(
                            egui::vec2(340.0, 30.0),
                            egui::Button::new(
                                egui::RichText::new("上传网络图片（推荐）").size(style.font_size),
                            ),
                        )
                        .clicked()
                    {
                        pick_network = true;
                    }
                    ui.add_space(4.0);
                    if ui
                        .add_sized(
                            egui::vec2(340.0, 30.0),
                            egui::Button::new(
                                egui::RichText::new("上传本地图片").size(style.font_size * 0.95),
                            ),
                        )
                        .clicked()
                    {
                        pick_local = true;
                    }
                    ui.label(
                        egui::RichText::new("本地图片会转成 SVG，照片类可能失真、体积变大")
                            .size(style.font_size * 0.85)
                            .color(style.text.gamma_multiply(0.7)),
                    );
                });
            self.image_menu_open = open;
        }
        if pick_local {
            self.image_menu_open = false;
            if let Some(path) = rfd::FileDialog::new()
                .set_title("选择本地图片")
                .add_filter("图片", &["png", "jpg", "jpeg", "gif", "webp"])
                .pick_file()
            {
                match std::fs::read(&path) {
                    Ok(bytes) => {
                        self.image_task = Some(markd_ui_architecture::start_svg_convert(bytes));
                        self.image_notice = None;
                    }
                    Err(err) => self.image_notice = Some(format!("读取图片失败：{err}")),
                }
            }
        }
        if pick_network {
            self.image_menu_open = false;
            if let Some(path) = rfd::FileDialog::new()
                .set_title("选择要上传到图床的图片")
                .add_filter("图片", &["png", "jpg", "jpeg", "gif", "webp"])
                .pick_file()
            {
                self.start_network_image_upload(&path, config);
            }
        }

        // 后台 SVG 矢量化（本地图片）：每帧轮询，完成即插入节点。
        let task = self.image_task.take();
        if let Some(task) = task {
            match task.take_result() {
                Some(Ok((svg, aspect))) => {
                    let uri = markd_ui_architecture::svg_to_data_uri(&svg);
                    self.canvas
                        .add_image_at_center(&mut self.graph, uri, aspect);
                    self.image_notice = None;
                }
                Some(Err(err)) => self.image_notice = Some(err),
                None => {
                    let p = task.progress();
                    ui.horizontal(|ui| {
                        ui.label("图片矢量化中…");
                        ui.add(
                            egui::ProgressBar::new(p)
                                .show_percentage()
                                .desired_width(180.0),
                        );
                    });
                    ui.ctx().request_repaint();
                    self.image_task = Some(task);
                }
            }
        }

        // 后台图床上传（网络图片）：每帧轮询，完成即插入网络图片节点。
        let upload = self.image_upload_task.take();
        if let Some(upload) = upload {
            match upload.take_result() {
                Some(Ok(url)) => {
                    // 图床 URL 不含宽高比信息，给默认比例；渲染时按图片实际比例显示。
                    self.canvas
                        .add_image_at_center(&mut self.graph, url.clone(), 0.6);
                    self.image_notice = None;
                }
                Some(Err(err)) => self.image_notice = Some(err),
                None => {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label("正在上传图片到图床…");
                    });
                    ui.ctx().request_repaint();
                    self.image_upload_task = Some(upload);
                }
            }
        }
    }

    /// 架构图轻提示：右下/底部居中的深色胶囊浮层，停留 1.5 秒后自动淡出消失。
    /// 不占布局、不挡鼠标，新消息到来时重新计时。
    pub(crate) fn draw_notice_toast(&mut self, ctx: &egui::Context, anchor: egui::Rect) {
        const HOLD_SECS: f64 = 1.5;
        const FADE_SECS: f64 = 0.25;
        let now = ctx.input(|i| i.time);
        if self.image_notice.is_none() {
            self.notice_seen = None;
            self.notice_at = None;
            return;
        }
        let text = self.image_notice.clone().unwrap_or_default();
        if self.notice_seen.as_deref() != Some(text.as_str()) || self.notice_at.is_none() {
            self.notice_seen = Some(text.clone());
            self.notice_at = Some(now);
        }
        let started = self.notice_at.unwrap_or(now);
        let elapsed = now - started;
        if elapsed >= HOLD_SECS {
            self.image_notice = None;
            self.notice_seen = None;
            self.notice_at = None;
            ctx.request_repaint();
            return;
        }
        // 末尾 FADE_SECS 内线性淡出，期间逐帧重绘保证动画顺滑。
        let alpha = ((HOLD_SECS - elapsed) / FADE_SECS).clamp(0.0, 1.0) as f32;
        ctx.request_repaint_after(std::time::Duration::from_millis(16));
        let fade = |c: egui::Color32| -> egui::Color32 {
            egui::Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), (c.a() as f32 * alpha) as u8)
        };
        // 直接画在 Foreground 图层上：不参与布局、不挡鼠标，也不会因嵌套 Area 被丢弃。
        let font = egui::FontId::proportional(13.5);
        let text_color = fade(egui::Color32::from_rgb(250, 250, 250));
        let galley = ctx.fonts_mut(|f| f.layout_no_wrap(text.clone(), font, text_color));
        let pad = egui::vec2(16.0, 9.0);
        let size = galley.size() + pad * 2.0;
        let center = egui::pos2(anchor.center().x, anchor.bottom() - 64.0 - size.y * 0.5);
        let rect = egui::Rect::from_center_size(center, size);
        let painter = ctx.layer_painter(egui::LayerId::new(
            egui::Order::Foreground,
            egui::Id::unique(("arch_notice_toast", self.open_seq)),
        ));
        // 柔和投影 + 深色底 + 细描边
        painter.rect_filled(
            rect.translate(egui::vec2(0.0, 3.0)).expand(2.0),
            egui::CornerRadius::same(10),
            fade(egui::Color32::from_rgba_unmultiplied(0, 0, 0, 60)),
        );
        painter.rect_filled(
            rect,
            egui::CornerRadius::same(8),
            fade(egui::Color32::from_rgba_unmultiplied(38, 38, 38, 238)),
        );
        painter.rect_stroke(
            rect,
            egui::CornerRadius::same(8),
            egui::Stroke::new(
                1.0,
                fade(egui::Color32::from_rgba_unmultiplied(255, 255, 255, 28)),
            ),
            egui::StrokeKind::Inside,
        );
        painter.galley(rect.left_top() + pad, galley, text_color);
    }

    /// 启动后台图床上传（网络图片选项）：先检查配置，未配置则提示去设置。
    fn start_network_image_upload(
        &mut self,
        path: &std::path::Path,
        config: &crate::workspace::Config,
    ) {
        use crate::image_host;
        let host_cfg = match validate_network_host(config) {
            Ok(cfg) => cfg,
            Err(msg) => {
                self.image_notice = Some(msg);
                return;
            }
        };
        let name = path
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "image.png".to_string());
        let bytes = match std::fs::read(path) {
            Ok(b) => b,
            Err(e) => {
                self.image_notice = Some(format!("读取图片失败：{e}"));
                return;
            }
        };
        let job = ImageUploadJob {
            busy: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true)),
            result: std::sync::Arc::new(std::sync::Mutex::new(None)),
        };
        let busy = job.busy.clone();
        let result = job.result.clone();
        std::thread::spawn(move || {
            let outcome = image_host::upload_with_retry(&host_cfg, &name, &bytes);
            if let Ok(mut slot) = result.lock() {
                *slot = Some(outcome);
            }
            busy.store(false, std::sync::atomic::Ordering::Relaxed);
        });
        self.image_upload_task = Some(job);
        self.image_notice = None;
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
