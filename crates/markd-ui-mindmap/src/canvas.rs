use crate::prelude::*;
use super::*;


pub fn draw_mindmap(ui: &mut egui::Ui, code: &str, theme: &Theme) -> egui::Response {
    // 正文预览同样使用自动布局，忽略历史版本留下的手动坐标，避免节点重叠。
    let mut style = parse_mind_style(code);
    style.clear_positions();
    paint_mindmap(ui, code, theme, &style, None, false, false, 1.0, None, None).response
}

/// 画布编辑器专用：返回点击/双击命中的节点及其矩形。
pub fn mindmap_canvas(
    ui: &mut egui::Ui,
    code: &str,
    theme: &Theme,
    style: &MindStyle,
    selected_line: Option<usize>,
    select_all: bool,
    zoom: f32,
    viewport_h: Option<f32>,
    editing_line: Option<usize>,
) -> MindCanvasOut {
    paint_mindmap(
        ui,
        code,
        theme,
        style,
        selected_line,
        select_all,
        true,
        zoom,
        viewport_h,
        editing_line,
    )
}
