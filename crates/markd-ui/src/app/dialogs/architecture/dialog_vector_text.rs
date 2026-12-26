use super::*;

/// 「添加矢量文本」弹窗状态：文本内容 + 字体/字号/字形开关。
#[derive(Clone, Debug)]
pub(crate) struct VectorTextDialogState {
    pub text: String,
    pub font_family: String,
    pub font_size: f32,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub superscript: bool,
    pub subscript: bool,
}

/// 默认字体取系统字体里的 Arial（存储为 sys: 前缀，绘制时会动态注册）。
pub(crate) fn default_vector_font() -> String {
    markd_core_font::fonts::SYSTEM_FONTS
        .iter()
        .find(|f| f.label == "Arial")
        .map(|f| format!("sys:{}", f.family))
        .unwrap_or_else(|| "Arial".to_string())
}

impl Default for VectorTextDialogState {
    fn default() -> Self {
        Self {
            text: String::new(),
            font_family: default_vector_font(),
            font_size: 36.0,
            bold: false,
            italic: false,
            underline: false,
            superscript: false,
            subscript: false,
        }
    }
}

pub(crate) const VT_ACCENT: egui::Color32 = egui::Color32::from_rgb(0, 120, 255);

/// 字号下拉的常用档位。
pub(crate) const VT_FONT_SIZES: &[f32] = &[
    8.0, 9.0, 10.0, 11.0, 12.0, 14.0, 16.0, 18.0, 20.0, 22.0, 24.0, 28.0, 32.0, 36.0, 40.0, 44.0,
    48.0, 54.0, 60.0, 72.0, 96.0,
];

pub(crate) fn font_size_label(size: f32) -> String {
    if (size - size.round()).abs() < 0.01 {
        format!("{}", size.round() as i32)
    } else {
        format!("{size:.1}")
    }
}

/// 字形开关按钮（B / I / U / X² / X₂）：方角圆润，激活时浅蓝底 + 蓝边。
pub(crate) fn style_toggle(ui: &mut egui::Ui, text: egui::RichText, active: &mut bool) -> bool {
    let dark = ui.visuals().dark_mode;
    let (fill, stroke, text_color) = if *active {
        (
            VT_ACCENT.gamma_multiply(0.16),
            VT_ACCENT,
            if dark {
                egui::Color32::from_rgb(120, 180, 255)
            } else {
                VT_ACCENT
            },
        )
    } else {
        (
            egui::Color32::TRANSPARENT,
            if dark {
                egui::Color32::from_rgb(64, 72, 88)
            } else {
                egui::Color32::from_rgb(226, 232, 240)
            },
            if dark {
                egui::Color32::from_rgb(226, 232, 240)
            } else {
                egui::Color32::from_rgb(30, 41, 59)
            },
        )
    };
    let response = ui.add(
        egui::Button::new(text.color(text_color))
            .fill(fill)
            .stroke(egui::Stroke::new(1.0, stroke))
            .min_size(egui::vec2(32.0, 28.0)),
    );
    if response.clicked() {
        *active = !*active;
    }
    response.clicked()
}

