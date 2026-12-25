//! 工具条「高亮」按钮的颜色选择小弹窗。
//!
//! 视觉与交互对齐刚重做的字体颜色弹窗：主题卡片底、圆角与投影一致，
//! 顶部是跟随主题的「默认高亮」（`==…==`），中间是 5 个与选区快捷栏
//! 相同的高亮色块，底部是「清除高亮」。

use super::font_color_picker::{alpha, mix, popup_frame, rgb_hex, section_label, subtle_divider};
use super::*;

const POPUP_WIDTH: f32 = 268.0;
const POPUP_INNER: f32 = 12.0;
const SWATCH: f32 = 24.0;
const SWATCH_GAP: f32 = 6.0;
const ROW_H: f32 = 36.0;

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

fn default_row(ui: &mut egui::Ui, theme: &Theme, active: bool) -> egui::Response {
    let width = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, 34.0), egui::Sense::click());
    let hover = ui
        .ctx()
        .animate_bool_with_time(resp.id.with("h"), resp.hovered(), 0.13);
    let down = resp.is_pointer_button_down_on();
    let p = ui.painter();
    if active {
        p.rect_filled(rect, egui::CornerRadius::same(9), alpha(theme.accent, 0.10));
        p.rect_stroke(
            rect,
            egui::CornerRadius::same(9),
            egui::Stroke::new(1.0, alpha(theme.accent, 0.30)),
            egui::StrokeKind::Inside,
        );
    }
    if hover > 0.001 || down {
        let a = if down {
            0.16
        } else if active {
            0.05 * hover
        } else {
            0.09 * hover
        };
        p.rect_filled(rect, egui::CornerRadius::same(9), alpha(theme.accent, a));
    }
    let tile = egui::Rect::from_center_size(
        egui::pos2(rect.left() + 22.0, rect.center().y),
        egui::Vec2::splat(26.0),
    );
    let hl = theme.highlight_bg();
    p.rect_filled(tile, egui::CornerRadius::same(7), hl);
    p.rect_stroke(
        tile,
        egui::CornerRadius::same(7),
        egui::Stroke::new(1.0, mix(theme.border, theme.text, 0.06)),
        egui::StrokeKind::Inside,
    );
    p.text(
        tile.center(),
        egui::Align2::CENTER_CENTER,
        "H",
        egui::FontId::proportional(13.5),
        theme.highlight_fg(),
    );
    p.text(
        egui::pos2(rect.left() + 44.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        "默认高亮",
        egui::FontId::proportional(13.0),
        theme.text,
    );
    p.text(
        egui::pos2(rect.right() - 8.0, rect.center().y),
        egui::Align2::RIGHT_CENTER,
        if active { "已启用" } else { "跟随主题" },
        egui::FontId::proportional(10.5),
        if active {
            mix(theme.dim, theme.accent, 0.55)
        } else {
            alpha(theme.dim, 0.78)
        },
    );
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text("套用跟随主题色的 ==文字== 高亮")
}

