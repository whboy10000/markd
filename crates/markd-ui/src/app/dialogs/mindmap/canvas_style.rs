use super::*;

/// 画布背景选择器：系统色（含无填充）+ 标准色 + 最近使用 + Hex + 更多颜色 + 图片填充。
pub(crate) fn mind_canvas_picker(
    ui: &mut egui::Ui,
    style: &mut crate::render::MindStyle,
    recent: &mut Vec<egui::Color32>,
    hex: &mut String,
    more_open: &mut bool,
    theme: &Theme,
) -> bool {
    ui.set_min_width(248.0);
    if hex.is_empty() {
        *hex = style
            .bg
            .map(color_hex)
            .unwrap_or_else(|| "FCFCFC".to_string());
    }
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new("系统色").strong());
        ui.label(egui::RichText::new("⌄").size(11.0).color(theme.dim));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label("无填充");
            if no_fill_swatch(ui, style.bg.is_none(), theme).clicked() {
                style.bg = None;
            }
        });
    });
    ui.add_space(2.0);
    egui::Grid::new("markd_mind_canvas_color_system")
        .spacing([4.0, 4.0])
        .show(ui, |ui| {
            for row in MIND_SYSTEM_COLORS {
                for v in row {
                    let c = color_of(v);
                    if fill_swatch(ui, c, style.bg == Some(c), theme).clicked() {
                        style.bg = Some(c);
                        *hex = color_hex(c);
                        push_recent(recent, c);
                    }
                }
                ui.end_row();
            }
        });
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        for v in MIND_STANDARD_COLORS {
            let c = color_of(v);
            if fill_swatch(ui, c, style.bg == Some(c), theme).clicked() {
                style.bg = Some(c);
                *hex = color_hex(c);
                push_recent(recent, c);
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
                    if fill_swatch(ui, c, style.bg == Some(c), theme).clicked() {
                        style.bg = Some(c);
                        *hex = color_hex(c);
                        push_recent(recent, c);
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
            style.bg = Some(c);
            push_recent(recent, c);
        }
        let preview = parse_hex_color(hex)
            .or(style.bg)
            .unwrap_or(egui::Color32::WHITE);
        fill_swatch(ui, preview, false, theme);
    });
    ui.separator();
    mind_more_colors_row(ui, more_open, theme);
    if *more_open {
        let c = style.bg.unwrap_or_else(|| color_of(0xFCFCFC));
        let mut rgb = [c.r(), c.g(), c.b()];
        let out = markd_ui_color_picker::panel_body(
            ui,
            ("mind_canvas_bg_more",),
            theme,
            &mut rgb,
        );
        if out.changed {
            let c = egui::Color32::from_rgb(rgb[0], rgb[1], rgb[2]);
            style.bg = Some(c);
            *hex = color_hex(c);
            push_recent(recent, c);
        }
    }
    // 图片填充：点击选择本地图片作为画布背景；已设置时右侧 × 可清除。
    let (rect, r) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 26.0), egui::Sense::click());
    if r.hovered() {
        ui.painter()
            .rect_filled(rect, 4.0, ui.visuals().widgets.hovered.weak_bg_fill);
    }
    let icon = egui::Rect::from_center_size(
        egui::pos2(rect.left() + 12.0, rect.center().y),
        egui::vec2(14.0, 14.0),
    );
    ui.painter()
        .rect_filled(icon, 3.0, egui::Color32::from_rgb(0x22, 0xA0, 0x6B));
    ui.painter().add(egui::Shape::convex_polygon(
        vec![
            egui::pos2(icon.left() + 3.0, icon.bottom() - 3.0),
            egui::pos2(icon.center().x, icon.top() + 4.0),
            egui::pos2(icon.right() - 3.0, icon.bottom() - 3.0),
        ],
        egui::Color32::WHITE,
        egui::Stroke::NONE,
    ));
    ui.painter().text(
        egui::pos2(rect.left() + 24.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        "图片填充",
        egui::FontId::proportional(12.0),
        ui.visuals().text_color(),
    );
    let had_image = style.bg_image.is_some();
    let mut clear = false;
    if had_image {
        let cross = egui::Rect::from_center_size(
            egui::pos2(rect.right() - 12.0, rect.center().y),
            egui::vec2(16.0, 16.0),
        );
        ui.painter().text(
            cross.center(),
            egui::Align2::CENTER_CENTER,
            "✕",
            egui::FontId::proportional(11.0),
            theme.dim,
        );
        let cr = ui.interact(
            cross,
            ui.scope_id().with("mind_canvas_bg_clear"),
            egui::Sense::click(),
        );
        clear = cr.on_hover_cursor(egui::CursorIcon::PointingHand).clicked();
    }
    if clear {
        style.bg_image = None;
    }
    let pick = !clear && r.clicked();
    r.on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(if had_image {
            "点击更换画布背景图"
        } else {
            "选择本地图片作为画布背景"
        });
    pick
}

