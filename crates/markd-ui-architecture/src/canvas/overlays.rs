use super::*;

impl ArchitectureCanvas {
    /// 代码节点设置里使用的开关按钮：左侧文字，右侧胶囊开关。
    fn code_switch(ui: &mut egui::Ui, label: &str, value: &mut bool) -> Response {
        let (rect, response) = ui.allocate_exact_size(vec2(160.0, 24.0), Sense::click());
        let pill = Rect::from_min_size(
            pos2(rect.right() - 38.0, rect.center().y - 9.0),
            vec2(34.0, 18.0),
        );
        let track = if *value {
            Color32::from_rgb(0x2F, 0x6F, 0xED)
        } else {
            Color32::from_rgb(0xE5, 0xE7, 0xEB)
        };
        let knob = Color32::WHITE;
        ui.painter().rect_filled(pill, 9.0, track);
        let knob_x = if *value {
            pill.right() - 9.0
        } else {
            pill.left() + 9.0
        };
        ui.painter()
            .circle_filled(pos2(knob_x, pill.center().y), 7.0, knob);
        ui.painter().text(
            pos2(rect.left() + 2.0, rect.center().y),
            Align2::LEFT_CENTER,
            label,
            FontId::proportional(13.0),
            ui.visuals().text_color(),
        );
        let mut response = response.on_hover_cursor(CursorIcon::PointingHand);
        if response.clicked() {
            *value = !*value;
            response.mark_changed();
        }
        response
    }

    pub(crate) fn commit_editing(&mut self, graph: &mut ArchitectureGraph) {
        let Some(edit) = self.editing.take() else {
            return;
        };
        let changed = graph.node(edit.id).is_some_and(|node| {
            if let Some((row, col)) = edit.cell {
                node.table
                    .as_ref()
                    .is_some_and(|t| t.cell(row, col) != edit.buffer)
            } else {
                node.text != edit.buffer
            }
        });
        if changed {
            self.push_history(graph);
            if let Some(node) = graph.node_mut(edit.id) {
                if let Some((row, col)) = edit.cell {
                    if let Some(table) = node.table.as_mut() {
                        table.set_cell(row, col, edit.buffer);
                    }
                } else {
                    node.text = edit.buffer;
                }
            }
        }
    }

