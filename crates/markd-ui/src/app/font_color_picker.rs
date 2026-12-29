//! 工具条「字体颜色」按钮的统一拾色器小窗口。
//!
//! 外观与交互与项目统一拾色器（`markd-ui-color-picker`）一致：顶部保留
//! 「默认（带默认字色与色值）」与「取色器」两个快捷动作，下面是 HSV 选色区、
//! 色相条、Hex/RGB 输入与分组样本色板。拖动取色时延迟到松开鼠标再应用，
//! 避免连续写文档破坏撤销栈。

use super::*;

/// 弹窗返回给应用层的动作。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum FontColorAction {
    Apply([u8; 3]),
    Auto,
    Eyedropper,
}

pub(super) fn alpha(c: egui::Color32, a: f32) -> egui::Color32 {
    egui::Color32::from_rgba_unmultiplied(
        c.r(),
        c.g(),
        c.b(),
        (a.clamp(0.0, 1.0) * 255.0).round() as u8,
    )
}

pub(super) fn mix(a: egui::Color32, b: egui::Color32, t: f32) -> egui::Color32 {
    let t = t.clamp(0.0, 1.0);
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    egui::Color32::from_rgb(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()))
}

pub(super) fn popup_frame(theme: &Theme) -> egui::Frame {
    markd_ui_color_picker::frame(theme)
}

/// 拾色器上方的一枚紧凑快捷按钮。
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

/// 默认字体颜色快捷按钮：同时展示默认色块与 Hex 色值，点击即恢复默认字色。
fn default_color_button(
    ui: &mut egui::Ui,
    theme: &Theme,
    default_rgb: [u8; 3],
) -> egui::Response {
    let w = (ui.available_width() - 6.0) * 0.5;
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, 26.0), egui::Sense::click());
    let c = markd_ui_color_picker::PickerColors::from_theme(theme);
    let hover = ui
        .ctx()
        .animate_bool_with_time(resp.id.with("h"), resp.hovered(), 0.12);
    ui.painter()
        .rect_filled(rect, 6.0, mix(c.control, c.control_hover, hover));

    // 左侧色块直接展示当前主题的默认文字颜色。
    let swatch = egui::Rect::from_min_size(
        egui::pos2(rect.left() + 9.0, rect.center().y - 6.0),
        egui::vec2(12.0, 12.0),
    );
    ui.painter().rect_filled(
        swatch,
        3.0,
        egui::Color32::from_rgb(default_rgb[0], default_rgb[1], default_rgb[2]),
    );
    ui.painter().rect_stroke(
        swatch,
        3.0,
        egui::Stroke::new(1.0, alpha(c.border, 0.9)),
        egui::StrokeKind::Inside,
    );
    ui.painter().text(
        egui::pos2(rect.left() + 27.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        "默认",
        egui::FontId::proportional(11.5),
        c.text,
    );
    let hex = format!(
        "#{:02X}{:02X}{:02X}",
        default_rgb[0], default_rgb[1], default_rgb[2]
    );
    ui.painter().text(
        egui::pos2(rect.right() - 8.0, rect.center().y),
        egui::Align2::RIGHT_CENTER,
        &hex,
        egui::FontId::proportional(10.0),
        c.muted,
    );
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(format!("恢复默认字体颜色 {hex}"))
}

/// 当前主题的默认文字颜色（RGB）。
fn theme_text_rgb(theme: &Theme) -> [u8; 3] {
    let [r, g, b, _] = theme.text.to_srgba_unmultiplied();
    [r, g, b]
}

/// 展开状态的双按钮行（默认 / 取色器）。
fn action_row(ui: &mut egui::Ui, theme: &Theme) -> Option<FontColorAction> {
    let mut picked = None;
    let default_rgb = theme_text_rgb(theme);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        if default_color_button(ui, theme, default_rgb).clicked() {
            picked = Some(FontColorAction::Auto);
        }
        if quick_button(ui, theme, "取色器", false).clicked() {
            picked = Some(FontColorAction::Eyedropper);
        }
    });
    picked
}

/// 拾色器主体：更新 `dialog.rgb`，并在鼠标松开/弹窗关闭时给出 `Apply`。
fn font_color_panel(
    ui: &mut egui::Ui,
    theme: &Theme,
    dialog: &mut FontColorDialog,
) -> Option<FontColorAction> {
    ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
    ui.set_width(markd_ui_color_picker::PANEL_WIDTH);

    if let Some(action) = action_row(ui, theme) {
        return Some(action);
    }
    ui.add_space(6.0);

    let mut rgb = dialog.rgb;
    let out = markd_ui_color_picker::panel(ui, "font_color_picker", theme, &mut rgb);
    if out.changed {
        dialog.rgb = rgb;
        dialog.pending_rgb = Some(rgb);
    }
    if out.eyedropper {
        return Some(FontColorAction::Eyedropper);
    }
    let released = ui.ctx().input(|i| i.pointer.any_released());
    if released {
        if let Some(rgb) = dialog.pending_rgb.take() {
            return Some(FontColorAction::Apply(rgb));
        }
    }
    None
}

/// 在工具条「字体颜色」按钮下方展开统一拾色器小窗口。
pub(super) fn font_color_popup(
    button: &egui::Response,
    theme: &Theme,
    dialog: &mut FontColorDialog,
) -> Option<FontColorAction> {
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
            picked = font_color_panel(ui, theme, dialog);
        });
    let _ = shown;
    if picked.is_none() {
        if !is_open {
            if let Some(rgb) = dialog.pending_rgb.take() {
                picked = Some(FontColorAction::Apply(rgb));
            }
        }
    }
    dialog.open = is_open && picked.is_none();
    if picked.is_some() {
        dialog.open = false;
    }
    picked
}

/// 工具条折叠或不在「开始」页时，从菜单/快捷键打开的字体颜色退回到居中浮窗，
/// 复用同一套拾色器内容。
pub(super) fn font_color_fallback(
    ctx: &egui::Context,
    theme: &Theme,
    dialog: &mut FontColorDialog,
) -> Option<FontColorAction> {
    if !dialog.open {
        return None;
    }
    let mut window_open = true;
    let mut picked = None;
    egui::Window::new("字体颜色")
        .collapsible(false)
        .resizable(false)
        .open(&mut window_open)
        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .show(ctx, |ui| {
            picked = font_color_panel(ui, theme, dialog);
        });
    if picked.is_some() || !window_open {
        if picked.is_none() {
            if let Some(rgb) = dialog.pending_rgb.take() {
                picked = Some(FontColorAction::Apply(rgb));
            }
        }
        dialog.open = false;
    }
    picked
}
