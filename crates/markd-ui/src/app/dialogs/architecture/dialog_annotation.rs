use super::*;
use markd_ui_architecture::{AnnotationList, ArchAnnotation, NodeId, TextAlignH};

/// 「插入注释」弹窗状态：绑定节点、富文本内容与工具栏选项、撤销/重做栈。
#[derive(Clone, Debug)]
pub(crate) struct AnnotationDialogState {
    pub node: NodeId,
    pub text: String,
    pub font_family: String,
    pub font_size: f32,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strikethrough: bool,
    pub color: egui::Color32,
    pub align: TextAlignH,
    pub list: AnnotationList,
    pub undo: Vec<String>,
    pub redo: Vec<String>,
    pub last_text: String,
}

fn default_annotation_font() -> String {
    markd_core_font::fonts::SYSTEM_FONTS
        .iter()
        .find(|f| f.label == "微软雅黑")
        .map(|f| format!("sys:{}", f.family))
        .unwrap_or_else(|| "Microsoft YaHei".to_string())
}

const ANNOT_ACCENT: egui::Color32 = egui::Color32::from_rgb(0, 122, 255);
const ANNOT_TEXT: egui::Color32 = egui::Color32::from_rgb(30, 41, 59);
const ANNOT_SIZES: &[f32] = &[
    8.0, 9.0, 10.0, 11.0, 12.0, 14.0, 16.0, 18.0, 20.0, 24.0, 28.0, 32.0, 36.0,
];

fn annot_size_label(size: f32) -> String {
    if (size - size.round()).abs() < 0.01 {
        format!("{}", size.round() as i32)
    } else {
        format!("{size:.1}")
    }
}

fn annot_toggle(ui: &mut egui::Ui, text: egui::RichText, active: &mut bool) -> bool {
    let dark = ui.visuals().dark_mode;
    let (fill, stroke, color) = if *active {
        (
            ANNOT_ACCENT.gamma_multiply(0.16),
            ANNOT_ACCENT,
            if dark {
                egui::Color32::from_rgb(120, 180, 255)
            } else {
                ANNOT_ACCENT
            },
        )
    } else {
        (
            egui::Color32::TRANSPARENT,
            egui::Color32::TRANSPARENT,
            if dark {
                egui::Color32::from_rgb(226, 232, 240)
            } else {
                ANNOT_TEXT
            },
        )
    };
    let resp = ui.add(
        egui::Button::new(text.color(color))
            .fill(fill)
            .stroke(egui::Stroke::new(1.0, stroke))
            .min_size(egui::vec2(26.0, 24.0)),
    );
    if resp.clicked() {
        *active = !*active;
    }
    resp.clicked()
}

impl ArchitectureDialog {
    /// 为当前选中节点打开注释弹窗；已有注释则回填全部富文本设置。
    pub(crate) fn open_annotation_dialog_for_selection(&mut self) {
        let Some(id) = self
            .canvas
            .selected
            .or_else(|| self.canvas.selected_nodes.iter().next().copied())
        else {
            self.image_notice = Some("请先选中要注释的节点".to_string());
            return;
        };
        let Some(node) = self.graph.node(id) else {
            self.image_notice = Some("请先选中要注释的节点".to_string());
            return;
        };
        let mut state = AnnotationDialogState {
            node: id,
            text: String::new(),
            font_family: default_annotation_font(),
            font_size: 10.0,
            bold: false,
            italic: false,
            underline: false,
            strikethrough: false,
            color: ANNOT_TEXT,
            align: TextAlignH::Left,
            list: AnnotationList::None,
            undo: Vec::new(),
            redo: Vec::new(),
            last_text: String::new(),
        };
        if let Some(a) = &node.annotation {
            state.text = a.text.clone();
            if let Some(font) = a.font_family.clone() {
                state.font_family = font;
            }
            if let Some(size) = a.font_size {
                state.font_size = size;
            }
            state.bold = a.bold;
            state.italic = a.italic;
            state.underline = a.underline;
            state.strikethrough = a.strikethrough;
            if let Some(color) = a.color {
                state.color = color;
            }
            state.align = a.align;
            state.list = a.list;
        }
        state.last_text = state.text.clone();
        self.annotation_dialog = Some(state);
    }

