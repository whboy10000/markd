use super::*;

/// 可折叠区块标题：三角 + 标题，点一下切换展开状态。
pub(crate) fn mind_fold_header(
    ui: &mut egui::Ui,
    open: &mut bool,
    title: &str,
) -> egui::Response {
    let text = format!("{} {}", if *open { "▾" } else { "▸" }, title);
    let resp = ui.add(
        egui::Button::new(egui::RichText::new(text).size(15.0).strong()).frame(false),
    );
    if resp.clicked() {
        *open = !*open;
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// 形状下拉按钮：只显示当前形状的迷你图标 + 箭头。
pub(crate) fn mind_shape_dropdown(
    ui: &mut egui::Ui,
    shape: crate::render::MindShape,
    theme: &Theme,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(104.0, 28.0), egui::Sense::click());
    let visuals = if resp.hovered() {
        ui.visuals().widgets.hovered
    } else {
        ui.visuals().widgets.inactive
    };
    ui.painter().rect(
        rect,
        6.0,
        visuals.weak_bg_fill,
        visuals.bg_stroke,
        egui::StrokeKind::Inside,
    );
    let icon = egui::Rect::from_center_size(
        egui::pos2(rect.center().x - 8.0, rect.center().y),
        egui::vec2(44.0, 18.0),
    );
    crate::render::paint_shape_icon(
        ui.painter(),
        shape,
        icon,
        ui.visuals().text_color(),
        1.2,
    );
    ui.painter().text(
        egui::pos2(rect.right() - 10.0, rect.center().y),
        egui::Align2::RIGHT_CENTER,
        "⌄",
        egui::FontId::proportional(13.0),
        theme.dim,
    );
    resp.on_hover_text(shape.label())
        .on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// 边框线型下拉里的迷你框：用当前线型画一个圆角矩形轮廓。
fn paint_border_style_box(
    painter: &egui::Painter,
    kind: crate::render::MindBorderStyle,
    rect: egui::Rect,
    color: egui::Color32,
) {
    use crate::render::MindBorderStyle as B;
    match kind {
        B::Solid | B::SolidSketch => {
            painter.rect_stroke(
                rect,
                4.0,
                egui::Stroke::new(1.3, color),
                egui::StrokeKind::Inside,
            );
        }
        _ => {
            let (dash, gap) = if kind == B::Dotted {
                (1.4, 2.4)
            } else {
                (4.0, 3.0)
            };
            let stroke = egui::Stroke::new(1.3, color);
            let corners = [
                (rect.left_top(), rect.right_top()),
                (rect.right_top(), rect.right_bottom()),
                (rect.right_bottom(), rect.left_bottom()),
                (rect.left_bottom(), rect.left_top()),
            ];
            for (a, b) in corners {
                painter.extend(egui::Shape::dashed_line(&[a, b], stroke, dash, gap));
            }
        }
    }
}

/// 边框线型下拉：显示当前线型的迷你框 + 箭头。
pub(crate) fn mind_border_style_dropdown(
    ui: &mut egui::Ui,
    kind: crate::render::MindBorderStyle,
    theme: &Theme,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(104.0, 28.0), egui::Sense::click());
    let visuals = if resp.hovered() {
        ui.visuals().widgets.hovered
    } else {
        ui.visuals().widgets.inactive
    };
    ui.painter().rect(
        rect,
        6.0,
        visuals.weak_bg_fill,
        visuals.bg_stroke,
        egui::StrokeKind::Inside,
    );
    let sample = egui::Rect::from_center_size(
        egui::pos2(rect.center().x - 8.0, rect.center().y),
        egui::vec2(40.0, 18.0),
    );
    paint_border_style_box(
        ui.painter(),
        kind,
        sample,
        ui.visuals().text_color(),
    );
    ui.painter().text(
        egui::pos2(rect.right() - 10.0, rect.center().y),
        egui::Align2::RIGHT_CENTER,
        "⌄",
        egui::FontId::proportional(13.0),
        theme.dim,
    );
    resp.on_hover_text(kind.label())
        .on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// 颜色块按钮：有颜色时填成色块，无填充时画一条斜线表示空。
pub(crate) fn mind_swatch_button(
    ui: &mut egui::Ui,
    color: Option<egui::Color32>,
    width: f32,
    theme: &Theme,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, 26.0), egui::Sense::click());
    match color {
        Some(c) => {
            ui.painter().rect_filled(rect, 6.0, c);
        }
        None => {
            ui.painter()
                .rect_filled(rect, 6.0, ui.visuals().extreme_bg_color);
            ui.painter().line_segment(
                [
                    egui::pos2(rect.left() + 5.0, rect.bottom() - 5.0),
                    egui::pos2(rect.right() - 5.0, rect.top() + 5.0),
                ],
                egui::Stroke::new(1.0, theme.dim.gamma_multiply(0.45)),
            );
        }
    }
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
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// 分支连线下拉：当前连线类型的缩略图 + 箭头。
pub(crate) fn mind_connector_dropdown(
    ui: &mut egui::Ui,
    connector: crate::render::MindConnector,
    width: f32,
    theme: &Theme,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, 28.0), egui::Sense::click());
    let visuals = if resp.hovered() {
        ui.visuals().widgets.hovered
    } else {
        ui.visuals().widgets.inactive
    };
    ui.painter().rect(
        rect,
        6.0,
        visuals.weak_bg_fill,
        visuals.bg_stroke,
        egui::StrokeKind::Inside,
    );
    let icon = egui::Rect::from_center_size(
        egui::pos2(rect.center().x - 8.0, rect.center().y),
        egui::vec2(44.0, 18.0),
    );
    crate::render::paint_connector_icon(
        ui.painter(),
        connector,
        icon,
        ui.visuals().text_color(),
        1.2,
    );
    ui.painter().text(
        egui::pos2(rect.right() - 10.0, rect.center().y),
        egui::Align2::RIGHT_CENTER,
        "⌄",
        egui::FontId::proportional(13.0),
        theme.dim,
    );
    resp.on_hover_text(connector.label())
        .on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// 彩虹分支配色的圆环形色轮。
