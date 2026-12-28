//! 工具条「高亮」按钮的高亮颜色小弹窗。
//!
//! 与字体颜色/项目统一拾色器共用同一个小窗口：顶部是「默认高亮」与
//! 「清除高亮」两个快捷动作，下面是统一的 HSV 选色区与样本色板。
//! 取色在鼠标松开后提交，避免连续拖动时反复写文档。

use super::font_color_picker::{alpha, mix, popup_frame};
use super::*;

/// 弹窗返回给应用层的动作。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum HighlightAction {
    /// 套用跟随主题的 `==…==` 高亮（与菜单 / 快捷键同一个行为）。
    Default,
    /// 给选区（或当前整行）写 `<span style="background:#RRGGBB">`。
    Apply([u8; 3]),
    /// 移除自定义背景高亮或 `==…==` 高亮。
    Clear,
}

fn quick_button(ui: &mut egui::Ui, theme: &Theme, label: &str, active: bool) -> egui::Response {
    let w = (ui.available_width() - 6.0) * 0.5;
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, 26.0), egui::Sense::click());
    let c = markd_ui_color_picker::PickerColors::from_theme(theme);
    let hover = ui
        .ctx()
        .animate_bool_with_time(resp.id.with("h"), resp.hovered(), 0.12);
    let fill = if active {
        alpha(theme.accent, 0.16 + 0.06 * hover)
    } else {
        mix(c.control, c.control_hover, hover)
    };
    ui.painter().rect_filled(rect, 6.0, fill);
    if active {
        ui.painter().rect_stroke(
            rect,
            6.0,
            egui::Stroke::new(1.0, alpha(theme.accent, 0.45)),
            egui::StrokeKind::Inside,
        );
    }
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        label,
        egui::FontId::proportional(12.0),
        if active { theme.accent } else { c.text },
    );
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn highlight_panel(
    ui: &mut egui::Ui,
    theme: &Theme,
    dialog: &mut HighlightDialog,
    selected: Option<[u8; 3]>,
    default_active: bool,
) -> Option<HighlightAction> {
    let mut picked = None;
    ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
    ui.set_width(markd_ui_color_picker::PANEL_WIDTH);

    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        if quick_button(ui, theme, "默认高亮", default_active).clicked() {
            picked = Some(HighlightAction::Default);
        }
        if quick_button(ui, theme, "清除高亮", false).clicked() {
            picked = Some(HighlightAction::Clear);
        }
    });
    if picked.is_some() {
        return picked;
    }
    ui.add_space(6.0);

    let seed = selected.unwrap_or_else(|| {
        let c = theme.highlight_bg();
        [c.r(), c.g(), c.b()]
    });
    let mut rgb = dialog.pending_rgb.unwrap_or(seed);
    let out = markd_ui_color_picker::panel(ui, "highlight_picker", theme, &mut rgb);
    if out.changed {
        dialog.pending_rgb = Some(rgb);
    }
    let released = ui.ctx().input(|i| i.pointer.any_released());
    if released {
        if let Some(rgb) = dialog.pending_rgb.take() {
            return Some(HighlightAction::Apply(rgb));
        }
    }
    picked
}

/// 在工具条「高亮」按钮下方展开统一拾色器小窗口。
pub(super) fn highlight_popup(
    button: &egui::Response,
    theme: &Theme,
    dialog: &mut HighlightDialog,
    selected: Option<[u8; 3]>,
    default_active: bool,
) -> Option<HighlightAction> {
    let mut is_open = dialog.open;
    let mut picked = None;
    let pos = markd_ui_color_picker::anchored_pos(
        button,
        egui::vec2(
            markd_ui_color_picker::PANEL_WIDTH + 20.0,
            markd_ui_color_picker::POPUP_HEIGHT + 32.0,
        ),
        5.0,
    );
    let shown = egui::Popup::from_response(button)
        .open_bool(&mut is_open)
        .at_position(pos)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .width(markd_ui_color_picker::PANEL_WIDTH)
        .gap(5.0)
        .frame(popup_frame(theme))
        .show(|ui| {
            picked = highlight_panel(ui, theme, dialog, selected, default_active);
        });
    dialog.last_rect = shown.map(|r| r.response.rect.expand(10.0));
    if picked.is_none() && !is_open {
        if let Some(rgb) = dialog.pending_rgb.take() {
            picked = Some(HighlightAction::Apply(rgb));
        }
    }
    dialog.open = is_open && picked.is_none();
    if picked.is_some() {
        dialog.open = false;
    }
    picked
}
