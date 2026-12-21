use super::*;

impl ArchitectureDialog {
    /// 拖入浮层：缓动跟随指针，带抬起缩放与柔和投影，跨侧栏/画布都在最上层显示。
    pub(crate) fn draw_drag_overlay(&mut self, ctx: &egui::Context) {
        let Some(item) = self.drag_preset else {
            return;
        };
        let ptr = ctx.input(|i| i.pointer.hover_pos());
        let pos = ptr
            .or(self.canvas.ghost_eased_pos)
            .unwrap_or_else(|| ctx.content_rect().center());
        let lift = self.canvas.ghost_lift;
        let size = item.size * (1.0 + 0.08 * lift);
        let rect = egui::Rect::from_center_size(pos + egui::vec2(0.0, -6.0 * lift), size);

        let layer = egui::LayerId::new(
            egui::Order::Foreground,
            egui::Id::NULL.with("arch_drag_overlay"),
        );
        let painter = ctx.layer_painter(layer);
        // 柔和投影：随抬起进度加深、下移。
        if lift > 0.01 {
            let shadow = egui::Rect::from_center_size(
                rect.center() + egui::vec2(4.0 * lift, 12.0 * lift),
                size * (0.9 + 0.05 * lift),
            );
            painter.rect_filled(
                shadow,
                5.0,
                egui::Color32::from_rgba_unmultiplied(20, 28, 45, (40.0 * lift) as u8),
            );
        }
        let ghost = markd_ui_architecture::NodeGhost {
            shape: item.shape,
            glyph: item.glyph,
            size,
            style: preset_style(item),
        };
        ghost.paint(&painter, rect, 0.7 + 0.25 * lift);
        // BPMN 图标的拖拽预览：在图集里取同一张纹理，保持与落点后一致。
        if let Some(name) = item.bpmn {
            self.icon_cache.bpmn.paint_fit(
                ctx,
                &painter,
                rect.shrink(10.0),
                name,
                item.stroke.gamma_multiply(0.7 + 0.25 * lift),
            );
        }
        // 数据可视化图表的拖拽预览：多色 SVG。
        if let Some(name) = item.dataviz {
            self.icon_cache
                .dataviz
                .paint_fit(ctx, &painter, rect.shrink(10.0), name);
        }
    }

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
                let force_smart_open = self.library_force_smart_open;
                for category in shape_library(style) {
                    let force_open = if force_smart_open && category.name == "智能图形" {
                        Some(true)
                    } else {
                        None
                    };
                    egui::CollapsingHeader::new(category.name)
                        .default_open(
                            category.name == "基本图形形状" || category.name == "基本流程图形状",
                        )
                        .open(force_open)
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing = egui::vec2(RIBBON_GAP, RIBBON_GAP);
                            ui.horizontal_wrapped(|ui| {
                                for item in category.items {
                                    // 图形库所有分类统一缩略图尺寸（与 BPMN 一致）。
                                    let button = ui.add_sized(
                                        egui::vec2(52.0, 48.0),
                                        egui::Button::new("")
                                            .frame(false)
                                            .sense(egui::Sense::click_and_drag()),
                                    );
                                    if let Some(name) = item.bpmn {
                                        // BPMN 图标走编译期图集：一次纹理上传，之后只是 UV 采样。
                                        // shrink(6) → 40×36 区域，paint_fit 取正方形边长 36。
                                        let painter = ui.painter();
                                        self.icon_cache.bpmn.paint_fit(
                                            ui.ctx(),
                                            painter,
                                            button.rect.shrink(6.0),
                                            name,
                                            item.stroke,
                                        );
                                    } else if let Some(name) = item.dataviz {
                                        // 数据可视化图表：多色 SVG，按内容铺满小格。
                                        let painter = ui.painter();
                                        self.icon_cache.dataviz.paint_fit(
                                            ui.ctx(),
                                            painter,
                                            button.rect.shrink(3.0),
                                            name,
                                        );
                                    } else {
                                        // draw_shape_icon 内部还会 shrink(4)，这里先 shrink(2)，
                                        // 等效 40×36 可用区域，与 BPMN 路径绘制尺寸一致。
                                        draw_shape_icon(
                                            ui,
                                            button.rect.shrink(2.0),
                                            item.icon,
                                            item.stroke,
                                        );
                                    }
                                    let button = button.on_hover_text(format!(
                                        "{}（点击插入 / 拖到画布）",
                                        item.label
                                    ));
                                    if button.clicked() {
                                        if let Some(name) = item.bpmn {
                                            self.canvas.add_bpmn_preset_node(
                                                &mut self.graph,
                                                item.text,
                                                item.shape,
                                                item.size,
                                                preset_style(item),
                                                name,
                                            );
                                        } else if let Some(name) = item.dataviz {
                                            self.canvas.add_dataviz_preset_node(
                                                &mut self.graph,
                                                item.text,
                                                item.shape,
                                                item.size,
                                                preset_style(item),
                                                name,
                                            );
                                        } else {
                                            self.canvas.add_preset_node(
                                                &mut self.graph,
                                                item.text,
                                                item.shape,
                                                item.size,
                                                preset_style(item),
                                                item.glyph,
                                            );
                                        }
                                    }
                                    if button.drag_started() {
                                        self.drag_preset = Some(item);
                                    }
                                }
                            });
                        });
                }
            });
        self.library_force_smart_open = false;
    }

    /// 标签下方的 Ribbon 功能行：图形化按钮 + 中文标签，和主工具栏同一视觉语言。
    pub(crate) fn insert_node(&mut self, text: &str, shape: markd_ui_architecture::NodeShape) {
        let line = text.trim().replace('\n', " ↵ ");
        self.canvas.add_node_at_center(&mut self.graph, line, shape);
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
                let _ = text;
                self.canvas.add_code_node_at_center(
                    &mut self.graph,
                    &markd_ui_architecture::ArchitectureStyle::default(),
                );
            }
            InsertKind::Latex => {
                // 公式节点：源码存入 formula 字段，由画布用 RaTeX 原生渲染，不再显示 $$...$$ 源码。
                let source = markd_ui_architecture::clean_latex_source(text);
                if !source.is_empty() {
                    self.canvas.add_formula_at_center(&mut self.graph, &source);
                }
            }
            InsertKind::Link => {
                // 插入为带链接元数据的超链接节点：单击画布上的节点即用浏览器打开。
                let url = markd_ui_architecture::normalize_link_url(text);
                if !url.is_empty() {
                    self.insert_node(&url, NodeShape::Rounded);
                    // insert_node 会把新节点选中，取当前选中 id 补上链接元数据并贴合文字宽度。
                    if let Some(id) = self.canvas.selected
                        && let Some(node) = self.graph.node_mut(id)
                    {
                        node.link = Some(url);
                        node.fit_size_to_text(13.0);
                    }
                }
            }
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
                let next =
                    markd_ui_architecture::ArchitectureGraph::from_source(&timeline_source(text));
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
                // 兼容旧调用路径（弹窗按钮已走专用 table_dialog）：从文本推算行列，
                // 创建真正的表格节点；空文本用默认 5×3。
                let table = format_table_text(text);
                let rows = table.lines().count().clamp(1, 40);
                let cols = table
                    .lines()
                    .next()
                    .map(|line| line.split('|').count().clamp(1, 40))
                    .unwrap_or(3);
                let id = self.canvas.add_table_at_center(&mut self.graph, rows, cols);
                // 若文本有内容，按 | 与换行填入对应单元格。
                if !table.trim().is_empty()
                    && let Some(node) = self.graph.node_mut(id)
                    && let Some(t) = node.table.as_mut()
                {
                    for (r, line) in table.lines().enumerate() {
                        for (c, cell) in line.split('|').enumerate() {
                            t.set_cell(r, c, cell.trim().to_string());
                        }
                    }
                }
            }
            InsertKind::Watermark => {
                self.watermark = text.trim().to_string();
            }
            InsertKind::VectorText => {
                self.insert_vector_text(VectorTextDialogState {
                    text: text.to_string(),
                    ..Default::default()
                });
            }
            InsertKind::VerticalText => {
                self.insert_vertical_text(VerticalTextDialogState {
                    text: text.to_string(),
                    ..Default::default()
                });
            }
            InsertKind::Annotation => {
                // 兼容旧调用路径：直接为当前选中节点写入一条默认注释。
                if let Some(id) = self
                    .canvas
                    .selected
                    .or_else(|| self.canvas.selected_nodes.iter().next().copied())
                    && let Some(node) = self.graph.node_mut(id)
                {
                    let mut annotation = markd_ui_architecture::ArchAnnotation::default();
                    annotation.text = text.to_string();
                    node.annotation = Some(annotation);
                }
            }
        }
        self.insert_kind = None;
    }

    /// 链接弹窗：输入链接地址，确定后插入为超链接节点（单击可在浏览器打开）。
    pub(crate) fn draw_link_modal(&mut self, ctx: &egui::Context) {
        let Some(mut link) = self.link_dialog.take() else {
            return;
        };
        let mut window_open = true;
        let mut confirm = false;
        let mut cancel = false;
        egui::Window::new("插入链接")
            .id(egui::Id::NULL.with("markd_architecture_link"))
            .open(&mut window_open)
            .collapsible(false)
            .resizable(false)
            .default_size(egui::vec2(420.0, 120.0))
            .show(ctx, |ui| {
                ui.label("链接地址：");
                let input = ui.add_sized(
                    egui::vec2(ui.available_width(), 24.0),
                    egui::TextEdit::singleline(&mut link).hint_text("https://example.com"),
                );
                // 打开弹窗后直接聚焦输入框，用户不用再点一下才能输入。
                if !input.has_focus() {
                    input.request_focus();
                }
                ui.separator();
                ui.horizontal(|ui| {
                    if ui.button("取消").clicked() {
                        cancel = true;
                    }
                    if ui.button("确定").clicked() {
                        confirm = true;
                    }
                });
            });
        if confirm {
            // 空地址直接关闭弹窗，不插入空白节点。
            if !link.trim().is_empty() {
                self.apply_insert(InsertKind::Link, &link, None);
            }
        } else if !cancel && window_open {
            self.link_dialog = Some(link);
        }
    }

    /// 打开已有公式节点的编辑弹窗（双击公式节点 / 右键「编辑公式」）。
    pub(crate) fn open_formula_editor(&mut self, id: markd_ui_architecture::NodeId) {
        let Some(source) = self
            .graph
            .node(id)
            .and_then(|node| node.formula_source())
            .map(str::to_string)
        else {
            return;
        };
        self.canvas.clear_selection();
        self.canvas.selected = Some(id);
        self.latex_dialog = Some(LatexDialogState {
            source,
            node: Some(id),
        });
    }

    /// 公式弹窗：上面输入 LaTeX 源码，下面实时预览渲染结果，底部插入到画布。
    pub(crate) fn draw_latex_modal(&mut self, ctx: &egui::Context) {
        let Some(mut state) = self.latex_dialog.take() else {
            return;
        };
        let mut window_open = true;
        let mut confirm = false;
        let mut cancel = false;
        let mut source = state.source.clone();
        let editing = state.node.is_some();

        egui::Window::new(if editing { "编辑公式" } else { "公式" })
            .id(egui::Id::NULL.with("markd_architecture_latex"))
            .open(&mut window_open)
            .collapsible(false)
            .resizable(true)
            .default_size(egui::vec2(560.0, 480.0))
            .show(ctx, |ui| {
                ui.label("LaTeX 源码：");
                ui.add_sized(
                    egui::vec2(ui.available_width(), 160.0),
                    egui::TextEdit::multiline(&mut source)
                        .desired_rows(6)
                        .hint_text("输入 LaTeX 公式，如 E = mc^2"),
                );
                ui.separator();
                ui.label("预览：");
                let preview = egui::Frame::new()
                    .fill(ui.visuals().extreme_bg_color)
                    .corner_radius(4.0)
                    .inner_margin(8.0)
                    .show(ui, |ui| {
                        ui.set_min_size(egui::vec2(ui.available_width(), 140.0));
                        let tex = markd_ui_architecture::clean_latex_source(&source);
                        if tex.is_empty() {
                            ui.label("（在上方输入 LaTeX 源码）");
                            return;
                        }
                        match markd_ui_render::render::render_formula(
                            &tex,
                            24.0,
                            markd_ui_render::render::MathDisplay::Display,
                        ) {
                            Some(rendered) => {
                                let ppp = ui.ctx().pixels_per_point();
                                let origin = ui.cursor().left_top() + egui::vec2(8.0, 8.0);
                                let shapes = markd_ui_render::render::transform_shapes(
                                    &rendered.shapes,
                                    origin,
                                    1.0,
                                    ui.visuals().text_color(),
                                    ppp,
                                );
                                ui.painter().add(shapes);
                                ui.allocate_space(
                                    egui::vec2(rendered.size.x.max(8.0), rendered.size.y.max(8.0))
                                        + egui::vec2(16.0, 16.0),
                                );
                            }
                            None => {
                                ui.label("公式解析失败，请检查 LaTeX 源码");
                            }
                        }
                    });
                let _ = preview;
                ui.separator();
                ui.horizontal(|ui| {
                    if ui.button("取消").clicked() {
                        cancel = true;
                    }
                    let confirm_label = if editing { "确定" } else { "插入到画布" };
                    if ui.button(confirm_label).clicked() {
                        confirm = true;
                    }
                });
            });

        if confirm {
            let tex = markd_ui_architecture::clean_latex_source(&source);
            if !tex.is_empty() {
                match state.node {
                    Some(id) => {
                        if self.graph.node(id).is_some() {
                            self.canvas.push_history(&self.graph);
                            if let Some(node) = self.graph.node_mut(id) {
                                node.set_formula(&tex);
                            }
                        }
                    }
                    None => {
                        self.canvas.add_formula_at_center(&mut self.graph, &tex);
                    }
                }
            }
        } else if !cancel && window_open {
            state.source = source;
            self.latex_dialog = Some(state);
        }
    }

    /// 插入表格弹窗：输入行列数，确定后在视图中心创建表格节点。
    pub(crate) fn draw_table_modal(&mut self, ctx: &egui::Context) {
        let Some(mut state) = self.table_dialog else {
            return;
        };
        let mut window_open = true;
        let mut confirm = false;
        let mut cancel = false;
        egui::Window::new("插入表格")
            .id(egui::Id::NULL.with("markd_architecture_table"))
            .open(&mut window_open)
            .collapsible(false)
            .resizable(false)
            .default_size(egui::vec2(260.0, 140.0))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label("行：");
                    ui.add(
                        egui::DragValue::new(&mut state.rows)
                            .range(1..=40)
                            .speed(0.2),
                    );
                });
                ui.horizontal(|ui| {
                    ui.label("列：");
                    ui.add(
                        egui::DragValue::new(&mut state.cols)
                            .range(1..=40)
                            .speed(0.2),
                    );
                });
                ui.separator();
                ui.horizontal(|ui| {
                    if ui.button("取消").clicked() {
                        cancel = true;
                    }
                    if ui.button("确定").clicked() {
                        confirm = true;
                    }
                });
            });
        if confirm {
            self.canvas
                .add_table_at_center(&mut self.graph, state.rows, state.cols);
            self.table_dialog = None;
        } else if cancel || !window_open {
            self.table_dialog = None;
        } else {
            self.table_dialog = Some(state);
        }
    }

    pub(crate) fn draw_insert_modal(&mut self, ctx: &egui::Context) {
        let Some(kind) = self.insert_kind else {
            return;
        };
        let mut window_open = true;
        let mut close_window = false;
        let mut confirm = false;
        let mut text = self.insert_text.clone();
        let mut template = self
            .insert_template
            .unwrap_or(markd_ui_architecture::TemplateKind::Layered);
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
