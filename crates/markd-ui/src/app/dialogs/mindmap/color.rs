use super::*;

/// 节点背景色的系统色板（5 行 × 11 列），分组与参考图一致。
pub(crate) const MIND_SYSTEM_COLORS: [[u32; 11]; 5] = [
    [
        0xFFFFFF, 0xF2F2F2, 0xE7E6E6, 0xFDE9E7, 0xFCE9D9, 0xFFF4D6, 0xE8F5D0, 0xD9F2D9, 0xD6F0EF,
        0xE4E1F5, 0xFBE3F0,
    ],
    [
        0xD9D9D9, 0xBFBFBF, 0xA6A6A6, 0xF8C3BE, 0xF9D2A8, 0xFCE7A6, 0xD4ECB4, 0xB7E4C7, 0xBCE6E4,
        0xD2C8EC, 0xF6C6E0,
    ],
    [
        0xB3B3B3, 0x999999, 0x808080, 0xF29A94, 0xF4B97E, 0xF7D96E, 0xB7DB8B, 0x8FD0A8, 0x90D4D2,
        0xB4A3DD, 0xEFA8CE,
    ],
    [
        0x808080, 0x666666, 0x4D4D4D, 0xE56F68, 0xEE9C5D, 0xF0C24C, 0x96C868, 0x66B886, 0x62BDBB,
        0x9481C9, 0xE58BB8,
    ],
    [
        0x595959, 0x404040, 0x262626, 0xB93A36, 0xC46B2E, 0xC79B1F, 0x6F9C3C, 0x3E8C5D, 0x2F8C8A,
        0x5F4D9B, 0xB0507F,
    ],
];

/// 标准色：白、灰、黑 + 红橙黄绿青蓝紫粉。
pub(crate) const MIND_STANDARD_COLORS: [u32; 11] = [
    0xFFFFFF, 0x7F7F7F, 0x000000, 0xE53935, 0xFB8C00, 0xFDD835, 0x7CB342, 0x00ACC1, 0x1E88E5,
    0x8E24AA, 0xD81B60,
];

pub(crate) fn color_of(v: u32) -> egui::Color32 {
    egui::Color32::from_rgb((v >> 16) as u8, ((v >> 8) & 0xFF) as u8, (v & 0xFF) as u8)
}

pub(crate) fn color_hex(c: egui::Color32) -> String {
    format!("{:02X}{:02X}{:02X}", c.r(), c.g(), c.b())
}

pub(crate) fn parse_hex_color(s: &str) -> Option<egui::Color32> {
    let t = s.trim().trim_start_matches('#');
    if t.len() != 6 || !t.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    u32::from_str_radix(t, 16).ok().map(color_of)
}

pub(crate) fn push_recent(list: &mut Vec<egui::Color32>, c: egui::Color32) {
    list.retain(|x| *x != c);
    list.insert(0, c);
    list.truncate(11);
}

pub(crate) fn apply_fill(
    style: &mut crate::render::MindStyle,
    recent: &mut Vec<egui::Color32>,
    hex: &mut String,
    c: egui::Color32,
) {
    style.fill = Some(c);
    // 自定义填充色后让文字颜色回到自动对比，避免预设的浅色文字看不清。
    style.text_color = None;
    *hex = color_hex(c);
    push_recent(recent, c);
}

pub(crate) fn fill_swatch(
    ui: &mut egui::Ui,
    color: egui::Color32,
    selected: bool,
    theme: &Theme,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(17.0, 17.0), egui::Sense::click());
    let p = ui.painter();
    p.rect_filled(rect, 3.0, color);
    let lum =
        (color.r() as f32 * 0.299 + color.g() as f32 * 0.587 + color.b() as f32 * 0.114) / 255.0;
    if lum > 0.82 || selected {
        p.rect_stroke(
            rect,
            3.0,
            egui::Stroke::new(
                if selected { 2.0 } else { 1.0 },
                if selected {
                    theme.accent
                } else {
                    egui::Color32::from_black_alpha(45)
                },
            ),
            egui::StrokeKind::Inside,
        );
    }
    resp
}

