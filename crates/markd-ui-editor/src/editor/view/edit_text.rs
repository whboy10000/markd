//! 编辑框小工具：标题块在编辑态额外露出行首 `#` 标记。

use super::super::*;

/// 画出编辑框；标题块在源码标记显示态下额外补上行首 `#`。
///
/// 标题的可编辑缓冲刻意不含 `#`（行内格式的偏移、复制粘贴都按纯文字算），
/// 所以这里把标记画成编辑框左侧的独立标签：光标和选区坐标仍按纯文字计算，
/// 渲染上则与「部分源码模式」一致地露出标题级别。
pub(super) fn show_edit_text(
    ui: &mut egui::Ui,
    te: egui::TextEdit<'_>,
    heading_marker: Option<&(String, egui::FontId)>,
    id: egui::Id,
    theme: &Theme,
) -> egui::widgets::text_edit::TextEditOutput {
    let Some((marker, font)) = heading_marker else {
        return te.show(ui);
    };
    ui.horizontal_top(|ui| {
        // 标记与正文之间留一个紧凑的空格，接近 `# 标题` 的源码间距。
        ui.spacing_mut().item_spacing.x = 4.0;
        let resp = ui.add(
            egui::Label::new(
                egui::RichText::new(marker)
                    .font(font.clone())
                    .color(theme.dim),
            )
            .selectable(false)
            .sense(egui::Sense::click()),
        );
        // 标记本身不可编辑，但点它应该像点正文行首一样把光标放到标题开头。
        if resp.clicked() {
            let mut ts = egui::TextEdit::load_state(ui.ctx(), id).unwrap_or_default();
            ts.cursor.set_char_range(Some(egui::text::CCursorRange::one(
                egui::text::CCursor::new(0),
            )));
            ts.store(ui.ctx(), id);
            ui.ctx().memory_mut(|m| m.request_focus(id));
        }
        te.desired_width(ui.available_width().max(80.0)).show(ui)
    })
    .inner
}
