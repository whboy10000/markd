use super::*;
use markd_ui_architecture::{JumpLogic, JumpStyle};

/// 跳线样式下拉里的选择结果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum JumpChoice {
    Logic(JumpLogic),
    Style(JumpStyle),
}

fn jump_option_row(ui: &mut egui::Ui, checked: bool, label: &str, width: f32) -> bool {
    let text = if checked {
        format!("✓  {label}")
    } else {
        format!("    {label}")
    };
    ui.add(
        egui::Button::new(text)
            .frame(false)
            .min_size(egui::vec2(width, 26.0)),
    )
    .clicked()
}

/// 样式页的「跳线样式」下拉按钮：里面分「设置跳线逻辑」「交点样式」两组选项。
pub(crate) fn jump_dropdown_button(
    ui: &mut egui::Ui,
    logic: JumpLogic,
    style: JumpStyle,
    size: egui::Vec2,
) -> Option<JumpChoice> {
    let mut choice = None;
    let (response, _) = ui
        .push_id("arch_style_jump_dropdown", |ui| {
            egui::containers::menu::MenuButton::from_button(
                egui::Button::new("").min_size(size).frame(false),
            )
            .ui(ui, |ui| {
                ui.set_width(204.0);
                ui.spacing_mut().item_spacing = egui::vec2(0.0, 2.0);
                let weak = ui.visuals().weak_text_color();
                ui.label(egui::RichText::new("设置跳线逻辑").size(11.0).color(weak));
                for item in JumpLogic::ALL {
                    if jump_option_row(ui, logic == item, item.label(), 196.0) {
                        choice = Some(JumpChoice::Logic(item));
                        ui.close();
                    }
                }
                ui.add_space(4.0);
                ui.separator();
                ui.add_space(2.0);
                ui.label(egui::RichText::new("交点样式").size(11.0).color(weak));
                for item in JumpStyle::ALL {
                    if jump_option_row(ui, style == item, item.label(), 196.0) {
                        choice = Some(JumpChoice::Style(item));
                        ui.close();
                    }
                }
            })
        })
        .inner;
    let rect = response.rect;
    let visuals = ui.visuals();
    let fg = visuals.widgets.active.fg_stroke.color;
    let fill = if response.hovered() || response.is_pointer_button_down_on() {
        visuals.widgets.hovered.bg_fill
    } else {
        visuals.widgets.inactive.bg_fill
    };
    let stroke = egui::Stroke::new(1.0, visuals.widgets.noninteractive.bg_stroke.color);
    let painter = ui.painter();
    painter.rect_filled(rect, 5.0, fill);
    painter.rect_stroke(rect, 5.0, stroke, egui::StrokeKind::Inside);
    let icon_rect = egui::Rect::from_center_size(
        rect.center_top() + egui::vec2(0.0, RIBBON_ICON_H * 0.5),
        egui::vec2(24.0, 24.0),
    );
    draw_ribbon_icon(painter, icon_rect, "jump", fg);
    painter.text(
        egui::pos2(
            rect.center().x,
            rect.center_bottom().y - RIBBON_TEXT_H * 0.5 - 2.0,
        ),
        egui::Align2::CENTER_CENTER,
        "跳线样式",
        egui::FontId::proportional(10.0),
        fg,
    );
    let caret_c = egui::pos2(rect.center().x, rect.bottom() - 6.5);
    painter.add(egui::Shape::convex_polygon(
        vec![
            caret_c + egui::vec2(-3.0, -1.5),
            caret_c + egui::vec2(3.0, -1.5),
            caret_c + egui::vec2(0.0, 1.8),
        ],
        fg,
        egui::Stroke::NONE,
    ));
    choice
}
