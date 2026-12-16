use super::*;

impl ArchitectureDialog {
    /// 画布左侧的可折叠图形库；点击插入或拖到画布，状态写在 self.drag_preset。
    pub(crate) fn draw_shape_library(
        &mut self,
        ui: &mut egui::Ui,
        style: &markd_ui_architecture::ArchitectureStyle,
    ) {
        ui.label(
            egui::RichText::new("点击插入，或直接拖到画布指定位置")
                .small()
                .weak(),
        );
        ui.separator();
        egui::ScrollArea::vertical()
            .id_salt("architecture_library_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for category in shape_library(style) {
                    egui::CollapsingHeader::new(category.name)
                        .default_open(
                            category.name == "基础图形" || category.name == "Flowchart 流程图",
                        )
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing = egui::vec2(RIBBON_GAP, RIBBON_GAP);
                            ui.horizontal_wrapped(|ui| {
                                for item in category.items {
                                    let button = ui.add_sized(
                                        egui::vec2(34.0, 30.0),
                                        egui::Button::new("")
                                            .frame(false)
                                            .sense(egui::Sense::click_and_drag()),
                                    );
                                    draw_shape_icon(ui, button.rect, item.icon, item.stroke);
                                    let button = button.on_hover_text(format!(
                                        "{}（点击插入 / 拖到画布）",
                                        item.label
                                    ));
                                    if button.clicked() {
                                        self.canvas.add_preset_node(
                                            &mut self.graph,
                                            item.text,
                                            item.shape,
                                            item.size,
                                            preset_style(item),
                                        );
                                    }
                                    if button.drag_started() {
                                        self.drag_preset = Some(item);
                                    }
                                }
                            });
                        });
                }
            });
    }

    /// 标签下方的 Ribbon 功能行：图形化按钮 + 中文标签，和主工具栏同一视觉语言。
    pub(crate) fn insert_node(&mut self, text: &str, shape: markd_ui_architecture::NodeShape) {
        let line = text.trim().replace('\n', " ↵ ");
        self.canvas
            .add_node_at_center(&mut self.graph, line, shape);
    }

    pub(crate) fn apply_insert(
        &mut self,
        kind: InsertKind,
        text: &str,
        template: Option<markd_ui_architecture::TemplateKind>,
    ) {
        use markd_ui_architecture::{FrameKind, NodeShape};
        match kind {
            InsertKind::BlankPage => {
                self.canvas.push_history(&self.graph);
                self.graph = markd_ui_architecture::ArchitectureGraph::from_source("");
                self.canvas.clear_selection();
                self.canvas.reset_view();
                self.watermark.clear();
            }
            InsertKind::CodeBlock => {
                self.insert_node(text, NodeShape::Rect);
                let id = self.selected_style_nodes().first().copied();
                if let Some(id) = id
                    && let Some(node) = self.graph.node_mut(id)
                {
                    node.style.font_family = Some("等宽字体".to_string());
                    node.style.fill = Some(egui::Color32::from_rgb(0xF3, 0xF4, 0xF6));
                }
            }
            InsertKind::Latex => {
                self.insert_node(text, NodeShape::Rounded);
                let id = self.selected_style_nodes().first().copied();
                if let Some(id) = id
                    && let Some(node) = self.graph.node_mut(id)
                {
                    node.style.font_family = Some("衬线字体".to_string());
                    node.style.font_size = Some(18.0);
                }
            }
            InsertKind::Link => self.insert_node(text, NodeShape::Rounded),
            InsertKind::Template => {
                if let Some(template) = template {
                    self.canvas.apply_template(&mut self.graph, template);
                }
            }
            InsertKind::Image => {
                self.insert_node(text, NodeShape::Rect);
                let id = self.selected_style_nodes().first().copied();
                if let Some(id) = id
                    && let Some(node) = self.graph.node_mut(id)
                {
                    node.style.fill = Some(egui::Color32::from_rgb(0xEE, 0xF2, 0xFF));
                }
            }
            InsertKind::Mermaid => {
                let next = markd_ui_architecture::ArchitectureGraph::from_mermaid(text.trim());
                self.canvas.push_history(&self.graph);
                self.graph = next;
                self.canvas.clear_selection();
            }
            InsertKind::MindMap => {
                let source = mindmap_source(text);
                let next = markd_ui_architecture::ArchitectureGraph::from_source(&source);
                self.canvas.push_history(&self.graph);
                self.graph = next;
                self.canvas.clear_selection();
            }
            InsertKind::Chart => {
                self.insert_node(text, NodeShape::Cylinder);
                let id = self.selected_style_nodes().first().copied();
                if let Some(id) = id
                    && let Some(node) = self.graph.node_mut(id)
                {
                    node.style.fill = Some(egui::Color32::from_rgb(0xEC, 0xFE, 0xF7));
                }
            }
            InsertKind::Note => {
                self.canvas.add_frame_at_center(
                    &mut self.graph,
                    FrameKind::Sticky,
                    &text.trim().replace('\n', " ↵ "),
                );
            }
            InsertKind::Data => self.insert_node(text, NodeShape::Cylinder),
            InsertKind::Comment => {
                self.insert_node(text, NodeShape::Note);
                let id = self.selected_style_nodes().first().copied();
                if let Some(id) = id
                    && let Some(node) = self.graph.node_mut(id)
                {
                    node.style.fill = Some(egui::Color32::from_rgb(0xFF, 0xF7, 0xED));
                }
            }
            InsertKind::Timeline => {
                let next = markd_ui_architecture::ArchitectureGraph::from_source(&timeline_source(text));
                self.canvas.push_history(&self.graph);
                self.graph = next;
                self.canvas.clear_selection();
            }
            InsertKind::Map => {
                let next = markd_ui_architecture::ArchitectureGraph::from_source(&map_source(text));
                self.canvas.push_history(&self.graph);
                self.graph = next;
                self.canvas.clear_selection();
            }
            InsertKind::Table => {
                let table = format_table_text(text);
                let line_count = table.lines().count();
                let col_count = table
                    .lines()
                    .next()
                    .map(|line| line.split('|').count())
                    .unwrap_or(1);
                self.insert_node(&table, NodeShape::Rect);
                let id = self.selected_style_nodes().first().copied();
                if let Some(id) = id
                    && let Some(node) = self.graph.node_mut(id)
                {
                    node.size = egui::vec2(
                        (col_count as f32 * 76.0).max(168.0),
                        (line_count as f32 * 20.0 + 24.0).max(64.0),
                    );
                    node.style.font_family = Some("等宽字体".to_string());
                    node.style.font_size = Some(12.0);
                    node.style.fill = Some(egui::Color32::from_rgb(0xFF, 0xFF, 0xFF));
                }
            }
            InsertKind::Watermark => {
                self.watermark = text.trim().to_string();
            }
        }
        self.insert_kind = None;
    }

    pub(crate) fn draw_insert_modal(&mut self, ctx: &egui::Context) {
        let Some(kind) = self.insert_kind else {
            return;
        };
        let mut window_open = true;
        let mut close_window = false;
        let mut confirm = false;
        let mut text = self.insert_text.clone();
        let mut template = self.insert_template.unwrap_or(markd_ui_architecture::TemplateKind::Layered);
        egui::Window::new(format!("插入{}", kind.label()))
            .id(egui::Id::NULL.with("markd_architecture_insert"))
            .open(&mut window_open)
            .collapsible(false)
            .resizable(true)
            .default_size(egui::vec2(420.0, 300.0))
            .show(ctx, |ui| {
                if kind == InsertKind::Template {
                    ui.label("选择模板（替换当前图，可撤销）");
                    for item in markd_ui_architecture::TemplateKind::all() {
                        ui.radio_value(&mut template, item, item.label());
                    }
                } else {
                    ui.label(format!("{}内容", kind.label()));
                    ui.add_sized(
                        egui::vec2(ui.available_width(), 170.0),
                        egui::TextEdit::multiline(&mut text).desired_rows(8),
                    );
                }
                ui.separator();
                ui.horizontal(|ui| {
                    if ui.button("取消").clicked() {
                        close_window = true;
                    }
                    if ui.button("插入").clicked() {
                        confirm = true;
                    }
                });
            });
        if close_window {
            window_open = false;
        }
        if confirm {
            self.insert_text = text;
            self.insert_template = Some(template);
            let applied = self.insert_text.clone();
            self.apply_insert(kind, &applied, Some(template));
        } else if !window_open {
            self.insert_kind = None;
        }
    }
}