fn color_circle(
    ui: &mut egui::Ui,
    theme: &Theme,
    rgb: [u8; 3],
    name: &str,
    selected: bool,
    cell_w: f32,
) -> egui::Response {
    let (cell, resp) = ui.allocate_exact_size(egui::vec2(cell_w, ROW_H), egui::Sense::click());
    let hover = ui
        .ctx()
        .animate_bool_with_time(resp.id.with("h"), resp.hovered(), 0.12);
    let down = resp.is_pointer_button_down_on();
    let p = ui.painter();
    if hover > 0.001 || down {
        let a = if down { 0.16 } else { 0.08 * hover };
        p.rect_filled(cell, egui::CornerRadius::same(12), alpha(theme.accent, a));
    }
    let scale = if down { 0.93 } else { 1.0 + 0.05 * hover };
    let center = cell.center() - egui::vec2(0.0, 0.8 * hover);
    let r = SWATCH * 0.5 * scale;
    let fill = egui::Color32::from_rgb(rgb[0], rgb[1], rgb[2]);
    p.circle_filled(center, r, fill);
    p.circle_stroke(
        center,
        r,
        egui::Stroke::new(1.0, mix(theme.border, theme.text, 0.10)),
    );
    if selected {
        p.circle_stroke(center, r + 2.2, egui::Stroke::new(1.7, theme.accent));
        let lum = rgb[0] as f32 * 0.299 + rgb[1] as f32 * 0.587 + rgb[2] as f32 * 0.114;
        let ink = if lum > 150.0 {
            egui::Color32::from_gray(28)
        } else {
            egui::Color32::WHITE
        };
        let stroke = egui::Stroke::new(1.7, ink);
        p.line_segment(
            [
                center + egui::vec2(-3.4, 0.0),
                center + egui::vec2(-0.9, 2.5),
            ],
            stroke,
        );
        p.line_segment(
            [
                center + egui::vec2(-0.9, 2.5),
                center + egui::vec2(3.6, -2.6),
            ],
            stroke,
        );
    } else if hover > 0.01 {
        p.circle_stroke(
            center,
            r + 2.0,
            egui::Stroke::new(1.0, alpha(theme.accent, 0.35 * hover)),
        );
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(format!("{name} · #{}", rgb_hex(rgb)))
}

fn clear_row(ui: &mut egui::Ui, theme: &Theme) -> egui::Response {
    let width = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, 30.0), egui::Sense::click());
    let hover = ui
        .ctx()
        .animate_bool_with_time(resp.id.with("h"), resp.hovered(), 0.12);
    let down = resp.is_pointer_button_down_on();
    let p = ui.painter();
    if hover > 0.001 || down {
        let a = if down { 0.16 } else { 0.09 * hover };
        p.rect_filled(rect, egui::CornerRadius::same(8), alpha(theme.accent, a));
    }
    let tile = egui::Rect::from_center_size(
        egui::pos2(rect.left() + 20.0, rect.center().y),
        egui::Vec2::splat(22.0),
    );
    p.rect_filled(
        tile,
        egui::CornerRadius::same(6),
        alpha(theme.accent, 20.0 / 255.0),
    );
    let c = tile.center();
    let stroke = egui::Stroke::new(1.4, theme.accent);
    p.circle_stroke(c, 5.6, stroke);
    p.line_segment(
        [c + egui::vec2(-4.8, 4.8), c + egui::vec2(4.8, -4.8)],
        stroke,
    );
    p.text(
        egui::pos2(rect.left() + 39.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        "清除高亮",
        egui::FontId::proportional(12.5),
        theme.text,
    );
    p.text(
        egui::pos2(rect.right() - 8.0, rect.center().y),
        egui::Align2::RIGHT_CENTER,
        "移除当前底色",
        egui::FontId::proportional(10.5),
        alpha(theme.dim, 0.75),
    );
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text("移除当前文字上的高亮")
}

fn highlight_panel(
    ui: &mut egui::Ui,
    theme: &Theme,
    selected: Option<[u8; 3]>,
    default_active: bool,
) -> Option<HighlightAction> {
    let mut picked = None;
    ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
    ui.set_width(POPUP_WIDTH - POPUP_INNER * 2.0);

    if default_row(ui, theme, default_active).clicked() {
        picked = Some(HighlightAction::Default);
    }
    subtle_divider(ui, theme, 7.0, 7.0);

    section_label(ui, theme, "高亮颜色");
    ui.add_space(4.0);
    let content_w = ui.available_width();
    let colors = markd_ui_selbar::MARK_COLORS;
    let cell_w =
        (content_w - SWATCH_GAP * (colors.len().saturating_sub(1)) as f32) / colors.len() as f32;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = SWATCH_GAP;
        for (rgb, name) in colors {
            let resp = color_circle(ui, theme, rgb, name, selected == Some(rgb), cell_w);
            if resp.clicked() {
                picked = Some(HighlightAction::Apply(rgb));
            }
        }
    });

    subtle_divider(ui, theme, 6.0, 5.0);
    if clear_row(ui, theme).clicked() {
        picked = Some(HighlightAction::Clear);
    }
    picked
}

/// 在工具条「高亮」按钮下方展开颜色选择弹窗。
pub(super) fn highlight_popup(
    button: &egui::Response,
    theme: &Theme,
    dialog: &mut HighlightDialog,
    selected: Option<[u8; 3]>,
    default_active: bool,
) -> Option<HighlightAction> {
    let mut is_open = dialog.open;
    let mut picked = None;
    let shown = egui::Popup::from_response(button)
        .open_bool(&mut is_open)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .width(POPUP_WIDTH)
        .gap(4.0)
        .frame(popup_frame(theme))
        .show(|ui| {
            picked = highlight_panel(ui, theme, selected, default_active);
        });
    dialog.last_rect = shown.map(|r| r.response.rect.expand(10.0));
    dialog.open = is_open && picked.is_none();
    if picked.is_some() {
        dialog.open = false;
    }
    picked
}