    /// 双击节点后直接在节点原位编辑，不再弹出独立窗口。
    pub(crate) fn show_text_editor(
        &mut self,
        ui: &mut egui::Ui,
        graph: &mut ArchitectureGraph,
        style: &ArchitectureStyle,
    ) {
        let mut commit = None;
        let mut cancel = false;
        if let Some(edit) = self.editing.as_mut() {
            let info = graph.node(edit.id).map(|node| {
                // 表格单元格编辑：浮层只占该格大小，而不是整张表。
                let size = if let (Some((_, _)), Some(table)) = (edit.cell, &node.table) {
                    vec2(
                        node.size.x / table.cols as f32,
                        node.size.y / table.rows as f32,
                    ) * self.zoom
                } else if node.image.is_some() {
                    // 图片节点：编辑浮层只占底部文字条，不覆盖整张图。
                    vec2(node.size.x, 26.0) * self.zoom
                } else {
                    node.size * self.zoom
                };
                (
                    node.is_code_block,
                    size,
                    node.style.font_size.unwrap_or(style.font_size) * self.zoom,
                    node.style.text_color.unwrap_or(style.text),
                    node.style.h_align.unwrap_or(crate::TextAlignH::Center),
                    node.code_show_line_numbers,
                    node.code_word_wrap,
                )
            });
            let (is_code, size, font_size, text_color, text_align, show_lines, word_wrap) = info
                .unwrap_or((
                    false,
                    vec2(96.0, 48.0),
                    style.font_size * self.zoom,
                    style.text,
                    crate::TextAlignH::Center,
                    false,
                    true,
                ));
            let rect = Rect::from_min_size(edit.pos, size);
            let confirm;
            if is_code {
                let gutter = if show_lines {
                    30.0 * self.zoom
                } else {
                    8.0 * self.zoom
                };
                let padding = 6.0 * self.zoom;
                let code_rect = Rect::from_min_max(
                    rect.min + vec2(gutter, padding),
                    rect.max - vec2(padding, padding),
                );
                if show_lines {
                    let line_h = font_size * 1.5;
                    for (i, _) in edit.buffer.lines().enumerate() {
                        ui.painter().text(
                            pos2(rect.left() + padding, code_rect.top() + i as f32 * line_h),
                            Align2::LEFT_TOP,
                            (i + 1).to_string(),
                            FontId::monospace(font_size * 0.85),
                            text_color.gamma_multiply(0.5),
                        );
                    }
                }
                let mut editor_ui = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(code_rect)
                        .layout(egui::Layout::top_down(egui::Align::Min)),
                );
                editor_ui.style_mut().visuals.widgets.inactive.bg_fill = Color32::TRANSPARENT;
                editor_ui.style_mut().visuals.widgets.hovered.bg_fill = Color32::TRANSPARENT;
                editor_ui.style_mut().visuals.widgets.active.bg_fill = Color32::TRANSPARENT;
                let mut edit_box = egui::TextEdit::multiline(&mut edit.buffer)
                    .frame(egui::Frame::new())
                    .font(FontId::monospace(font_size))
                    .text_color(text_color)
                    .hint_text("在此输入代码");
                if !word_wrap {
                    edit_box = edit_box.clip_text(true);
                }
                let response = editor_ui.add_sized(code_rect.size(), edit_box);
                // 关键：request_focus() 内部会 interrupt_ime()（egui 0.37）。
                // 每帧无条件调用会不断打断中文输入法的拼音组合，按空格选词时
                // preedit 被清空 → buffer 变空 → 文字消失。只在尚未聚焦时请求一次。
                if !response.has_focus() {
                    response.request_focus();
                }
                confirm = editor_ui.input(|i| i.key_pressed(Key::Enter));
                cancel = editor_ui.input(|i| i.key_pressed(Key::Escape));
            } else {
                let text_align = match text_align {
                    crate::TextAlignH::Left => egui::Align2::LEFT_CENTER,
                    crate::TextAlignH::Right => egui::Align2::RIGHT_CENTER,
                    crate::TextAlignH::Center => egui::Align2::CENTER_CENTER,
                };
                let mut editor_ui = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(rect)
                        .layout(egui::Layout::top_down(egui::Align::Min)),
                );
                {
                    editor_ui.style_mut().visuals.widgets.inactive.bg_fill = Color32::TRANSPARENT;
                    editor_ui.style_mut().visuals.widgets.hovered.bg_fill = Color32::TRANSPARENT;
                    editor_ui.style_mut().visuals.widgets.active.bg_fill = Color32::TRANSPARENT;
                    let response = editor_ui.add_sized(
                        rect.size(),
                        egui::TextEdit::singleline(&mut edit.buffer)
                            .frame(egui::Frame::new())
                            .font(FontId::proportional(font_size))
                            .text_color(text_color)
                            .align(text_align),
                    );
                    // 关键：request_focus() 会 interrupt_ime()（egui 0.37）。
                    // 每帧无条件调用会打断中文输入法组合，按空格选词时 preedit 被清空，
                    // 文字消失。只在未聚焦时请求一次，让 IME 组合得以完整进行。
                    if !response.has_focus() {
                        response.request_focus();
                    }
                    // 提交只认显式 Enter；点击画布别处由 interaction 的 commit_editing 处理。
                    confirm = editor_ui.input(|i| i.key_pressed(Key::Enter));
                    cancel = editor_ui.input(|i| i.key_pressed(Key::Escape));
                }
            }
            if confirm && !cancel {
                commit = Some((edit.id, edit.buffer.clone(), edit.cell));
            }
        }
        if cancel {
            self.editing = None;
        }
        if let Some((id, text, cell)) = commit {
            self.push_history(graph);
            if let Some(node) = graph.node_mut(id) {
                if let Some((row, col)) = cell {
                    if let Some(table) = node.table.as_mut() {
                        table.set_cell(row, col, text);
                    }
                } else {
                    node.text = text;
                    // 贴合文字策略：提交时按内容自动调整文本框尺寸；
                    // 固定尺寸策略则保留用户设定尺寸，只更新文字。表格尺寸固定不参与。
                    if node.text_auto_size && !node.is_code_block {
                        node.fit_size_to_text(style.font_size);
                    }
                }
            }
            self.editing = None;
        }
    }

    pub(crate) fn show_label_editor(&mut self, ui: &mut egui::Ui, graph: &mut ArchitectureGraph) {
        let mut commit = None;
        let mut cancel = false;
        if let Some(edit) = self.editing_label.as_mut() {
            let mut confirm = false;
            egui::Window::new("编辑连线标签")
                .current_pos(edit.pos + vec2(0.0, 12.0))
                .resizable(false)
                .collapsible(false)
                .show(ui.ctx(), |ui| {
                    let response = ui.text_edit_singleline(&mut edit.buffer);
                    response.request_focus();
                    confirm = ui.input(|i| i.key_pressed(Key::Enter));
                    ui.horizontal(|ui| {
                        if ui.button("确定").clicked() {
                            confirm = true;
                        }
                        if ui.button("取消").clicked() {
                            cancel = true;
                        }
                    });
                });
            if confirm {
                commit = Some((edit.from, edit.to, edit.buffer.clone()));
            }
        }
        if cancel {
            self.editing_label = None;
        }
        if let Some((from, to, text)) = commit {
            self.push_history(graph);
            graph.set_edge_label(from, to, text);
            self.editing_label = None;
        }
    }

    /// 自由图元（曲线/草图/箭头）的文字编辑浮层。
    pub(crate) fn show_free_text_editor(
        &mut self,
        ui: &mut egui::Ui,
        graph: &mut ArchitectureGraph,
    ) {
        let mut commit = None;
        let mut cancel = false;
        if let Some(edit) = self.editing_free_text.as_mut() {
            let mut confirm = false;
            let (target, index, pos) = (edit.target, edit.index, edit.pos);
            egui::Window::new("编辑文字")
                .current_pos(pos + vec2(0.0, 12.0))
                .resizable(false)
                .collapsible(false)
                .show(ui.ctx(), |ui| {
                    let response = ui.text_edit_singleline(&mut edit.buffer);
                    // 只在未聚焦时请求一次，避免每帧 request_focus 打断中文 IME。
                    if !response.has_focus() {
                        response.request_focus();
                    }
                    confirm = ui.input(|i| i.key_pressed(Key::Enter));
                    ui.horizontal(|ui| {
                        if ui.button("确定").clicked() {
                            confirm = true;
                        }
                        if ui.button("取消").clicked() {
                            cancel = true;
                        }
                    });
                });
            if confirm {
                commit = Some((target, index, edit.buffer.clone()));
            }
        }
        if cancel {
            self.editing_free_text = None;
        }
        if let Some((target, index, text)) = commit {
            self.push_history(graph);
            match target {
                FreeTextTarget::Curve => {
                    if let Some(c) = graph.curve_mut(index) {
                        c.text = text;
                    }
                }
                FreeTextTarget::Sketch => {
                    if let Some(s) = graph.sketch_mut(index) {
                        s.text = text;
                    }
                }
                FreeTextTarget::Arrow => {
                    if let Some(a) = graph.free_arrow_mut(index) {
                        a.text = text;
                    }
                }
                FreeTextTarget::Line => {
                    if let Some(l) = graph.line_mut(index) {
                        l.text = text;
                    }
                }
                FreeTextTarget::Bezier => {
                    if let Some(b) = graph.bezier_mut(index) {
                        b.text = text;
                    }
                }
            }
            self.editing_free_text = None;
        }
    }

    pub(crate) fn show_copy_toast(&mut self, ui: &mut egui::Ui, canvas_rect: Rect) {
        let Some(until) = self.copy_toast_until else {
            return;
        };
        let now = ui.ctx().input(|i| i.time);
        if now >= until {
            self.copy_toast_until = None;
            return;
        }
        let green = Color32::from_rgb(0x2E, 0xA3, 0x5C);
        let bg = Color32::from_rgb(0xEC, 0xF9, 0xF0);
        egui::Window::new("复制成功轻提示")
            .current_pos(pos2(canvas_rect.left() + 12.0, canvas_rect.top() + 12.0))
            .title_bar(false)
            .resizable(false)
            .collapsible(false)
            .frame(
                egui::Frame::new()
                    .fill(bg)
                    .stroke(Stroke::new(1.0, green))
                    .corner_radius(6.0)
                    .inner_margin(egui::Margin::symmetric(12, 6)),
            )
            .show(ui.ctx(), |ui| {
                ui.horizontal(|ui| {
                    let (icon_rect, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
                    let c = icon_rect.center();
                    ui.painter().circle_filled(c, 8.0, green);
                    ui.painter().line_segment(
                        [c + vec2(-3.5, 0.5), c + vec2(-1.0, 3.0)],
                        Stroke::new(1.6, Color32::WHITE),
                    );
                    ui.painter().line_segment(
                        [c + vec2(-1.0, 3.0), c + vec2(4.0, -3.0)],
                        Stroke::new(1.6, Color32::WHITE),
                    );
                    ui.label(
                        egui::RichText::new("复制成功")
                            .color(green)
                            .size(14.0)
                            .strong(),
                    );
                });
            });
    }

    pub(crate) fn show_code_toolbar(
        &mut self,
        ui: &mut egui::Ui,
        graph: &mut ArchitectureGraph,
        icon_cache: &mut markd_ui_icons::icons::IconCache,
    ) {
        let Some(id) = self
            .selected_nodes
            .iter()
            .copied()
            .chain(self.selected)
            .find(|id| graph.node(*id).is_some_and(|node| node.is_code_block))
        else {
            self.code_settings_open = None;
            return;
        };
        let Some(node) = graph.node(id) else {
            return;
        };
        let min = rect_min(self);
        let node_rect =
            Rect::from_min_size(self.world_to_screen(min, node.pos), node.size * self.zoom);
        let toolbar_pos = pos2(node_rect.left(), node_rect.top() - 40.0);
        let languages = [
            "Plain Text",
            "Rust",
            "Python",
            "JavaScript",
            "TypeScript",
            "Go",
            "JSON",
            "SQL",
            "Shell",
            "Markdown",
        ];
        let mut language = node.code_language.clone();
        let mut copy = false;
        let mut settings_clicked = false;
        let mut settings_anchor: Option<Pos2> = None;
        egui::Window::new("代码节点工具")
            .current_pos(toolbar_pos)
            .resizable(false)
            .collapsible(false)
            .title_bar(false)
            .show(ui.ctx(), |ui| {
                ui.horizontal(|ui| {
                    egui::ComboBox::from_id_salt("architecture_code_language")
                        .selected_text(language.clone())
                        .width(96.0)
                        .show_ui(ui, |ui| {
                            for item in languages {
                                if ui.selectable_label(language == item, item).clicked() {
                                    language = item.to_string();
                                }
                            }
                        });
                    let fg = ui.visuals().widgets.active.fg_stroke.color;
                    let (copy_rect, copy_response) =
                        ui.allocate_exact_size(vec2(20.0, 20.0), Sense::click());
                    icon_cache.paint_ui(ui, copy_rect, "arch:file-copy-line", 16.0, fg);
                    if copy_response.on_hover_text("复制代码").clicked() {
                        copy = true;
                    }
                    let (settings_rect, settings_response) =
                        ui.allocate_exact_size(vec2(20.0, 20.0), Sense::click());
                    icon_cache.paint_ui(ui, settings_rect, "arch:settings-3-line", 16.0, fg);
                    settings_anchor = Some(settings_response.rect.right_top());
                    if settings_response.on_hover_text("设置").clicked() {
                        settings_clicked = true;
                    }
                });
            });
        if language != node.code_language {
            self.push_history(graph);
            if let Some(node) = graph.node_mut(id) {
                node.code_language = language;
            }
        }
        if copy {
            let text = graph.node(id).map(|n| n.text.clone()).unwrap_or_default();
            copy_text_to_system(ui.ctx(), &text);
            self.copy_toast_until = Some(ui.ctx().input(|i| i.time) + 1.6);
        }
        if settings_clicked {
            self.code_settings_open = if self.code_settings_open == Some(id) {
                None
            } else {
                Some(id)
            };
        }
        if self.code_settings_open == Some(id) {
            let mut wrap = graph.node(id).map(|n| n.code_word_wrap).unwrap_or(false);
            let mut numbers = graph
                .node(id)
                .map(|n| n.code_show_line_numbers)
                .unwrap_or(false);
            let mut changed = false;
            let settings_pos = settings_anchor
                .map(|p| p + vec2(4.0, -2.0))
                .unwrap_or(toolbar_pos + vec2(160.0, -2.0));
            egui::Window::new("代码节点设置")
                .current_pos(settings_pos)
                .resizable(false)
                .collapsible(false)
                .title_bar(false)
                .show(ui.ctx(), |ui| {
                    changed |= Self::code_switch(ui, "自动换行", &mut wrap).clicked();
                    changed |= Self::code_switch(ui, "显示行号", &mut numbers).clicked();
                });
            if changed {
                self.push_history(graph);
                if let Some(node) = graph.node_mut(id) {
                    node.code_word_wrap = wrap;
                    node.code_show_line_numbers = numbers;
                }
            }
        }
    }

    pub(crate) fn show_context_menu(
        &mut self,
        ui: &mut egui::Ui,
        graph: &mut ArchitectureGraph,
    ) -> bool {
        let Some(menu) = self.context_menu.clone() else {
            return false;
        };
        let mut changed = false;
        let mut close = false;
        let title = match &menu.target {
            ContextTarget::Node(_) => "节点操作",
            ContextTarget::Edge(_) => "连线操作",
            ContextTarget::Group(_) => "分组操作",
            ContextTarget::Frame(_) => "背景框操作",
            ContextTarget::Blank => "画布操作",
        };
        egui::Window::new(title)
            .current_pos(menu.pos + vec2(4.0, 4.0))
            .resizable(false)
            .collapsible(false)
            .title_bar(false)
            .show(ui.ctx(), |ui| match &menu.target {
                ContextTarget::Node(id) => {
                    self.select_single(*id);
                    self.selected_edge = None;
                    if graph.node(*id).is_some_and(|n| n.chart.is_some())
                        && ui.button("编辑图表").clicked()
                    {
                        self.chart_edit_request = Some(*id);
                        close = true;
                    }
                    if graph.node(*id).is_some_and(|n| n.map.is_some())
                        && ui.button("更换地图").clicked()
                    {
                        self.map_edit_request = Some(*id);
                        close = true;
                    }
                    if graph.node(*id).is_some_and(|n| n.is_formula())
                        && ui.button("编辑公式").clicked()
                    {
                        self.formula_edit_request = Some(*id);
                        close = true;
                    }
                    if !graph.node(*id).is_some_and(|n| n.is_formula())
                        && ui.button("重命名").clicked()
                    {
                        self.rename_request = Some(*id);
                        close = true;
                    }
                    if let Some(url) = graph.node(*id).and_then(|n| n.link.clone()) {
                        if ui.button("在浏览器中打开链接").clicked() {
                            let url = crate::normalize_link_url(&url);
                            if !url.is_empty() {
                                self.open_url_request = Some(url);
                            }
                            close = true;
                        }
                    }
                    if ui.button("复制到剪贴板").clicked() {
                        let text = self.selected_text(graph);
                        self.copy_selection(graph);
                        copy_text_to_system(ui.ctx(), &text);
                        self.copy_toast_until = Some(ui.ctx().input(|i| i.time) + 1.6);
                        close = true;
                    }
                    if ui.button("编辑样式").clicked() {
                        self.open_style_panel_request = true;
                        close = true;
                    }
                    if ui.button("把选中节点成组").clicked() {
                        changed |= self.group_selection(graph);
                        close = true;
                    }
                    if ui.button("删除节点").clicked() {
                        changed |= self.delete_selected_node(graph);
                        close = true;
                    }
                }
                ContextTarget::Edge(edge) => {
                    self.selected_edge = Some(edge.clone());
                    self.clear_node_selection();
                    if ui.button("编辑标签").clicked() {
                        self.editing_label = Some(LabelEditState {
                            from: edge.from,
                            to: edge.to,
                            buffer: edge.label.clone(),
                            pos: menu.pos,
                        });
                        close = true;
                    }
                    if ui.button("切换走线样式").clicked() {
                        self.push_history(graph);
                        let next = match edge.style {
                            crate::EdgeStyle::Bezier => crate::EdgeStyle::Straight,
                            crate::EdgeStyle::Straight => crate::EdgeStyle::Orthogonal,
                            crate::EdgeStyle::Orthogonal => crate::EdgeStyle::Bezier,
                        };
                        changed |= graph.set_edge_style(edge.from, edge.to, next);
                        close = true;
                    }
                    if ui.button("删除连线").clicked() {
                        changed |= self.delete_selected_edge(graph);
                        close = true;
                    }
                }
                ContextTarget::Group(id) => {
                    self.clear_selection();
                    self.selected_group = Some(*id);
                    if ui.button("折叠/展开").clicked() {
                        self.push_history(graph);
                        changed |= graph.toggle_group(*id);
                        close = true;
                    }
                    if ui.button("取消分组").clicked() {
                        changed |= self.ungroup_selected(graph);
                        close = true;
                    }
                }
                ContextTarget::Frame(id) => {
                    self.clear_selection();
                    self.selected_frame = Some(*id);
                    if ui.button("删除背景框").clicked() {
                        self.push_history(graph);
                        changed |= graph.remove_frame(*id);
                        self.selected_frame = None;
                        close = true;
                    }
                }
                ContextTarget::Blank => {
                    let min = self.last_rect.map(|r| r.min).unwrap_or_default();
                    let world = self.screen_to_world(min, menu.pos);
                    if ui.button("在此添加节点").clicked() {
                        self.add_preset_node(
                            graph,
                            "新节点",
                            crate::NodeShape::Rounded,
                            vec2(168.0, 64.0),
                            NodeStyleOverride::default(),
                            None,
                        );
                        changed = true;
                        close = true;
                    }
                    if ui.button("粘贴到这里").clicked() {
                        changed |= self.paste_at(graph, world);
                        close = true;
                    }
                    if ui.button("全选节点").clicked() {
                        self.select_all(graph);
                        close = true;
                    }
                    if ui.button("树形布局").clicked() {
                        changed |= self.apply_layout(graph, crate::LayoutMode::Tree);
                        close = true;
                    }
                    if ui.button("力导向布局").clicked() {
                        changed |= self.apply_layout(graph, crate::LayoutMode::Force);
                        close = true;
                    }
                }
            });
        if ui.input(|i| i.key_pressed(Key::Escape)) {
            close = true;
        }
        if close {
            self.context_menu = None;
        }
        changed
    }
}
