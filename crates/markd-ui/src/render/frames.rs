//! 面板与代码块外框样式。

use super::*;

pub(crate) fn panel_frame(theme: &Theme) -> egui::Frame {
    egui::Frame::NONE
        .fill(theme.code_bg)
        .corner_radius(6.0)
        .inner_margin(12.0)
}

/// 代码块功能栏与代码区之间的细分隔线。
pub(crate) fn code_divider(ui: &mut egui::Ui, theme: &Theme) {
    let (rect, _) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 1.0), egui::Sense::hover());
    ui.painter().rect_filled(rect, 0.0, theme.border);
}

/// Front Matter「部分源码模式」里露出的 `---` 围栏行（只读）。
///
/// 编辑缓冲里只有 yaml 正文，围栏是 `EditKind::rebuild` 写回时补的语法，所以这一行
/// 不像正文那样可编辑——与行内 `**` / `==` 在光标落入时露出是同一个口径：看得见
/// 标记，但光标放不进去。只在编辑态画（点进 YAML Front Matter 的编辑区就出现），
/// 渲染态仍然只看得到内容。
///
/// 字体/字号必须与 yaml 正文一致（`theme.mono` + 等宽），`item_spacing.y` 归零，
/// 三行才拼得像同一段源码，而不是「围栏 + 空档 + 正文」。
pub(crate) fn front_matter_fence(ui: &mut egui::Ui, theme: &Theme) {
    ui.spacing_mut().item_spacing.y = 0.0;
    ui.label(
        egui::RichText::new("---")
            .font(egui::FontId::monospace(theme.mono))
            .color(theme.dim),
    );
}

/// 闭合围栏：画在 yaml 正文最后一行之下，但不占布局。
///
/// 编辑框的 `desired_rows` 比正文多留一行（与渲染态的末尾空行等高），这一行正好
/// 放闭合围栏——直接排一个 widget 的话围栏会落到那行空档**之下**，看起来像源码
/// 里凭空多了一个空行。
pub(crate) fn front_matter_fence_below(
    ui: &egui::Ui,
    out: &egui::text_edit::TextEditOutput,
    theme: &Theme,
) {
    let Some(row) = out.galley.rows.last() else {
        return;
    };
    ui.painter().text(
        out.galley_pos + egui::vec2(0.0, row.max_y()),
        egui::Align2::LEFT_TOP,
        "---",
        egui::FontId::monospace(theme.mono),
        theme.dim,
    );
}

/// 代码块顶部功能栏的背景框：比显示区深一档（`code_header`），横贯盒子宽度。
pub(crate) fn code_header_frame(theme: &Theme) -> egui::Frame {
    egui::Frame::NONE
        .fill(theme.code_header)
        .corner_radius(4.0)
        .inner_margin(egui::Margin::symmetric(8, 4))
}

/// 叠在「不透明面板内容之上」的选区底色。
///
/// 代码块、表格单元格这些块画在自己的面板底色上，垫在下层的选区色会被面板盖掉，
/// 所以改用同色半透明盖在文字上面：文字依然清晰，又能看出选中了哪几行 / 哪几格。
pub(crate) fn selection_overlay(theme: &Theme) -> egui::Color32 {
    let c = theme.selection;
    egui::Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), 110)
}
