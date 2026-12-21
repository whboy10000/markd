use super::*;

/// 「插入评论」弹窗状态：评论挂在哪个节点上 + 正在编辑的文本。
#[derive(Clone, Debug)]
pub(crate) struct CommentDialogState {
    pub node: markd_ui_architecture::NodeId,
    pub text: String,
}

const COMMENT_ACCENT: egui::Color32 = egui::Color32::from_rgb(0, 122, 255);

impl ArchitectureDialog {
    /// 为当前选中的节点打开评论弹窗（已有评论则回填供修改）。
    pub(crate) fn open_comment_dialog_for_selection(&mut self) {
        let Some(id) = self
            .canvas
            .selected
            .or_else(|| self.canvas.selected_nodes.iter().next().copied())
        else {
            self.image_notice = Some("请先选中要评论的节点".to_string());
            return;
        };
        let Some(node) = self.graph.node(id) else {
            self.image_notice = Some("请先选中要评论的节点".to_string());
            return;
        };
        let text = node.comment.clone().unwrap_or_default();
        self.comment_dialog = Some(CommentDialogState { node: id, text });
    }

    /// 插入/修改节点评论的弹窗：上方多行输入，右下角蓝色「发送」按钮。
    pub(crate) fn draw_comment_modal(&mut self, ctx: &egui::Context) {
        let Some(mut state) = self.comment_dialog.take() else {
            return;
        };
        let mut window_open = true;
        let mut send = false;

        egui::Window::new("插入评论")
            .id(egui::Id::NULL.with("markd_architecture_comment"))
            .open(&mut window_open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .fixed_size(egui::vec2(400.0, 216.0))
            .show(ctx, |ui| {
                ui.add_space(4.0);
                let edit_id = egui::Id::NULL.with("arch_comment_input");
                let focused = ui.memory(|m| m.has_focus(edit_id));
                let frame = egui::Frame::new()
                    .fill(ui.visuals().extreme_bg_color)
                    .stroke(egui::Stroke::new(
                        if focused { 1.6 } else { 1.0 },
                        if focused {
                            COMMENT_ACCENT
                        } else {
                            ui.visuals().widgets.inactive.bg_stroke.color
                        },
                    ))
                    .corner_radius(4.0)
                    .inner_margin(egui::Margin::same(8));
                let response = frame.show(ui, |ui| {
                    let edit = egui::TextEdit::multiline(&mut state.text)
                        .id(edit_id)
                        .desired_rows(6)
                        .desired_width(f32::INFINITY)
                        .frame(egui::Frame::NONE);
                    ui.add_sized(egui::vec2(ui.available_width(), 132.0), edit)
                });
                if !focused && state.text.is_empty() {
                    response.inner.request_focus();
                }
                ui.add_space(10.0);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add(
                            egui::Button::new(
                                egui::RichText::new("发送")
                                    .strong()
                                    .color(egui::Color32::WHITE),
                            )
                            .fill(COMMENT_ACCENT)
                            .min_size(egui::vec2(78.0, 32.0)),
                        )
                        .clicked()
                    {
                        send = true;
                    }
                });
            });

        if send {
            let text = state.text.trim_end().to_string();
            if self.graph.node(state.node).is_some() {
                let old = self
                    .graph
                    .node(state.node)
                    .and_then(|n| n.comment.clone())
                    .unwrap_or_default();
                if old != text {
                    self.canvas.push_history(&self.graph);
                    if let Some(node) = self.graph.node_mut(state.node) {
                        node.comment = if text.trim().is_empty() {
                            None
                        } else {
                            Some(text)
                        };
                    }
                }
            }
            self.comment_dialog = None;
        } else if !window_open {
            self.comment_dialog = None;
        } else {
            self.comment_dialog = Some(state);
        }
    }
}