fn mind_palette_wheel(
    painter: &egui::Painter,
    center: egui::Pos2,
    radius: f32,
    palette: usize,
    selected: bool,
    theme: &Theme,
    hole: egui::Color32,
) {
    use std::f32::consts::{FRAC_PI_2, TAU};
    let pal = crate::render::RAINBOW_PALETTES[palette % crate::render::RAINBOW_PALETTES.len()];
    let n = pal.len() as f32;
    for (i, c) in pal.iter().enumerate() {
        let a0 = -FRAC_PI_2 + TAU * i as f32 / n;
        let a1 = -FRAC_PI_2 + TAU * (i + 1) as f32 / n;
        let mut pts = vec![center];
        for k in 0..=6 {
            let a = a0 + (a1 - a0) * k as f32 / 6.0;
            pts.push(center + egui::vec2(a.cos(), a.sin()) * radius);
        }
        painter.add(egui::Shape::convex_polygon(
            pts,
            egui::Color32::from_rgb(c[0], c[1], c[2]),
            egui::Stroke::NONE,
        ));
    }
    painter.circle_filled(center, radius * 0.52, hole);
    if selected {
        painter.circle_stroke(center, radius + 3.0, egui::Stroke::new(2.0, theme.accent));
    }
}

/// 彩虹分支调色板：3 列圆环，点选切换配色。
pub(crate) fn mind_rainbow_menu(
    ui: &mut egui::Ui,
    style: &mut crate::render::MindStyle,
    theme: &Theme,
) {
    ui.set_min_width(200.0);
    let hole = ui.visuals().window_fill();
    egui::Grid::new("markd_rainbow_palettes")
        .spacing([12.0, 10.0])
        .show(ui, |ui| {
            for i in 0..crate::render::RAINBOW_PALETTES.len() {
                let (rect, resp) =
                    ui.allocate_exact_size(egui::vec2(54.0, 54.0), egui::Sense::click());
                mind_palette_wheel(
                    ui.painter(),
                    rect.center(),
                    21.0,
                    i,
                    style.rainbow_palette as usize == i,
                    theme,
                    hole,
                );
                if resp
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                {
                    style.rainbow_palette = i as u8;
                    style.rainbow = true;
                    ui.close();
                }
                if (i + 1) % 3 == 0 {
                    ui.end_row();
                }
            }
        });
}