/// 字体颜色按钮：色块本身是下拉入口，点开是与参考图一致的色板。
pub(crate) fn mind_text_color_button(
    ui: &mut egui::Ui,
    style: &mut crate::render::MindStyle,
    hex: &mut String,
    theme: &Theme,
) {
    let black = egui::Color32::from_rgb(0x10, 0x10, 0x10);
    let current = style.text_color.unwrap_or(black);
    if hex.is_empty() {
        *hex = color_hex(current);
    }
    let (rect, resp) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 26.0), egui::Sense::click());
    ui.painter().rect_filled(rect, 6.0, current);
    ui.painter().rect_stroke(
        rect,
        6.0,
        egui::Stroke::new(
            1.0,
            if resp.hovered() {
                theme.accent
            } else {
                theme.border
            },
        ),
        egui::StrokeKind::Inside,
    );
    ui.painter().text(
        egui::pos2(rect.right() - 10.0, rect.center().y),
        egui::Align2::RIGHT_CENTER,
        "⌄",
        egui::FontId::proportional(13.0),
        font_color_text([current.r(), current.g(), current.b()]),
    );
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    egui::Popup::menu(&resp).show(|ui| {
        ui.set_min_width(248.0);
        egui::Grid::new("markd_mind_text_colors")
            .spacing([4.0, 4.0])
            .show(ui, |ui| {
                for row in MIND_TEXT_COLORS {
                    for v in row {
                        let c = color_of(v);
                        if fill_swatch(ui, c, style.text_color == Some(c), theme).clicked() {
                            style.text_color = Some(c);
                            *hex = color_hex(c);
                            ui.close();
                        }
                    }
                    ui.end_row();
                }
            });
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("#").color(theme.dim));
            let r = ui.add(
                egui::TextEdit::singleline(hex)
                    .desired_width(66.0)
                    .char_limit(6)
                    .font(egui::TextStyle::Monospace),
            );
            if r.changed()
                && let Some(c) = parse_hex_color(hex)
            {
                style.text_color = Some(c);
            }
            ui.label(egui::RichText::new("100%").color(theme.dim));
            let mut custom = current;
            if markd_ui_color_picker::color_button_rgba(
                ui,
                ("mind_text_color",),
                theme,
                &mut custom,
            )
            .changed
            {
                style.text_color = Some(custom);
                *hex = color_hex(custom);
            }
        });
        ui.add_space(6.0);
        ui.separator();
        ui.label(
            egui::RichText::new("当前风格")
                .size(12.0)
                .strong()
                .color(theme.dim),
        );
        ui.add_space(3.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            for i in 0..6 {
                let c = style.theme.color(i, egui::Color32::GRAY);
                let (r, resp) =
                    ui.allocate_exact_size(egui::vec2(22.0, 22.0), egui::Sense::click());
                ui.painter().rect_filled(r, 5.0, c);
                if resp.clicked() {
                    style.text_color = Some(c);
                    *hex = color_hex(c);
                    ui.close();
                }
            }
        });
    });
}

