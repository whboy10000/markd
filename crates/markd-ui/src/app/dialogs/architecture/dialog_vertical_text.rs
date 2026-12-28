use super::*;
use markd_ui_architecture::{NodeShape, TextAlignH, TextDirection};

/// 「添加竖排文本」弹窗状态：文字内容、字体/字号/字形与排版选项。
#[derive(Clone, Debug)]
pub(crate) struct VerticalTextDialogState {
    pub text: String,
    pub font_family: String,
    pub font_size: f32,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strikethrough: bool,
    pub color: egui::Color32,
    pub line_height: f32,
    pub align: TextAlignH,
}

impl Default for VerticalTextDialogState {
    fn default() -> Self {
        Self {
            text: String::new(),
            font_family: default_vector_font(),
            font_size: 36.0,
            bold: false,
            italic: false,
            underline: false,
            strikethrough: false,
            color: egui::Color32::from_rgb(20, 24, 31),
            line_height: 1.25,
            align: TextAlignH::Center,
        }
    }
}

const VERT_LINE_HEIGHTS: &[f32] = &[1.0, 1.15, 1.25, 1.5, 1.8, 2.2];

impl ArchitectureDialog {
    /// 点击插入页「竖排文本」后弹出的编辑弹窗：上方多行输入，下方字体与样式设置。
    pub(crate) fn draw_vertical_text_modal(&mut self, ctx: &egui::Context) {
        let Some(mut state) = self.vertical_text_dialog.take() else {
            return;
        };
        let mut window_open = true;
        let mut confirm = false;
        let mut cancel = false;

        egui::Window::new("添加竖排文本")
            .id(egui::Id::NULL.with("markd_architecture_vertical_text"))
            .open(&mut window_open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .fixed_size(egui::vec2(560.0, 400.0))
            .show(ctx, |ui| {
                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new("添加文本")
                        .size(14.0)
                        .strong()
                        .color(ui.visuals().text_color()),
                );
                ui.add_space(6.0);

                // 上方：多行输入框，打开弹窗后自动聚焦。
                let edit_id = egui::Id::NULL.with("arch_vertical_text_input");
                let edit = egui::TextEdit::multiline(&mut state.text)
                    .id(edit_id)
                    .desired_rows(7)
                    .desired_width(f32::INFINITY)
                    .frame(egui::Frame::NONE);
                let focused = ui.memory(|m| m.has_focus(edit_id));
                let frame = egui::Frame::new()
                    .fill(ui.visuals().extreme_bg_color)
                    .stroke(egui::Stroke::new(
                        if focused { 1.5 } else { 1.0 },
                        if focused {
                            VT_ACCENT
                        } else {
                            ui.visuals().widgets.inactive.bg_stroke.color
                        },
                    ))
                    .corner_radius(4.0)
                    .inner_margin(egui::Margin::same(8));
                let response = frame.show(ui, |ui| {
                    ui.add_sized(egui::vec2(ui.available_width(), 142.0), edit)
                });
                if state.text.is_empty() && !ui.memory(|m| m.has_focus(edit_id)) {
                    response.inner.request_focus();
                }
                ui.add_space(10.0);

                // 第一行：字体、字号与 B / I / U / S 字形开关。
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(6.0, 4.0);
                    egui::ComboBox::from_id_salt("arch_vertical_font_family")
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
                    ui.add_space(2.0);
                    egui::ComboBox::from_id_salt("arch_vertical_font_size")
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
                    ui.add_space(4.0);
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
                    style_toggle(
                        ui,
                        egui::RichText::new("S").size(15.0).strikethrough(),
                        &mut state.strikethrough,
                    );
                });
                ui.add_space(8.0);

                // 第二行：文字颜色、字间距（行距）与列对齐方式。
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(6.0, 4.0);
                    egui::ComboBox::from_id_salt("arch_vertical_color")
                        .width(38.0)
                        .selected_text(
                            egui::RichText::new("A")
                                .size(14.0)
                                .strong()
                                .color(state.color),
                        )
                        .show_ui(ui, |ui| {
                            ui.set_width(180.0);
                            let palette = [
                                egui::Color32::from_rgb(20, 24, 31),
                                egui::Color32::from_rgb(220, 38, 38),
                                egui::Color32::from_rgb(234, 88, 12),
                                egui::Color32::from_rgb(22, 163, 74),
                                egui::Color32::from_rgb(37, 99, 235),
                                egui::Color32::from_rgb(124, 58, 237),
                                egui::Color32::from_rgb(100, 116, 139),
                                egui::Color32::WHITE,
                            ];
                            ui.horizontal_wrapped(|ui| {
                                for c in palette {
                                    let (rect, resp) = ui.allocate_exact_size(
                                        egui::vec2(20.0, 20.0),
                                        egui::Sense::click(),
                                    );
                                    ui.painter().rect_filled(rect, 3.0, c);
                                    ui.painter().rect_stroke(
                                        rect,
                                        3.0,
                                        egui::Stroke::new(
                                            if state.color == c { 2.0 } else { 1.0 },
                                            if state.color == c {
                                                VT_ACCENT
                                            } else {
                                                ui.visuals().widgets.inactive.bg_stroke.color
                                            },
                                        ),
                                        egui::StrokeKind::Inside,
                                    );
                                    if resp.clicked() {
                                        state.color = c;
                                    }
                                }
                            });
                            ui.horizontal(|ui| {
                                ui.label("自定义：");
                                markd_ui_color_picker::color_button_rgba(
                                    ui,
                                    ("arch_vertical_text_color",),
                                    &picker_theme(ui),
                                    &mut state.color,
                                );
                            });
                        });
                    ui.label(egui::RichText::new("行距").size(12.0));
                    egui::ComboBox::from_id_salt("arch_vertical_line_height")
                        .width(62.0)
                        .selected_text(
                            egui::RichText::new(format!("{:.2}", state.line_height)).size(13.0),
                        )
                        .show_ui(ui, |ui| {
                            for lh in VERT_LINE_HEIGHTS {
                                ui.selectable_value(
                                    &mut state.line_height,
                                    *lh,
                                    format!("{lh:.2}"),
                                );
                            }
                        });
                    ui.add_space(6.0);
                    ui.label(egui::RichText::new("对齐").size(12.0));
                    egui::ComboBox::from_id_salt("arch_vertical_align")
                        .width(58.0)
                        .selected_text(match state.align {
                            TextAlignH::Left => "左对齐",
                            TextAlignH::Center => "居中",
                            TextAlignH::Right => "右对齐",
                        })
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut state.align, TextAlignH::Left, "左对齐");
                            ui.selectable_value(&mut state.align, TextAlignH::Center, "居中");
                            ui.selectable_value(&mut state.align, TextAlignH::Right, "右对齐");
                        });
                });

                ui.add_space(16.0);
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
                if state.font_family.starts_with("sys:") {
                    let family = state.font_family.clone();
                    select_font(ctx, &mut state.font_family, &mut self.recent_fonts, &family);
                }
                self.insert_vertical_text(state);
            }
            self.vertical_text_dialog = None;
        } else if cancel || !window_open {
            self.vertical_text_dialog = None;
        } else {
            self.vertical_text_dialog = Some(state);
        }
    }

    /// 在视图中心插入一个竖排文本节点：逐字纵向排列，尺寸按字数与字号计算。
    pub(crate) fn insert_vertical_text(&mut self, state: VerticalTextDialogState) {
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
        let chars = text
            .chars()
            .filter(|c| *c != '\n' && *c != '\r')
            .count()
            .max(1) as f32;
        let line_height = state.line_height.clamp(0.8, 3.0);
        let width = (size * 1.35 + 24.0).clamp(40.0, 360.0);
        let height = (chars * size * (1.2 + line_height) + 20.0).clamp(48.0, 1600.0);
        if let Some(node) = self.graph.node_mut(id) {
            let center = node.center();
            node.size = egui::vec2(width, height);
            node.pos = center - node.size * 0.5;
            node.shape = NodeShape::Text;
            node.text_auto_size = false;
            node.text_wrap = false;
            node.style.font_family = Some(font);
            node.style.font_size = Some(size);
            node.style.bold = Some(state.bold);
            node.style.italic = Some(state.italic);
            node.style.underline = Some(state.underline);
            node.style.strikethrough = Some(state.strikethrough);
            node.style.text_color = Some(state.color);
            node.style.text_direction = Some(TextDirection::VerticalLtr);
            node.style.h_align = Some(state.align);
            node.style.v_align = Some(markd_ui_architecture::TextAlignV::Center);
            node.style.line_height = Some(line_height);
        }
    }
}
