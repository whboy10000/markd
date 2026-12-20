use super::*;

impl ArchitectureDialog {
    /// 打开已有地图节点的「更换地图」弹窗（双击地图节点 / 右键「更换地图」）。
    pub(crate) fn open_map_editor(&mut self, id: markd_ui_architecture::NodeId) {
        let Some(map) = self
            .graph
            .node(id)
            .and_then(|node| node.map.as_ref())
            .cloned()
        else {
            return;
        };
        self.canvas.clear_selection();
        self.canvas.selected = Some(id);
        self.map_dialog = Some(MapDialogState::from_node(id, &map));
    }

    /// 地图选择弹窗：左侧分类，右侧选项网格，底部预览 +「插入」「取消」。
    pub(crate) fn draw_map_modal(
        &mut self,
        ctx: &egui::Context,
        style: &markd_ui_architecture::ArchitectureStyle,
    ) {
        let Some(mut state) = self.map_dialog.take() else {
            return;
        };
        let mut window_open = true;
        let mut confirm = false;
        let mut cancel = false;
        let title = if state.node.is_some() {
            "更换地图"
        } else {
            "插入地图"
        };
        let accent = egui::Color32::from_rgb(0x2F, 0x7D, 0xF6);

        egui::Window::new(title)
            .id(egui::Id::NULL.with("markd_architecture_map"))
            .open(&mut window_open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .fixed_size(egui::vec2(780.0, 500.0))
            .show(ctx, |ui| {
                // 确保当前分类的选中项有效。
                let entries = markd_ui_architecture::map_catalog(state.category);
                if !state
                    .selected
                    .as_deref()
                    .is_some_and(|id| entries.iter().any(|e| e.id == id))
                {
                    state.selected = entries.first().map(|e| e.id.clone());
                }

                ui.horizontal(|ui| {
                    // 左侧分类。
                    ui.vertical(|ui| {
                        ui.set_width(118.0);
                        ui.spacing_mut().item_spacing.y = 4.0;
                        for cat in markd_ui_architecture::MapCategory::ALL {
                            let active = cat == state.category;
                            let text = egui::RichText::new(cat.label()).size(13.5);
                            let button = if active {
                                egui::Button::new(text.strong())
                                    .fill(accent.gamma_multiply(0.22))
                                    .stroke(egui::Stroke::new(1.0, accent))
                            } else {
                                egui::Button::new(text)
                            };
                            let resp = ui.add(button.min_size(egui::vec2(112.0, 34.0)));
                            if resp.clicked() {
                                state.category = cat;
                                state.selected = markd_ui_architecture::map_catalog(cat)
                                    .first()
                                    .map(|e| e.id.clone());
                            }
                        }
                    });

                    ui.separator();

                    // 右侧选项网格。
                    ui.vertical(|ui| {
                        let grid_h = 292.0;
                        egui::ScrollArea::vertical()
                            .id_salt("arch_map_options_scroll")
                            .max_height(grid_h)
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                ui.spacing_mut().item_spacing = egui::vec2(8.0, 8.0);
                                ui.horizontal_wrapped(|ui| {
                                    for entry in entries {
                                        let selected =
                                            state.selected.as_deref() == Some(entry.id.as_str());
                                        let text = egui::RichText::new(&entry.name).size(13.0);
                                        let button = if selected {
                                            egui::Button::new(text.strong())
                                                .fill(accent.gamma_multiply(0.20))
                                                .stroke(egui::Stroke::new(1.5, accent))
                                        } else {
                                            egui::Button::new(text)
                                        };
                                        let resp = ui.add(
                                            button.min_size(egui::vec2(112.0, 32.0)).truncate(),
                                        );
                                        if resp.clicked() {
                                            state.selected = Some(entry.id.clone());
                                        }
                                        if resp.double_clicked() {
                                            state.selected = Some(entry.id.clone());
                                            confirm = true;
                                        }
                                    }
                                });
                            });
                    });
                });

                ui.separator();

                // 底部：左侧实时预览，右侧已选名称与操作按钮。
                let preview_w = 240.0;
                let preview_h = 100.0;
                ui.horizontal(|ui| {
                    let (preview_rect, _) = ui.allocate_exact_size(
                        egui::vec2(preview_w, preview_h),
                        egui::Sense::hover(),
                    );
                    let painter = ui.painter_at(preview_rect);
                    painter.rect_filled(
                        preview_rect,
                        4.0,
                        markd_ui_architecture::chart_surface(style),
                    );
                    painter.rect_stroke(
                        preview_rect,
                        4.0,
                        egui::Stroke::new(1.0, style.line),
                        egui::StrokeKind::Inside,
                    );
                    if let Some(id) = state.selected.as_deref() {
                        let inner = preview_rect.shrink(6.0);
                        for shape in markd_ui_architecture::map_shapes(id, inner, style, 0.55) {
                            shape.paint(&painter);
                        }
                    }
                    ui.add_space(12.0);
                    ui.vertical(|ui| {
                        ui.set_height(preview_h);
                        ui.label(
                            egui::RichText::new(
                                state
                                    .selected
                                    .as_deref()
                                    .map(markd_ui_architecture::map_display_name)
                                    .unwrap_or_else(|| "未选择".to_string()),
                            )
                            .strong(),
                        );
                        ui.label(
                            egui::RichText::new("纯 Rust 原生矢量轮廓，插入后可拖动缩放")
                                .small()
                                .color(style.line),
                        );
                        ui.with_layout(egui::Layout::bottom_up(egui::Align::RIGHT), |ui| {
                            ui.horizontal(|ui| {
                                let can_insert = state.selected.is_some();
                                if ui
                                    .add_enabled(
                                        can_insert,
                                        egui::Button::new(
                                            egui::RichText::new("插入").color(egui::Color32::WHITE),
                                        )
                                        .fill(accent),
                                    )
                                    .clicked()
                                {
                                    confirm = true;
                                }
                                if ui.button("取消").clicked() {
                                    cancel = true;
                                }
                            });
                        });
                    });
                });
            });

        if confirm {
            if let Some(id) = state.selected.clone() {
                match state.node {
                    Some(node_id) => {
                        if self.graph.node(node_id).is_some() {
                            self.canvas.push_history(&self.graph);
                            if let Some(node) = self.graph.node_mut(node_id) {
                                node.map = Some(markd_ui_architecture::ArchMap::new(id.clone()));
                                let (w, h) = markd_ui_architecture::map_node_size(&id);
                                node.size = egui::vec2(w, h);
                            }
                        }
                    }
                    None => {
                        self.canvas.add_map_at_center(&mut self.graph, &id);
                        self.canvas.take_map_edit_request();
                    }
                }
            }
        } else if !cancel && window_open {
            self.map_dialog = Some(state);
        }
    }
}