/// 节点背景色选择器：系统色 + 标准色 + 最近使用 + Hex + 更多颜色 + 填充类型。
pub(crate) fn mind_color_picker(
    ui: &mut egui::Ui,
    style: &mut crate::render::MindStyle,
    recent: &mut Vec<egui::Color32>,
    hex: &mut String,
    more_open: &mut bool,
    type_open: &mut bool,
    theme: &Theme,
) {
    ui.set_min_width(248.0);
    if hex.is_empty() {
        *hex = style
            .fill
            .map(color_hex)
            .unwrap_or_else(|| "FFFFFF".to_string());
    }
    ui.label(egui::RichText::new("系统色").strong());
    ui.add_space(2.0);
    egui::Grid::new("markd_mind_fill_system")
        .spacing([4.0, 4.0])
        .show(ui, |ui| {
            for row in MIND_SYSTEM_COLORS {
                for v in row {
                    let c = color_of(v);
                    if fill_swatch(ui, c, style.fill == Some(c), theme).clicked() {
                        apply_fill(style, recent, hex, c);
                    }
                }
                ui.end_row();
            }
        });
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        for v in MIND_STANDARD_COLORS {
            let c = color_of(v);
            if fill_swatch(ui, c, style.fill == Some(c), theme).clicked() {
                apply_fill(style, recent, hex, c);
            }
        }
    });
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new("最近使用").strong());
        ui.add_space(8.0);
        ui.label(egui::RichText::new("当前风格").weak());
    });
    ui.add_space(2.0);
    ui.horizontal(|ui| {
        for i in 0..11 {
            match recent.get(i).copied() {
                Some(c) => {
                    if fill_swatch(ui, c, style.fill == Some(c), theme).clicked() {
                        apply_fill(style, recent, hex, c);
                    }
                }
                None => {
                    let (rect, _) =
                        ui.allocate_exact_size(egui::vec2(17.0, 17.0), egui::Sense::hover());
                    ui.painter().rect_stroke(
                        rect,
                        3.0,
                        egui::Stroke::new(1.0, theme.border),
                        egui::StrokeKind::Inside,
                    );
                }
            }
        }
    });
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.label("Hex");
        let resp = ui.add(
            egui::TextEdit::singleline(hex)
                .desired_width(88.0)
                .char_limit(6)
                .font(egui::TextStyle::Monospace),
        );
        if resp.changed()
            && let Some(c) = parse_hex_color(hex)
        {
            style.fill = Some(c);
            style.text_color = None;
            push_recent(recent, c);
        }
        let preview = parse_hex_color(hex)
            .or(style.fill)
            .unwrap_or(egui::Color32::WHITE);
        fill_swatch(ui, preview, false, theme);
    });
    ui.separator();
    let r = ui.add(egui::Button::new("更多颜色   ›").frame(false));
    if r.clicked() {
        *more_open = !*more_open;
    }
    if *more_open {
        let c = style.fill.unwrap_or_else(|| color_of(0x337AC9));
        let mut rgb = [c.r(), c.g(), c.b()];
        let out = markd_ui_color_picker::panel_body(
            ui,
            ("mind_fill_more",),
            theme,
            &mut rgb,
        );
        if out.changed {
            apply_fill(
                style,
                recent,
                hex,
                egui::Color32::from_rgb(rgb[0], rgb[1], rgb[2]),
            );
        }
    }
    let r = ui.add(egui::Button::new("填充类型   ›").frame(false));
    if r.clicked() {
        *type_open = !*type_open;
    }
    if *type_open {
        ui.horizontal(|ui| {
            if ui
                .selectable_label(style.fill.is_none(), "跟随主题")
                .clicked()
            {
                style.fill = None;
            }
            if ui.selectable_label(style.fill.is_some(), "纯色").clicked() && style.fill.is_none()
            {
                apply_fill(style, recent, hex, color_of(0x337AC9));
            }
        });
    }
}

/// 选中的颜色写回样式字段，并同步 Hex 输入与最近使用。
pub(crate) fn apply_style_color(
    current: &mut Option<egui::Color32>,
    recent: &mut Vec<egui::Color32>,
    hex: &mut String,
    c: egui::Color32,
) {
    *current = Some(c);
    *hex = color_hex(c);
    push_recent(recent, c);
}

/// 连线 / 边框颜色选择器：系统色 + 标准色 + 最近使用 + Hex + 更多颜色。
pub(crate) fn mind_style_color_picker(
    ui: &mut egui::Ui,
    id_salt: &str,
    current: &mut Option<egui::Color32>,
    recent: &mut Vec<egui::Color32>,
    hex: &mut String,
    more_open: &mut bool,
    theme: &Theme,
) {
    ui.set_min_width(248.0);
    if hex.is_empty() {
        *hex = current
            .map(color_hex)
            .unwrap_or_else(|| "FFFFFF".to_string());
    }
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new("系统色").strong());
        ui.label(egui::RichText::new("⌄").size(11.0).color(theme.dim));
    });
    ui.add_space(2.0);
    egui::Grid::new(id_salt).spacing([4.0, 4.0]).show(ui, |ui| {
        for row in MIND_SYSTEM_COLORS {
            for v in row {
                let c = color_of(v);
                if fill_swatch(ui, c, *current == Some(c), theme).clicked() {
                    apply_style_color(current, recent, hex, c);
                }
            }
            ui.end_row();
        }
    });
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        for v in MIND_STANDARD_COLORS {
            let c = color_of(v);
            if fill_swatch(ui, c, *current == Some(c), theme).clicked() {
                apply_style_color(current, recent, hex, c);
            }
        }
    });
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new("最近使用").strong());
        ui.add_space(8.0);
        ui.label(egui::RichText::new("当前风格").weak());
    });
    ui.add_space(2.0);
    ui.horizontal(|ui| {
        for i in 0..11 {
            match recent.get(i).copied() {
                Some(c) => {
                    if fill_swatch(ui, c, *current == Some(c), theme).clicked() {
                        apply_style_color(current, recent, hex, c);
                    }
                }
                None => {
                    let (rect, _) =
                        ui.allocate_exact_size(egui::vec2(17.0, 17.0), egui::Sense::hover());
                    ui.painter().rect_stroke(
                        rect,
                        3.0,
                        egui::Stroke::new(1.0, theme.border),
                        egui::StrokeKind::Inside,
                    );
                }
            }
        }
    });
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.label("Hex");
        ui.label(egui::RichText::new("⇄").size(12.0).color(theme.dim));
        let resp = ui.add(
            egui::TextEdit::singleline(hex)
                .desired_width(150.0)
                .char_limit(6)
                .font(egui::TextStyle::Monospace),
        );
        if resp.changed()
            && let Some(c) = parse_hex_color(hex)
        {
            *current = Some(c);
            push_recent(recent, c);
        }
        let preview = parse_hex_color(hex)
            .or(*current)
            .unwrap_or(egui::Color32::WHITE);
        fill_swatch(ui, preview, false, theme);
    });
    ui.separator();
    mind_more_colors_row(ui, more_open, theme);
    if *more_open {
        let c = current.unwrap_or_else(|| color_of(0x808080));
        let mut rgb = [c.r(), c.g(), c.b()];
        let out = markd_ui_color_picker::panel_body(
            ui,
            ("mind_style_more",),
            theme,
            &mut rgb,
        );
        if out.changed {
            apply_style_color(
                current,
                recent,
                hex,
                egui::Color32::from_rgb(rgb[0], rgb[1], rgb[2]),
            );
        }
    }
}

