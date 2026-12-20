use super::*;

impl ArchitectureDialog {
    /// 打开已有图表节点的编辑弹窗（双击图表节点 / 右键「编辑图表」/ 抽屉按钮）。
    pub(crate) fn open_chart_editor(&mut self, id: markd_ui_architecture::NodeId) {
        let Some(chart) = self
            .graph
            .node(id)
            .and_then(|node| node.chart.as_ref())
            .cloned()
        else {
            return;
        };
        self.canvas.clear_selection();
        self.canvas.selected = Some(id);
        self.chart_dialog = Some(ChartDialogState::from_node(id, &chart));
    }

    /// 图表编辑弹窗：左侧选类型、改标题与数据，右侧实时预览（与画布/导出共用 chart_shapes）。
    pub(crate) fn draw_chart_modal(
        &mut self,
        ctx: &egui::Context,
        style: &markd_ui_architecture::ArchitectureStyle,
    ) {
        let Some(mut state) = self.chart_dialog.take() else {
            return;
        };
        let mut window_open = true;
        let mut confirm = false;
        let mut cancel = false;
        let title = if state.node.is_some() {
            "编辑图表"
        } else {
            "插入图表"
        };
        egui::Window::new(title)
            .id(egui::Id::NULL.with("markd_architecture_chart"))
            .open(&mut window_open)
            .collapsible(false)
            .resizable(false)
            .default_size(egui::vec2(820.0, 430.0))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    // 左列：类型 / 标题 / 数据。
                    ui.vertical(|ui| {
                        ui.set_width(330.0);
                        ui.horizontal(|ui| {
                            ui.label("图表类型");
                            let before = state.kind;
                            egui::ComboBox::from_id_salt("arch_chart_kind")
                                .selected_text(state.kind.label())
                                .width(180.0)
                                .show_ui(ui, |ui| {
                                    for kind in markd_ui_architecture::ChartKind::ALL {
                                        ui.selectable_value(&mut state.kind, kind, kind.label());
                                    }
                                });
                            if state.kind != before {
                                // 切换类型时填入该类型的示例标题与数据，便于立即看到效果。
                                state.title = state.kind.default_title().to_string();
                                state.data = state.kind.default_data().to_string();
                            }
                        });
                        ui.horizontal(|ui| {
                            ui.label("标题");
                            ui.add(
                                egui::TextEdit::singleline(&mut state.title)
                                    .desired_width(250.0)
                                    .hint_text("留空则不显示标题"),
                            );
                        });
                        ui.separator();
                        ui.label("数据");
                        egui::ScrollArea::vertical()
                            .id_salt("arch_chart_data_scroll")
                            .max_height(240.0)
                            .show(ui, |ui| {
                                ui.add(
                                    egui::TextEdit::multiline(&mut state.data)
                                        .desired_width(f32::INFINITY)
                                        .desired_rows(12)
                                        .font(egui::TextStyle::Monospace),
                                );
                            });
                        ui.add_space(4.0);
                        ui.label(
                            egui::RichText::new(state.kind.data_hint())
                                .small()
                                .color(style.line),
                        );
                        ui.horizontal(|ui| {
                            if ui.button("恢复示例数据").clicked() {
                                state.title = state.kind.default_title().to_string();
                                state.data = state.kind.default_data().to_string();
                            }
                        });
                    });

                    ui.separator();

                    // 右列：实时预览。
                    ui.vertical(|ui| {
                        ui.label("预览");
                        let size = egui::vec2(420.0, 280.0);
                        let (preview_rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
                        let painter = ui.painter_at(preview_rect);
                        painter.rect_filled(
                            preview_rect,
                            style.corner_radius,
                            markd_ui_architecture::chart_surface(style),
                        );
                        painter.rect_stroke(
                            preview_rect,
                            style.corner_radius,
                            egui::Stroke::new(1.5, style.text),
                            egui::StrokeKind::Inside,
                        );
                        let chart = state.to_chart();
                        for shape in
                            markd_ui_architecture::chart_shapes(&chart, preview_rect, style, 1.0)
                        {
                            shape.paint(&painter);
                        }
                    });
                });

                ui.separator();
                ui.horizontal(|ui| {
                    if ui.button("取消").clicked() {
                        cancel = true;
                    }
                    if ui.button("确定").clicked() {
                        confirm = true;
                    }
                    if state.node.is_none() {
                        ui.label(
                            egui::RichText::new("确定后将插入到画布中央，可拖动缩放")
                                .small()
                                .color(style.line),
                        );
                    }
                });
            });

        if confirm {
            let chart = state.to_chart();
            match state.node {
                Some(id) => {
                    if self.graph.node(id).is_some() {
                        self.canvas.push_history(&self.graph);
                        if let Some(node) = self.graph.node_mut(id) {
                            node.chart = Some(chart);
                        }
                    }
                }
                None => {
                    self.canvas.add_chart_at_center(&mut self.graph, chart);
                    // 插入后不需要再自动弹出编辑窗。
                    self.canvas.take_chart_edit_request();
                }
            }
        } else if !cancel && window_open {
            self.chart_dialog = Some(state);
        }
    }
}

impl ArchitectureDialog {
    /// 金融图表模板选择弹窗：列出 K线、OHLC、Heikin-Ashi、Renko 与常用技术指标模板，
    /// 点击任意模板后打开图表弹窗并预填该模板的标题/示例数据，可继续改数据再插入。
    pub(crate) fn draw_finance_modal(
        &mut self,
        ctx: &egui::Context,
        style: &markd_ui_architecture::ArchitectureStyle,
    ) {
        if !self.finance_dialog {
            return;
        }
        let mut window_open = true;
        let mut cancel = false;
        let mut picked = None;
        egui::Window::new("金融图表模板")
            .id(egui::Id::NULL.with("markd_architecture_finance"))
            .open(&mut window_open)
            .collapsible(false)
            .resizable(false)
            .default_size(egui::vec2(520.0, 460.0))
            .show(ctx, |ui| {
                ui.label(
                    egui::RichText::new(
                        "金融级常用图表（纯 Rust 原生绘制，支持源码往返与 SVG/PNG 导出）",
                    )
                    .small()
                    .color(style.line),
                );
                ui.separator();
                egui::ScrollArea::vertical()
                    .id_salt("arch_finance_templates_scroll")
                    .max_height(380.0)
                    .show(ui, |ui| {
                        for template in markd_ui_architecture::FINANCIAL_TEMPLATES {
                            let resp = ui.add(
                                egui::Button::new(
                                    egui::RichText::new(format!(
                                        "{}   {}",
                                        template.name, template.summary
                                    ))
                                    .size(12.5),
                                )
                                .min_size(egui::vec2(ui.available_width(), 34.0)),
                            );
                            if resp.clicked() {
                                picked = Some(template.kind);
                            }
                        }
                    });
                ui.separator();
                ui.horizontal(|ui| {
                    if ui.button("取消").clicked() {
                        cancel = true;
                    }
                });
            });
        if let Some(kind) = picked {
            self.finance_dialog = false;
            self.chart_dialog = Some(ChartDialogState::new(kind));
        } else if !window_open || cancel {
            self.finance_dialog = false;
        }
    }
}