    /// 插入/编辑注释：顶部富文本工具条，中间大文本框，右下角取消 / 确定。
    pub(crate) fn draw_annotation_modal(&mut self, ctx: &egui::Context) {
        let Some(mut state) = self.annotation_dialog.take() else {
            return;
        };
        let mut window_open = true;
        let mut confirm = false;
        let mut cancel = false;

        // 文字发生变化时记入撤销栈（上限 100 步），清空重做栈。
        if state.text != state.last_text {
            state.undo.push(state.last_text.clone());
            if state.undo.len() > 100 {
                state.undo.remove(0);
            }
            state.redo.clear();
            state.last_text = state.text.clone();
        }

        egui::Window::new("插入注释")
            .id(egui::Id::NULL.with("markd_architecture_annotation"))
            .open(&mut window_open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .fixed_size(egui::vec2(660.0, 430.0))
            .show(ctx, |ui| {
                let dark = ui.visuals().dark_mode;
                let fg = if dark {
                    egui::Color32::from_rgb(226, 232, 240)
                } else {
                    ANNOT_TEXT
                };
                // 顶部工具栏：撤销/重做、字体、字号、B I U S、颜色、对齐、列表、清除格式、图片、表格。
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(3.0, 3.0);
                    let undo_ok = !state.undo.is_empty();
                    if ui
                        .add_enabled(undo_ok, egui::Button::new("↶").frame(false))
                        .on_hover_text("撤销")
                        .clicked()
                        && let Some(prev) = state.undo.pop()
                    {
                        state.redo.push(state.text.clone());
                        state.text = prev.clone();
                        state.last_text = prev;
                    }
                    let redo_ok = !state.redo.is_empty();
                    if ui
                        .add_enabled(redo_ok, egui::Button::new("↷").frame(false))
                        .on_hover_text("重做")
                        .clicked()
                        && let Some(next) = state.redo.pop()
                    {
                        state.undo.push(state.text.clone());
                        state.text = next.clone();
                        state.last_text = next;
                    }
                    ui.separator();
                    egui::ComboBox::from_id_salt("arch_annot_font")
                        .width(156.0)
                        .selected_text(
                            egui::RichText::new(font_display_name(&state.font_family)).size(12.0),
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
                    egui::ComboBox::from_id_salt("arch_annot_size")
                        .width(46.0)
                        .selected_text(
                            egui::RichText::new(annot_size_label(state.font_size)).size(12.0),
                        )
                        .show_ui(ui, |ui| {
                            for size in ANNOT_SIZES {
                                ui.selectable_value(
                                    &mut state.font_size,
                                    *size,
                                    annot_size_label(*size),
                                );
                            }
                        });
                    ui.separator();
                    annot_toggle(
                        ui,
                        egui::RichText::new("B").size(15.0).strong(),
                        &mut state.bold,
                    );
                    annot_toggle(
                        ui,
                        egui::RichText::new("I").size(15.0).italics(),
                        &mut state.italic,
                    );
                    annot_toggle(
                        ui,
                        egui::RichText::new("U").size(15.0).underline(),
                        &mut state.underline,
                    );
                    annot_toggle(
                        ui,
                        egui::RichText::new("S").size(15.0).strikethrough(),
                        &mut state.strikethrough,
                    );
                    // 字体颜色：A + 底部色条，点开是常用色板 + 自定义取色。
                    egui::ComboBox::from_id_salt("arch_annot_color")
                        .width(34.0)
                        .selected_text(
                            egui::RichText::new("A")
                                .size(14.0)
                                .strong()
                                .color(state.color),
                        )
                        .show_ui(ui, |ui| {
                            ui.set_width(180.0);
                            let palette = [
                                ANNOT_TEXT,
                                egui::Color32::from_rgb(220, 38, 38),
                                egui::Color32::from_rgb(234, 88, 12),
                                egui::Color32::from_rgb(22, 163, 74),
                                egui::Color32::from_rgb(37, 99, 235),
                                egui::Color32::from_rgb(124, 58, 237),
                                egui::Color32::from_rgb(100, 116, 139),
                                egui::Color32::from_rgb(255, 255, 255),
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
                                                ANNOT_ACCENT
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
                                    ("arch_annotation_color",),
                                    &picker_theme(ui),
                                    &mut state.color,
                                );
                            });
                        });
                    // 对齐方式下拉。
                    egui::ComboBox::from_id_salt("arch_annot_align")
                        .width(42.0)
                        .selected_text(match state.align {
                            TextAlignH::Left => "左",
                            TextAlignH::Center => "中",
                            TextAlignH::Right => "右",
                        })
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut state.align, TextAlignH::Left, "左对齐");
                            ui.selectable_value(&mut state.align, TextAlignH::Center, "居中对齐");
                            ui.selectable_value(&mut state.align, TextAlignH::Right, "右对齐");
                        });
                    let mut bullet = state.list == AnnotationList::Bullet;
                    if annot_toggle(ui, egui::RichText::new("•≡").size(13.0), &mut bullet) {
                        state.list = if bullet {
                            AnnotationList::Bullet
                        } else {
                            AnnotationList::None
                        };
                    }
                    let mut numbered = state.list == AnnotationList::Numbered;
                    if annot_toggle(ui, egui::RichText::new("1.").size(13.0), &mut numbered) {
                        state.list = if numbered {
                            AnnotationList::Numbered
                        } else {
                            AnnotationList::None
                        };
                    }
                    // 清除格式：保留文字，恢复默认字体/字号/颜色和字形。
                    if ui
                        .button(egui::RichText::new("ab").strikethrough())
                        .on_hover_text("清除格式")
                        .clicked()
                    {
                        state.font_family = default_annotation_font();
                        state.font_size = 10.0;
                        state.bold = false;
                        state.italic = false;
                        state.underline = false;
                        state.strikethrough = false;
                        state.color = ANNOT_TEXT;
                        state.align = TextAlignH::Left;
                        state.list = AnnotationList::None;
                    }
                    ui.separator();
                    if ui.button("▧").on_hover_text("插入图片").clicked() {
                        state.text.push_str("［图片］");
                    }
                    if ui.button("▦").on_hover_text("插入表格").clicked() {
                        state.text.push_str("| 列1 | 列2 |\n| --- | --- |\n|  |  |");
                    }
                    let _ = fg;
                });

                ui.add_space(6.0);
                // 中间：大文本编辑区，字体大小和颜色随工具栏即时生效。
                let edit_id = egui::Id::NULL.with("arch_annotation_input");
                let frame = egui::Frame::new()
                    .fill(ui.visuals().extreme_bg_color)
                    .stroke(egui::Stroke::new(
                        1.0,
                        ui.visuals().widgets.inactive.bg_stroke.color,
                    ))
                    .corner_radius(4.0)
                    .inner_margin(egui::Margin::same(8));
                let response = frame.show(ui, |ui| {
                    let font = egui::FontId::new(
                        state.font_size.clamp(8.0, 72.0),
                        egui::FontFamily::Proportional,
                    );
                    let edit = egui::TextEdit::multiline(&mut state.text)
                        .id(edit_id)
                        .hint_text("我是注释")
                        .font(font)
                        .text_color(if dark { fg } else { state.color })
                        .desired_rows(12)
                        .desired_width(f32::INFINITY)
                        .frame(egui::Frame::NONE);
                    ui.add_sized(egui::vec2(ui.available_width(), 282.0), edit)
                });
                if !ui.memory(|m| m.has_focus(edit_id)) && state.text.is_empty() {
                    response.inner.request_focus();
                }

                ui.add_space(10.0);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add(
                            egui::Button::new(
                                egui::RichText::new("确定")
                                    .strong()
                                    .color(egui::Color32::WHITE),
                            )
                            .fill(ANNOT_ACCENT)
                            .min_size(egui::vec2(82.0, 32.0)),
                        )
                        .clicked()
                    {
                        confirm = true;
                    }
                    if ui
                        .add(
                            egui::Button::new(egui::RichText::new("取消").color(fg))
                                .fill(if dark {
                                    egui::Color32::from_rgb(55, 61, 74)
                                } else {
                                    egui::Color32::from_rgb(241, 245, 249)
                                })
                                .min_size(egui::vec2(82.0, 32.0)),
                        )
                        .clicked()
                    {
                        cancel = true;
                    }
                });
            });

        if confirm {
            let text = state.text.trim_end().to_string();
            if self.graph.node(state.node).is_some() {
                if state.font_family.starts_with("sys:") {
                    let family = state.font_family.clone();
                    select_font(ctx, &mut state.font_family, &mut self.recent_fonts, &family);
                }
                let new_annot = if text.trim().is_empty() {
                    None
                } else {
                    Some(ArchAnnotation {
                        text,
                        font_family: Some(state.font_family.clone()),
                        font_size: Some(state.font_size),
                        bold: state.bold,
                        italic: state.italic,
                        underline: state.underline,
                        strikethrough: state.strikethrough,
                        color: Some(state.color),
                        align: state.align,
                        list: state.list,
                    })
                };
                let old = self
                    .graph
                    .node(state.node)
                    .and_then(|n| n.annotation.clone());
                if old != new_annot {
                    self.canvas.push_history(&self.graph);
                    if let Some(node) = self.graph.node_mut(state.node) {
                        node.annotation = new_annot;
                    }
                }
            }
            self.annotation_dialog = None;
        } else if cancel || !window_open {
            self.annotation_dialog = None;
        } else {
            self.annotation_dialog = Some(state);
        }
    }
}