/// 开关按钮：彩虹分支这类布尔选项。
pub(crate) fn mind_switch(
    ui: &mut egui::Ui,
    value: &mut bool,
    theme: &Theme,
) -> egui::Response {
    let (rect, mut resp) = ui.allocate_exact_size(egui::vec2(38.0, 21.0), egui::Sense::click());
    let t = ui.ctx().animate_bool(resp.id, *value);
    let bg = if *value {
        theme.accent
    } else {
        ui.visuals().widgets.inactive.bg_fill
    };
    ui.painter()
        .rect_filled(rect, rect.height() / 2.0, bg);
    let x = rect.left() + 10.5 + (rect.width() - 21.0) * t;
    ui.painter()
        .circle_filled(egui::pos2(x, rect.center().y), 7.5, egui::Color32::WHITE);
    if resp.clicked() {
        *value = !*value;
        resp.mark_changed();
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// 形状选择网格：三列迷你图标，点选即套用。
pub(crate) fn mind_shape_grid(ui: &mut egui::Ui, style: &mut crate::render::MindStyle, theme: &Theme) {
    ui.set_min_width(204.0);
    egui::Grid::new("markd_mind_shape_grid")
        .spacing([5.0, 5.0])
        .show(ui, |ui| {
            for (i, shape) in MindShape::ALL.iter().enumerate() {
                let selected = style.shape == *shape;
                let (rect, resp) =
                    ui.allocate_exact_size(egui::vec2(54.0, 34.0), egui::Sense::click());
                if resp.hovered() {
                    ui.painter()
                        .rect_filled(rect, 5.0, ui.visuals().widgets.hovered.weak_bg_fill);
                }
                if selected {
                    ui.painter()
                        .rect_filled(rect, 5.0, theme.accent.gamma_multiply(0.16));
                    ui.painter().rect_stroke(
                        rect,
                        5.0,
                        egui::Stroke::new(1.4, theme.accent),
                        egui::StrokeKind::Inside,
                    );
                }
                let icon = egui::Rect::from_center_size(rect.center(), egui::vec2(34.0, 21.0));
                crate::render::paint_shape_icon(
                    ui.painter(),
                    *shape,
                    icon,
                    ui.visuals().text_color(),
                    1.2,
                );
                if resp.on_hover_text(shape.label()).clicked() {
                    style.shape = *shape;
                    ui.close();
                }
                if (i + 1) % 3 == 0 {
                    ui.end_row();
                }
            }
            if MindShape::ALL.len() % 3 != 0 {
                ui.end_row();
            }
        });
}

/// 宽度菜单（连线 / 边框共用）：左对齐列表，当前值左侧打勾。
fn mind_width_menu(ui: &mut egui::Ui, value: &mut f32, options: &[f32], theme: &Theme) {
    ui.set_min_width(140.0);
    ui.spacing_mut().item_spacing.y = 2.0;
    for w in options {
        let selected = (*value - w).abs() < 0.01;
        let (rect, resp) =
            ui.allocate_exact_size(egui::vec2(150.0, 30.0), egui::Sense::click());
        if resp.hovered() {
            ui.painter()
                .rect_filled(rect, 5.0, ui.visuals().widgets.hovered.weak_bg_fill);
        }
        if selected {
            ui.painter().text(
                egui::pos2(rect.left() + 18.0, rect.center().y),
                egui::Align2::CENTER_CENTER,
                "✓",
                egui::FontId::proportional(14.0),
                theme.accent,
            );
        }
        let label = if *w <= 0.0 {
            "无".to_string()
        } else {
            format!("{}px", *w as i32)
        };
        ui.painter().text(
            egui::pos2(rect.left() + 40.0, rect.center().y),
            egui::Align2::LEFT_CENTER,
            label,
            egui::FontId::proportional(13.0),
            ui.visuals().text_color(),
        );
        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            *value = *w;
            ui.close();
        }
    }
}

/// 主题宽度菜单：固定宽度开关 + 宽度数值。
pub(crate) fn mind_topic_width_menu(
    ui: &mut egui::Ui,
    style: &mut crate::render::MindStyle,
    _theme: &Theme,
) {
    ui.set_min_width(280.0);
    ui.horizontal(|ui| {
        ui.checkbox(&mut style.fixed_width, "固定主题宽度");
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            spacing_spinner(
                ui,
                &mut style.width_px,
                "topic_width",
                style.fixed_width,
            );
        });
    });
}