/// 「更多颜色」行：左侧彩色圆点 + 文字，右侧箭头；点击切换展开状态。
pub(crate) fn mind_more_colors_row(ui: &mut egui::Ui, more_open: &mut bool, theme: &Theme) {
    let (rect, r) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 26.0), egui::Sense::click());
    if r.hovered() {
        ui.painter()
            .rect_filled(rect, 4.0, ui.visuals().widgets.hovered.weak_bg_fill);
    }
    let center = egui::pos2(rect.left() + 12.0, rect.center().y);
    let wheel = [
        egui::Color32::from_rgb(0xE5, 0x3A, 0x35),
        egui::Color32::from_rgb(0xFB, 0x8C, 0x00),
        egui::Color32::from_rgb(0x3F, 0x9D, 0x5C),
        egui::Color32::from_rgb(0x2E, 0x9E, 0xA8),
        egui::Color32::from_rgb(0x3A, 0x6E, 0xD0),
        egui::Color32::from_rgb(0x8A, 0x54, 0xC4),
    ];
    for (i, c) in wheel.iter().enumerate() {
        let a0 = std::f32::consts::TAU * i as f32 / wheel.len() as f32;
        let a1 = std::f32::consts::TAU * (i + 1) as f32 / wheel.len() as f32;
        let p = |a: f32| center + egui::vec2(a.cos(), a.sin()) * 5.0;
        ui.painter().add(egui::Shape::convex_polygon(
            vec![center, p(a0), p(a1)],
            *c,
            egui::Stroke::NONE,
        ));
    }
    ui.painter().text(
        egui::pos2(rect.left() + 24.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        "更多颜色",
        egui::FontId::proportional(12.0),
        ui.visuals().text_color(),
    );
    ui.painter().text(
        egui::pos2(rect.right() - 8.0, rect.center().y),
        egui::Align2::RIGHT_CENTER,
        "›",
        egui::FontId::proportional(14.0),
        theme.dim,
    );
    if r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
        *more_open = !*more_open;
    }
}

/// 「无填充」色块：白底 + 红色斜杠。
pub(crate) fn no_fill_swatch(ui: &mut egui::Ui, selected: bool, theme: &Theme) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(17.0, 17.0), egui::Sense::click());
    ui.painter().rect_filled(rect, 3.0, egui::Color32::WHITE);
    ui.painter().rect_stroke(
        rect,
        3.0,
        egui::Stroke::new(
            if selected { 2.0 } else { 1.0 },
            if selected { theme.accent } else { theme.border },
        ),
        egui::StrokeKind::Inside,
    );
    ui.painter().line_segment(
        [
            rect.left_bottom() + egui::vec2(3.0, -3.0),
            rect.right_top() + egui::vec2(-3.0, 3.0),
        ],
        egui::Stroke::new(1.2, egui::Color32::from_rgb(0xD6, 0x45, 0x3A)),
    );
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}
