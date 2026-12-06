use super::*;

/// 字体颜色色板：按钮文字同时是 hover 提示与测试定位用的名字。
pub(crate) const FONT_COLORS: [([u8; 3], &str); 12] = [
    ([0xD9, 0x3A, 0x3A], "红"),
    ([0xE2, 0x7A, 0x1E], "橙"),
    ([0xD9, 0xB3, 0x23], "黄"),
    ([0x3F, 0x9D, 0x5C], "绿"),
    ([0x2E, 0x9E, 0xA8], "青"),
    ([0x3A, 0x6E, 0xD0], "蓝"),
    ([0x8A, 0x54, 0xC4], "紫"),
    ([0xC9, 0x5C, 0x92], "粉"),
    ([0x6B, 0x6B, 0x6B], "灰"),
    ([0x1F, 0x1F, 0x1F], "黑"),
    ([0xEE, 0xEE, 0xEE], "白"),
    ([0x8B, 0x5E, 0x3A], "棕"),
];

/// 色板按钮上的文字按底色明暗取黑或白，浅黄/白底上不会糊成一片。
pub(crate) fn font_color_text(rgb: [u8; 3]) -> Color32 {
    let lum = (rgb[0] as f32 * 0.299 + rgb[1] as f32 * 0.587 + rgb[2] as f32 * 0.114) / 255.0;
    if lum < 0.55 {
        Color32::WHITE
    } else {
        Color32::from_gray(24)
    }
}

/// 配色下拉左侧的六段色条。
pub(crate) fn paint_mind_palette(
    painter: &egui::Painter,
    rect: egui::Rect,
    kind: crate::render::MindThemeKind,
) {
    for i in 0..6 {
        let x0 = rect.left() + rect.width() * i as f32 / 6.0;
        let x1 = rect.left() + rect.width() * (i + 1) as f32 / 6.0;
        painter.rect_filled(
            egui::Rect::from_min_max(egui::pos2(x0, rect.top()), egui::pos2(x1, rect.bottom())),
            0.0,
            kind.color(i, egui::Color32::GRAY),
        );
    }
    painter.rect_stroke(
        rect,
        4.0,
        egui::Stroke::new(1.0, egui::Color32::from_black_alpha(24)),
        egui::StrokeKind::Inside,
    );
}

/// 配色下拉：两列网格，名称在上、六段色条在下，超出高度可滚动。
pub(crate) fn mind_palette_grid(
    ui: &mut egui::Ui,
    selected: MindThemeKind,
    theme: &Theme,
) -> Option<MindThemeKind> {
    let mut picked = None;
    ui.set_min_width(312.0);
    egui::ScrollArea::vertical()
        .id_salt("markd_mind_palette_grid")
        .max_height(430.0)
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing = egui::vec2(8.0, 10.0);
            for chunk in MindThemeKind::ALL.chunks(2) {
                ui.horizontal(|ui| {
                    for &kind in chunk {
                        if mind_palette_cell(ui, kind, kind == selected, theme).clicked() {
                            picked = Some(kind);
                        }
                    }
                });
            }
        });
    picked
}

/// 单个配色卡片：名称 + 色条，选中时描边并点一个小圆点。
fn mind_palette_cell(
    ui: &mut egui::Ui,
    kind: MindThemeKind,
    selected: bool,
    theme: &Theme,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(144.0, 48.0), egui::Sense::click());
    if resp.hovered() {
        ui.painter()
            .rect_filled(rect, 5.0, ui.visuals().widgets.hovered.weak_bg_fill);
    }
    ui.painter().text(
        egui::pos2(rect.left() + 4.0, rect.top() + 3.0),
        egui::Align2::LEFT_TOP,
        kind.label(),
        egui::FontId::proportional(13.0),
        ui.visuals().text_color(),
    );
    if selected {
        ui.painter().circle_filled(
            egui::pos2(rect.right() - 9.0, rect.top() + 9.0),
            3.5,
            theme.accent,
        );
    }
    let strip = egui::Rect::from_min_size(
        egui::pos2(rect.left() + 4.0, rect.top() + 24.0),
        egui::vec2(rect.width() - 8.0, 18.0),
    );
    paint_mind_palette(ui.painter(), strip, kind);
    if selected {
        ui.painter().rect_stroke(
            strip.expand(1.0),
            5.0,
            egui::Stroke::new(1.5, theme.accent),
            egui::StrokeKind::Inside,
        );
    }
    resp
}