/// 主题间距菜单：分支 / 子主题的水平、垂直间距，紧凑布局与恢复默认。
pub(crate) fn mind_spacing_menu(
    ui: &mut egui::Ui,
    style: &mut crate::render::MindStyle,
    branch_vertical: &mut bool,
    child_vertical: &mut bool,
    theme: &Theme,
) {
    ui.set_min_width(272.0);
    spacing_section(
        ui,
        "分支主题",
        &mut style.branch_gap_h,
        &mut style.branch_gap_v,
        branch_vertical,
        "branch",
        theme,
    );
    ui.add_space(8.0);
    spacing_section(
        ui,
        "子主题",
        &mut style.child_gap_h,
        &mut style.child_gap_v,
        child_vertical,
        "child",
        theme,
    );
    ui.add_space(8.0);
    if ui.checkbox(&mut style.compact, "一键紧凑布局").changed() {
        style.clear_positions();
    }
    ui.add_space(6.0);
    let reset = ui.add_sized(
        [ui.available_width(), 30.0],
        egui::Button::new("恢复默认 ⟲"),
    );
    if reset.clicked() {
        style.branch_gap_h = 56.0;
        style.branch_gap_v = 26.0;
        style.child_gap_h = 96.0;
        style.child_gap_v = 36.0;
        style.compact = false;
    }
}

/// 一组间距：标题 + 水平/垂直切换 + 滑杆 + 数值微调。
fn spacing_section(
    ui: &mut egui::Ui,
    title: &str,
    horizontal: &mut f32,
    vertical: &mut f32,
    is_vertical: &mut bool,
    id_salt: &str,
    theme: &Theme,
) {
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(title).strong());
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            axis_toggle(ui, is_vertical, id_salt, theme);
        });
    });
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        let value: &mut f32 = if *is_vertical { vertical } else { horizontal };
        let slider_w = (ui.available_width() - 88.0).max(90.0);
        ui.add_sized(
            [slider_w, 24.0],
            egui::Slider::new(value, 0.0..=200.0).show_value(false),
        );
        spacing_spinner(ui, value, id_salt, true);
    });
}