impl ArchitectureDialog {
    /// 点击插入页「矢量文本」后弹出的编辑弹窗：上方多行输入，下方字体与字形设置。
    pub(crate) fn draw_vector_text_modal(&mut self, ctx: &egui::Context) {
        let Some(mut state) = self.vector_text_dialog.take() else {
            return;
        };
        let mut window_open = true;
        let mut confirm = false;
        let mut cancel = false;

        egui::Window::new("添加矢量文本")
            .id(egui::Id::NULL.with("markd_architecture_vector_text"))
            .open(&mut window_open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .fixed_size(egui::vec2(560.0, 390.0))
            .show(ctx, |ui| {
                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new("添加文本")
                        .size(14.0)
                        .strong()
                        .color(ui.visuals().text_color()),
                );
                ui.add_space(6.0);

                // 上方：多行输入框，打开弹窗后自动聚焦到输入框里。
                let edit_id = egui::Id::NULL.with("arch_vector_text_input");
                let edit = egui::TextEdit::multiline(&mut state.text)
                    .id(edit_id)
                    .desired_rows(9)
                    .desired_width(f32::INFINITY)
                    .frame(egui::Frame::NONE);
                let frame = egui::Frame::new()
                    .fill(ui.visuals().extreme_bg_color)
                    .stroke(egui::Stroke::new(
                        if ui.memory(|m| m.has_focus(edit_id)) {
                            1.5
                        } else {
                            1.0
                        },
                        if ui.memory(|m| m.has_focus(edit_id)) {
                            VT_ACCENT
                        } else {
                            ui.visuals().widgets.inactive.bg_stroke.color
                        },
                    ))
                    .corner_radius(4.0)
                    .inner_margin(egui::Margin::same(8));
                let response = frame.show(ui, |ui| {
                    ui.add_sized(egui::vec2(ui.available_width(), 174.0), edit)
                });
                if !response.response.has_focus() && !state.text.is_empty() {
                    // 已有内容时仍让用户在输入框里继续编辑；只在首次打开（空文本）强制聚焦一次。
                }
                if state.text.is_empty() && !ui.memory(|m| m.has_focus(edit_id)) {
                    response.inner.request_focus();
                }
                ui.add_space(10.0);

                // 下方：字体、字号与 B / I / U / X² / X₂ 字形开关。
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(6.0, 4.0);
                    let font_combo = egui::ComboBox::from_id_salt("arch_vt_font_family")
                        .width(182.0)
                        .selected_text(
                            egui::RichText::new(font_display_name(&state.font_family)).size(13.0),
                        )
                        .show_ui(ui, |ui| {
                            font_dropdown_items(
                                ui,
                                ctx,
                                &mut state.font_family,
                                &mut self.recent_fonts,
                                230.0,
                            );
                        });
                    let _ = font_combo;
                    ui.add_space(4.0);
                    egui::ComboBox::from_id_salt("arch_vt_font_size")
                        .width(52.0)
                        .selected_text(
                            egui::RichText::new(font_size_label(state.font_size)).size(13.0),
                        )
                        .show_ui(ui, |ui| {
                            for size in VT_FONT_SIZES {
                                ui.selectable_value(
                                    &mut state.font_size,
                                    *size,
                                    font_size_label(*size),
                                );
                            }
                        });
                    ui.add_space(8.0);
                    style_toggle(
                        ui,
                        egui::RichText::new("B").size(15.0).strong(),
                        &mut state.bold,
                    );
                    style_toggle(
                        ui,
                        egui::RichText::new("I").size(15.0).italics(),
                        &mut state.italic,
                    );
                    style_toggle(
                        ui,
                        egui::RichText::new("U").size(15.0).underline(),
                        &mut state.underline,
                    );
                    if style_toggle(
                        ui,
                        egui::RichText::new("X²").size(13.0),
                        &mut state.superscript,
                    ) && state.superscript
                    {
                        state.subscript = false;
                    }
                    if style_toggle(
                        ui,
                        egui::RichText::new("X₂").size(13.0),
                        &mut state.subscript,
                    ) && state.subscript
                    {
                        state.superscript = false;
                    }
                });

                ui.add_space(14.0);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let dark = ui.visuals().dark_mode;
                    if ui
                        .add(
                            egui::Button::new(
                                egui::RichText::new("确定")
                                    .strong()
                                    .color(egui::Color32::WHITE),
                            )
                            .fill(VT_ACCENT)
                            .min_size(egui::vec2(80.0, 32.0)),
                        )
                        .clicked()
                    {
                        confirm = true;
                    }
                    if ui
                        .add(
                            egui::Button::new(egui::RichText::new("取消").color(if dark {
                                egui::Color32::from_rgb(226, 232, 240)
                            } else {
                                egui::Color32::from_rgb(51, 65, 85)
                            }))
                            .fill(if dark {
                                egui::Color32::from_rgb(55, 61, 74)
                            } else {
                                egui::Color32::from_rgb(241, 245, 249)
                            })
                            .min_size(egui::vec2(80.0, 32.0)),
                        )
                        .clicked()
                    {
                        cancel = true;
                    }
                });
            });

        if confirm {
            if !state.text.trim().is_empty() {
                // 系统字体需要即时注册，保证刚选的 Arial 等字体立刻生效。
                if state.font_family.starts_with("sys:") {
                    let family = state.font_family.clone();
                    select_font(ctx, &mut state.font_family, &mut self.recent_fonts, &family);
                }
                self.insert_vector_text(state);
            }
            self.vector_text_dialog = None;
        } else if cancel || !window_open {
            self.vector_text_dialog = None;
        } else {
            self.vector_text_dialog = Some(state);
        }
    }

    /// 在视图中心插入一个已套用字体/字号/字形设置的矢量文本节点。
    pub(crate) fn insert_vector_text(&mut self, state: VectorTextDialogState) {
        use markd_ui_architecture::NodeShape;
        let text = state.text.trim_end().to_string();
        if text.is_empty() {
            return;
        }
        let id = self
            .canvas
            .add_node_at_center(&mut self.graph, text.clone(), NodeShape::Text);
        // 插入后直接呈现成稿，不自动进入改名编辑态。
        self.canvas.take_rename_request();
        let font = state.font_family.clone();
        let size = state.font_size.clamp(8.0, 200.0);
        let cols = text
            .lines()
            .map(|line| line.chars().count())
            .max()
            .unwrap_or(1)
            .max(1) as f32;
        let rows = text.lines().count().max(1) as f32;
        let width = (cols * size * 1.06 + 24.0).clamp(80.0, 1000.0);
        let height = (rows * size * 1.45 + 20.0).clamp(36.0, 900.0);
        if let Some(node) = self.graph.node_mut(id) {
            let center = node.center();
            node.size = egui::vec2(width, height);
            node.pos = center - node.size * 0.5;
            node.shape = NodeShape::Text;
            node.text_auto_size = false;
            node.text_wrap = true;
            node.style.font_family = Some(font);
            node.style.font_size = Some(size);
            node.style.bold = Some(state.bold);
            node.style.italic = Some(state.italic);
            node.style.underline = Some(state.underline);
            node.style.superscript = Some(state.superscript);
            node.style.subscript = Some(state.subscript);
            // 矢量文本按字形轮廓描边成空心线框绘制。
            node.style.vector_text = Some(true);
        }
    }
}
