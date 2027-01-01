//! 底部状态栏的终端开关按钮。
//!
//! 终端按钮原先放在标题栏右上角，现统一收拢到底部状态栏、位于通知铃铛左侧；
//! 样式与铃铛保持一致：无边框幽灵图标按钮，悬停 / 终端展开时铺柔和圆角底。

use super::*;

/// 终端按钮的固定交互 Id，供测试按位置点击。
pub(super) const BUTTON_ID: &str = "markd_status_terminal_button";

fn rgba(c: Color32, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), a)
}

/// 状态栏里的终端开关按钮：幽灵风格，悬停 / 展开时高亮。
pub(super) fn button(
    ui: &mut egui::Ui,
    theme: &Theme,
    pal: &ToolbarPalette,
    icons: &mut crate::icons::IconCache,
    open: bool,
) -> egui::Response {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(28.0, 24.0), egui::Sense::hover());
    let resp = ui.interact(rect, egui::Id::unique(BUTTON_ID), egui::Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if !ui.is_rect_visible(rect) {
        return resp;
    }
    let dark = theme.kind.is_dark();
    let (bg, fg) = if open {
        (rgba(theme.accent, if dark { 42 } else { 26 }), theme.accent)
    } else if resp.hovered() {
        (pal.hover_bg, pal.ink)
    } else {
        (Color32::TRANSPARENT, pal.tool_label)
    };
    if bg.a() > 0 {
        ui.painter().rect_filled(rect, 8.0, bg);
    }
    icons.paint_ui(
        ui,
        egui::Rect::from_center_size(rect.center(), egui::vec2(16.0, 16.0)),
        "arch:terminal-fill",
        16.0,
        fg,
    );
    resp.on_hover_text("终端 (Cmd/Ctrl+J)")
}