/// 水平 / 垂直 分段切换。
fn axis_toggle(ui: &mut egui::Ui, is_vertical: &mut bool, id_salt: &str, theme: &Theme) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(112.0, 26.0), egui::Sense::hover());
    let painter = ui.painter().clone();
    painter.rect_filled(
        rect,
        6.0,
        ui.visuals().widgets.inactive.weak_bg_fill,
    );
    let half = rect.width() / 2.0;
    let sel = if *is_vertical {
        egui::Rect::from_min_max(
            egui::pos2(rect.center().x, rect.top() + 2.0),
            egui::pos2(rect.right() - 2.0, rect.bottom() - 2.0),
        )
    } else {
        egui::Rect::from_min_max(
            egui::pos2(rect.left() + 2.0, rect.top() + 2.0),
            egui::pos2(rect.center().x, rect.bottom() - 2.0),
        )
    };
    painter.rect_filled(sel, 5.0, egui::Color32::WHITE);
    painter.rect_stroke(
        sel,
        5.0,
        egui::Stroke::new(1.0, theme.border),
        egui::StrokeKind::Inside,
    );
    let text_y = rect.center().y;
    painter.text(
        egui::pos2(rect.left() + half / 2.0, text_y),
        egui::Align2::CENTER_CENTER,
        "水平",
        egui::FontId::proportional(12.0),
        if *is_vertical {
            theme.dim
        } else {
            ui.visuals().text_color()
        },
    );
    painter.text(
        egui::pos2(rect.center().x + half / 2.0, text_y),
        egui::Align2::CENTER_CENTER,
        "垂直",
        egui::FontId::proportional(12.0),
        if *is_vertical {
            ui.visuals().text_color()
        } else {
            theme.dim
        },
    );
    let left = ui.interact(
        egui::Rect::from_min_max(rect.left_top(), egui::pos2(rect.center().x, rect.bottom())),
        ui.scope_id().with(id_salt).with("axis_h"),
        egui::Sense::click(),
    );
    let right = ui.interact(
        egui::Rect::from_min_max(egui::pos2(rect.center().x, rect.top()), rect.right_bottom()),
        ui.scope_id().with(id_salt).with("axis_v"),
        egui::Sense::click(),
    );
    if left.clicked() {
        *is_vertical = false;
    }
    if right.clicked() {
        *is_vertical = true;
    }
    left.on_hover_cursor(egui::CursorIcon::PointingHand);
    right.on_hover_cursor(egui::CursorIcon::PointingHand);
}

/// 「64px」数值框：右侧上下小箭头，每次点击 ±1；`enabled=false` 时置灰。
fn spacing_spinner(ui: &mut egui::Ui, value: &mut f32, id_salt: &str, enabled: bool) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(76.0, 28.0), egui::Sense::hover());
    let painter = ui.painter().clone();
    painter.rect_filled(rect, 5.0, ui.visuals().extreme_bg_color);
    painter.rect_stroke(
        rect,
        5.0,
        egui::Stroke::new(1.0, ui.visuals().widgets.inactive.bg_stroke.color),
        egui::StrokeKind::Inside,
    );
    let text_color = if enabled {
        ui.visuals().text_color()
    } else {
        ui.visuals().weak_text_color()
    };
    painter.text(
        egui::pos2(rect.left() + 9.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        format!("{}px", value.round() as i32),
        egui::FontId::proportional(12.0),
        text_color,
    );
    let arrow_x = rect.right() - 12.0;
    let up = egui::Rect::from_center_size(
        egui::pos2(arrow_x, rect.center().y - 5.0),
        egui::vec2(16.0, 9.0),
    );
    let down = egui::Rect::from_center_size(
        egui::pos2(arrow_x, rect.center().y + 5.0),
        egui::vec2(16.0, 9.0),
    );
    let sense = if enabled {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    let up_r = ui.interact(up, ui.scope_id().with(id_salt).with("spin_up"), sense);
    let down_r = ui.interact(
        down,
        ui.scope_id().with(id_salt).with("spin_down"),
        sense,
    );
    let color = text_color;
    painter.add(egui::Shape::convex_polygon(
        vec![
            egui::pos2(arrow_x - 3.0, up.center().y + 2.0),
            egui::pos2(arrow_x + 3.0, up.center().y + 2.0),
            egui::pos2(arrow_x, up.center().y - 3.0),
        ],
        color,
        egui::Stroke::NONE,
    ));
    painter.add(egui::Shape::convex_polygon(
        vec![
            egui::pos2(arrow_x - 3.0, down.center().y - 2.0),
            egui::pos2(arrow_x + 3.0, down.center().y - 2.0),
            egui::pos2(arrow_x, down.center().y + 3.0),
        ],
        color,
        egui::Stroke::NONE,
    ));
    if up_r.clicked() {
        *value = (*value + 1.0).min(200.0);
    }
    if down_r.clicked() {
        *value = (*value - 1.0).max(0.0);
    }
    if enabled {
        up_r.on_hover_cursor(egui::CursorIcon::PointingHand);
        down_r.on_hover_cursor(egui::CursorIcon::PointingHand);
    }
}

/// 边框类型菜单：勾选 + 线型预览 + 名称。
pub(crate) fn mind_border_type_menu(
    ui: &mut egui::Ui,
    style: &mut crate::render::MindStyle,
    theme: &Theme,
) {
    ui.set_min_width(190.0);
    ui.spacing_mut().item_spacing.y = 2.0;
    for kind in crate::render::MindBorderStyle::ALL {
        let selected = style.border_style == kind;
        let (rect, resp) =
            ui.allocate_exact_size(egui::vec2(200.0, 30.0), egui::Sense::click());
        if resp.hovered() {
            ui.painter()
                .rect_filled(rect, 5.0, ui.visuals().widgets.hovered.weak_bg_fill);
        }
        if selected {
            ui.painter().text(
                egui::pos2(rect.left() + 18.0, rect.center().y),
                egui::Align2::CENTER_CENTER,
                "✓",
                egui::FontId::proportional(14.0),
                theme.accent,
            );
        }
        let sample = egui::Rect::from_min_max(
            egui::pos2(rect.left() + 44.0, rect.center().y - 8.0),
            egui::pos2(rect.left() + 92.0, rect.center().y + 8.0),
        );
        crate::render::paint_border_style_sample(
            ui.painter(),
            kind,
            sample,
            ui.visuals().text_color(),
        );
        ui.painter().text(
            egui::pos2(rect.left() + 104.0, rect.center().y),
            egui::Align2::LEFT_CENTER,
            kind.label(),
            egui::FontId::proportional(13.0),
            ui.visuals().text_color(),
        );
        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            style.border_style = kind;
            style.dashed = kind.is_broken();
            ui.close();
        }
    }
}

