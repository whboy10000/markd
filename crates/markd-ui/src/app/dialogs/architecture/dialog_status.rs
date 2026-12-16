use super::*;

impl ArchitectureDialog {
    /// 跨整个窗口的底部状态栏：统计、视图导航、缩放。
    pub(crate) fn draw_status_bar(&mut self, ui: &mut egui::Ui) {
        let word_count: usize = self
            .graph
            .nodes()
            .map(|(_, node)| node.text.chars().count())
            .sum::<usize>()
            + self
                .graph
                .edges()
                .iter()
                .map(|edge| edge.label.chars().count())
                .sum::<usize>();
        let shape_count = self.graph.node_count();
        // 工作区 horizontal 之后 available_width 可能比 clip_rect 宽几十像素，
        // 右对齐控件会被窗口裁掉；状态栏必须严格贴着 clip_rect。
        let clip = ui.clip_rect();
        let status_rect = egui::Rect::from_min_size(
            egui::pos2(clip.left(), clip.bottom() - ARCH_STATUS_H),
            egui::vec2(clip.width(), ARCH_STATUS_H),
        );
        let mut status_ui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(status_rect)
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
        );
        {
            status_ui.label(format!("字数：{word_count}"));
            status_ui.label(format!("图形数：{shape_count}"));
            status_ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("复位").clicked() {
                    self.canvas.reset_view();
                }
                ui.label(format!("{}%", (self.canvas.zoom * 100.0) as u32));
                if ui.button("+").clicked() {
                    self.canvas.zoom_by(1.15);
                }
                let mut zoom = self.canvas.zoom;
                let slider = ui.add_sized(
                    egui::vec2(140.0, 16.0),
                    egui::Slider::new(&mut zoom, 0.25..=2.5).show_value(false),
                );
                if slider.changed() {
                    self.canvas.zoom_by(zoom / self.canvas.zoom);
                }
                if ui.button("−").clicked() {
                    self.canvas.zoom_by(1.0 / 1.15);
                }
                if view_nav_button(ui, self.canvas.minimap_open) {
                    self.canvas.minimap_open = !self.canvas.minimap_open;
                }
            });
        }
    }
}