/// 样式面板「背景颜色」弹层：色板 → Hex / 透明度 / 取色器 → 当前风格 → 最近使用。
/// 与参考图保持一致：点击色块或输入 Hex 都会立即修改 style.bg。
pub(crate) fn mind_background_picker(
    ui: &mut egui::Ui,
    style: &mut crate::render::MindStyle,
    recent: &mut Vec<egui::Color32>,
    hex: &mut String,
    more_open: &mut bool,
    theme: &Theme,
) -> bool {
    ui.set_min_width(260.0);
    if hex.is_empty() {
        *hex = style
            .bg
            .map(color_hex)
            .unwrap_or_else(|| "FCFCFC".to_string());
    }
    // 色板：浅色到深色 + 彩色，共 5 行。
    egui::Grid::new("markd_mind_background_palette")
        .spacing([3.0, 3.0])
        .show(ui, |ui| {
            for row in MIND_SYSTEM_COLORS {
                for v in row {
                    let c = color_of(v);
                    if fill_swatch(ui, c, style.bg == Some(c), theme).clicked() {
                        style.bg = Some(c);
                        *hex = color_hex(c);
                        push_recent(recent, c);
                    }
                }
                ui.end_row();
            }
        });
    ui.add_space(6.0);
    // Hex + 透明度 + 取色轮。
    ui.horizontal(|ui| {
        ui.add_space(2.0);
        ui.label("#");
        let resp = ui.add(
            egui::TextEdit::singleline(hex)
                .desired_width(76.0)
                .char_limit(6)
                .font(egui::TextStyle::Monospace),
        );
        if resp.changed()
            && let Some(c) = parse_hex_color(hex)
        {
            style.bg = Some(c);
            push_recent(recent, c);
        }
        ui.add_space(4.0);
        ui.label("100%");
        ui.add_space(4.0);
        let wheel_resp = ui.add(egui::Button::new("◉").frame(false));
        if wheel_resp.clicked() {
            *more_open = !*more_open;
        }
    });
    if *more_open {
        let c = style.bg.unwrap_or_else(|| color_of(0xFCFCFC));
        let mut rgb = [c.r(), c.g(), c.b()];
        let out = markd_ui_color_picker::panel_body(
            ui,
            ("mind_canvas_bg_more2",),
            theme,
            &mut rgb,
        );
        if out.changed {
            let c = egui::Color32::from_rgb(rgb[0], rgb[1], rgb[2]);
            style.bg = Some(c);
            *hex = color_hex(c);
            push_recent(recent, c);
        }
    }
    ui.separator();
    ui.collapsing("当前风格", |ui| {
        ui.horizontal(|ui| {
            for i in 1..=6 {
                let c = color_of(MIND_STANDARD_COLORS[i]);
                if fill_swatch(ui, c, style.bg == Some(c), theme).clicked() {
                    style.bg = Some(c);
                    *hex = color_hex(c);
                    push_recent(recent, c);
                }
            }
        });
    });
    ui.separator();
    ui.collapsing("最近使用", |ui| {
        ui.horizontal(|ui| {
            for i in 0..6 {
                match recent.get(i).copied() {
                    Some(c) => {
                        if fill_swatch(ui, c, style.bg == Some(c), theme).clicked() {
                            style.bg = Some(c);
                            *hex = color_hex(c);
                            push_recent(recent, c);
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
    });
    false
}