/// 连线宽度菜单：左对齐的 1px–5px 列表，当前值左侧打勾。
pub(crate) fn mind_line_width_menu(
    ui: &mut egui::Ui,
    style: &mut crate::render::MindStyle,
    theme: &Theme,
) {
    mind_width_menu(
        ui,
        &mut style.line_width,
        &[1.0, 2.0, 3.0, 4.0, 5.0],
        theme,
    );
}

/// 边框宽度菜单：无 + 1px–5px 列表，当前值左侧打勾。
pub(crate) fn mind_border_width_menu(
    ui: &mut egui::Ui,
    style: &mut crate::render::MindStyle,
    theme: &Theme,
) {
    mind_width_menu(
        ui,
        &mut style.border_width,
        &[0.0, 1.0, 2.0, 3.0, 4.0, 5.0],
        theme,
    );
}

/// 连线类型选择网格：三列两行，点选即套用。
pub(crate) fn mind_connector_grid(
    ui: &mut egui::Ui,
    style: &mut crate::render::MindStyle,
    theme: &Theme,
) {
    ui.set_min_width(204.0);
    egui::Grid::new("markd_mind_connector_grid")
        .spacing([5.0, 5.0])
        .show(ui, |ui| {
            for (i, kind) in crate::render::MindConnector::ALL.iter().enumerate() {
                let selected = style.connector == *kind;
                let (rect, resp) =
                    ui.allocate_exact_size(egui::vec2(54.0, 34.0), egui::Sense::click());
                if resp.hovered() {
                    ui.painter()
                        .rect_filled(rect, 5.0, ui.visuals().widgets.hovered.weak_bg_fill);
                }
                if selected {
                    ui.painter()
                        .rect_filled(rect, 5.0, theme.accent.gamma_multiply(0.16));
                    ui.painter().rect_stroke(
                        rect,
                        5.0,
                        egui::Stroke::new(1.4, theme.accent),
                        egui::StrokeKind::Inside,
                    );
                }
                let icon = egui::Rect::from_center_size(rect.center(), egui::vec2(36.0, 25.0));
                crate::render::paint_connector_icon(
                    ui.painter(),
                    *kind,
                    icon,
                    ui.visuals().text_color(),
                    1.4,
                );
                if resp.on_hover_text(kind.label()).clicked() {
                    style.connector = *kind;
                    ui.close();
                }
                if (i + 1) % 3 == 0 {
                    ui.end_row();
                }
            }
            if crate::render::MindConnector::ALL.len() % 3 != 0 {
                ui.end_row();
            }
        });
}

