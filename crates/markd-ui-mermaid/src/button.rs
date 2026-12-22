//! Mermaid 下拉按钮：工具盒按钮本体、菜单头、模板行与点击返回值。

use crate::templates::MERMAID_TEMPLATES;
use egui::{Align2, Color32, CornerRadius, FontId, Rect, Sense, Stroke, Vec2};
use markd_core_theme::theme::Theme;

/// 按钮下半区的文字（与内容提示等下拉按钮同款，仅换图标与文案）。
pub const BUTTON_LABEL: &str = "Mermaid";
/// 按钮悬停提示。
pub const BUTTON_TOOLTIP: &str = "插入 Mermaid 图表模板";
/// 下拉菜单顶部的 logo 标题。
pub const MENU_TITLE: &str = "Mermaid 图表";

/// 模板列表的最大高度：超出后在下拉里滚动，避免菜单顶到屏幕外。
const MENU_MAX_HEIGHT: f32 = 460.0;

/// 点击 Mermaid 按钮后的结果。
///
/// 只点开菜单时 `chosen_template` 为 `None`；点中某个模板行时返回该模板的
/// Mermaid 围栏源码。`response` 保留给调用方判断按钮本身的悬停/点击状态。
pub struct MermaidButtonResponse {
    pub response: egui::Response,
    pub chosen_template: Option<&'static str>,
}

/// 画一个「图表」选项卡里的 Mermaid 下拉按钮并展开模板菜单。
///
/// `button_size` 由调用方传入（工具条里所有盒子共用同一尺寸），这样按钮几何
/// 跟其他工具盒完全一致，而不用在 crate 之间复制 `TOOLBOX_*` 常量。
pub fn mermaid_button(
    ui: &mut egui::Ui,
    theme: &Theme,
    button_size: Vec2,
) -> MermaidButtonResponse {
    let response = paint_button(ui, button_size);
    let mut chosen_template = None;
    egui::Popup::menu(&response).show(|ui| {
        paint_menu_header(ui, theme);
        ui.separator();
        egui::ScrollArea::vertical()
            .max_height(MENU_MAX_HEIGHT)
            .show(ui, |ui| {
                for (label, template) in MERMAID_TEMPLATES {
                    let row = paint_template_row(ui, label, theme.accent);
                    if row.clicked() {
                        chosen_template = Some(*template);
                        ui.close();
                    }
                }
            });
    });
    MermaidButtonResponse {
        response,
        chosen_template,
    }
}

/// 按钮本体：圆角盒上半放 M 徽标，下半居中放「Mermaid + 小箭头」。
fn paint_button(ui: &mut egui::Ui, size: Vec2) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    if ui.is_rect_visible(rect) {
        let visuals = ui.style().interact(&resp);
        let bg = if resp.hovered() {
            visuals.weak_bg_fill
        } else {
            ui.visuals().widgets.inactive.weak_bg_fill
        };
        let fg = ui.visuals().text_color();
        let painter = ui.painter();
        painter.rect_filled(rect, CornerRadius::same(7), bg);

        let icon_rect =
            Rect::from_min_max(rect.min, egui::pos2(rect.max.x, rect.top() + size.y * 0.56));
        paint_mermaid_mark(painter, icon_rect, fg);

        // 量出文字宽度，箭头紧贴文字右侧，整组在下半区居中。
        let font_id = FontId::proportional(10.5);
        let text_w = painter.fonts_mut(|f| {
            f.layout_no_wrap(BUTTON_LABEL.to_string(), font_id.clone(), fg)
                .rect
                .width()
        });
        let gap = 3.0;
        let arrow_w = 7.0;
        let start_x = rect.center().x - (text_w + gap + arrow_w) * 0.5;
        let y = rect.top() + size.y * 0.79;
        painter.text(
            egui::pos2(start_x, y),
            Align2::LEFT_CENTER,
            BUTTON_LABEL,
            font_id,
            fg,
        );
        let a = egui::pos2(start_x + text_w + gap, y);
        let stroke = Stroke::new(1.4, fg);
        painter.line_segment(
            [a + egui::vec2(0.0, -1.6), a + egui::vec2(3.5, 1.2)],
            stroke,
        );
        painter.line_segment(
            [a + egui::vec2(3.5, 1.2), a + egui::vec2(7.0, -1.6)],
            stroke,
        );
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(BUTTON_TOOLTIP)
}

/// 菜单顶部 logo：圆角徽标 + M 图标，配一行标题，与内容提示菜单头同形。
fn paint_menu_header(ui: &mut egui::Ui, theme: &Theme) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        let (rect, _) = ui.allocate_exact_size(egui::vec2(22.0, 22.0), Sense::hover());
        ui.painter().rect_filled(
            rect,
            CornerRadius::same(5),
            theme.accent.gamma_multiply(0.28),
        );
        paint_mermaid_mark(
            ui.painter(),
            Rect::from_center_size(rect.center(), egui::vec2(18.0, 18.0)),
            theme.accent,
        );
        ui.label(
            egui::RichText::new(MENU_TITLE)
                .size(12.5)
                .strong()
                .color(theme.text),
        );
    });
}

/// 下拉菜单的一行：左侧模板名，右侧小图表图标，悬停有浅底反馈。
fn paint_template_row(ui: &mut egui::Ui, label: &str, accent: Color32) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(190.0, 30.0), Sense::click());
    if ui.is_rect_visible(rect) {
        if resp.hovered() {
            ui.painter().rect_filled(
                rect,
                CornerRadius::same(4),
                ui.visuals().widgets.hovered.weak_bg_fill,
            );
        }
        ui.painter().text(
            egui::pos2(rect.left() + 10.0, rect.center().y),
            Align2::LEFT_CENTER,
            label,
            FontId::proportional(12.5),
            ui.visuals().text_color(),
        );
        let icon_rect = Rect::from_min_size(
            egui::pos2(rect.right() - 27.0, rect.center().y - 9.0),
            egui::vec2(18.0, 18.0),
        );
        paint_diagram_mark(ui.painter(), icon_rect, accent);
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Mermaid 按钮与菜单徽标共用的 M 字标。
fn paint_mermaid_mark(painter: &egui::Painter, rect: Rect, fg: Color32) {
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        "M",
        FontId::proportional(21.0),
        fg,
    );
}

/// 模板行与菜单徽标共用的「小图表」图标：坐标轴 + 三根柱 + 折线。
fn paint_diagram_mark(painter: &egui::Painter, rect: Rect, fg: Color32) {
    let c = rect.center();
    let stroke = Stroke::new(1.6, fg);
    painter.line_segment(
        [c + egui::vec2(-7.0, 5.5), c + egui::vec2(7.0, 5.5)],
        stroke,
    );
    painter.line_segment(
        [c + egui::vec2(-7.0, 5.5), c + egui::vec2(-7.0, -6.0)],
        stroke,
    );
    for (i, h) in [3.5_f32, 6.5, 5.0].into_iter().enumerate() {
        let x = c.x - 4.5 + i as f32 * 5.0;
        painter.rect_filled(
            Rect::from_min_max(
                egui::pos2(x - 1.4, c.y + 5.0 - h),
                egui::pos2(x + 1.4, c.y + 5.0),
            ),
            CornerRadius::same(1),
            fg,
        );
    }
    painter.add(egui::Shape::line(
        vec![
            c + egui::vec2(-4.5, 0.0),
            c + egui::vec2(0.5, -2.5),
            c + egui::vec2(5.5, -5.0),
        ],
        stroke,
    ));
}
