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

/// 粗细档位的显示名，按钮和菜单共用。
pub(crate) fn line_width_label(width: f32, taper: bool) -> String {
    let name = match width.round() as i32 {
        1 => "极细",
        2 => "细",
        3 => "中等",
        4 => "粗",
        5 => "极粗",
        _ => "自定义",
    };
    if taper {
        format!("{name} - 线条渐细")
    } else {
        name.to_string()
    }
}

/// 连线粗细菜单：五档粗细 × 等宽 / 由粗渐细，当前项左侧打勾。
pub(crate) fn mind_line_width_menu(
    ui: &mut egui::Ui,
    style: &mut crate::render::MindStyle,
    theme: &Theme,
) {
    const WIDTHS: [f32; 5] = [1.0, 2.0, 3.0, 4.0, 5.0];
    const NAMES: [&str; 5] = ["极细", "细", "中等", "粗", "极粗"];
    ui.set_min_width(190.0);
    ui.spacing_mut().item_spacing.y = 2.0;
    for (group, taper) in [false, true].into_iter().enumerate() {
        if group == 1 {
            ui.separator();
        }
        for (w, name) in WIDTHS.into_iter().zip(NAMES) {
            let selected = (style.line_width - w).abs() < 0.01 && style.line_taper == taper;
            let (rect, resp) =
                ui.allocate_exact_size(egui::vec2(180.0, 30.0), egui::Sense::click());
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
            let label = if taper {
                format!("{name} - 线条渐细")
            } else {
                name.to_string()
            };
            ui.painter().text(
                egui::pos2(rect.left() + 40.0, rect.center().y),
                egui::Align2::LEFT_CENTER,
                label,
                egui::FontId::proportional(13.0),
                ui.visuals().text_color(),
            );
            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                style.line_width = w;
                style.line_taper = taper;
                ui.close();
            }
        }
    }
}

/// 线条粗细按钮：白底细边框的选择框，左侧显示当前档名，右侧箭头。
pub(crate) fn mind_line_width_button(
    ui: &mut egui::Ui,
    width: f32,
    style: &crate::render::MindStyle,
    theme: &Theme,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, 34.0), egui::Sense::click());
    let fill = if resp.hovered() {
        theme.panel
    } else {
        theme.bg
    };
    ui.painter().rect(
        rect,
        7.0,
        fill,
        egui::Stroke::new(1.0, theme.border),
        egui::StrokeKind::Inside,
    );
    ui.painter().text(
        egui::pos2(rect.left() + 10.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        line_width_label(style.line_width, style.line_taper),
        egui::FontId::proportional(12.0),
        theme.text,
    );
    ui.painter().text(
        egui::pos2(rect.right() - 12.0, rect.center().y),
        egui::Align2::CENTER_CENTER,
        "⌄",
        egui::FontId::proportional(12.0),
        theme.dim,
    );
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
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

/// 分支下拉按钮的通用外观：白底、细边框、右侧箭头。
fn branch_dropdown_button(
    ui: &mut egui::Ui,
    width: f32,
    theme: &Theme,
    icon: impl FnOnce(&egui::Painter, egui::Rect),
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, 34.0), egui::Sense::click());
    let fill = if resp.hovered() {
        theme.panel
    } else {
        theme.bg
    };
    ui.painter().rect(
        rect,
        7.0,
        fill,
        egui::Stroke::new(1.0, theme.border),
        egui::StrokeKind::Inside,
    );
    let icon_rect = egui::Rect::from_min_max(
        egui::pos2(rect.left() + 8.0, rect.top() + 6.0),
        egui::pos2(rect.right() - 24.0, rect.bottom() - 6.0),
    );
    icon(ui.painter(), icon_rect);
    ui.painter().text(
        egui::pos2(rect.right() - 12.0, rect.center().y),
        egui::Align2::CENTER_CENTER,
        "⌄",
        egui::FontId::proportional(12.0),
        theme.dim,
    );
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// 线条类型图标：左下到右上的小弧线，实线 / 虚线 / 手绘三种笔触。
pub(crate) fn paint_line_style_icon(
    p: &egui::Painter,
    rect: egui::Rect,
    style: crate::render::MindLineStyle,
    color: egui::Color32,
) {
    let p0 = egui::pos2(rect.left() + 1.0, rect.bottom() - 1.0);
    let p1 = egui::pos2(rect.left() + rect.width() * 0.18, rect.top() + 1.0);
    let p2 = egui::pos2(rect.right() - 1.0, rect.top() + 1.0);
    let pts: Vec<egui::Pos2> = (0..=14)
        .map(|i| {
            let t = i as f32 / 14.0;
            let u = 1.0 - t;
            egui::pos2(
                u * u * p0.x + 2.0 * u * t * p1.x + t * t * p2.x,
                u * u * p0.y + 2.0 * u * t * p1.y + t * t * p2.y,
            )
        })
        .collect();
    let stroke = egui::Stroke::new(1.6, color);
    match style {
        crate::render::MindLineStyle::Solid => {
            p.add(egui::Shape::line(pts, stroke));
        }
        crate::render::MindLineStyle::Dashed => {
            crate::render::paint_dash_pattern(p, &pts, false, stroke, 3.0, 3.0);
        }
        crate::render::MindLineStyle::Sketch => {
            let mut jittered = pts;
            for (k, q) in jittered.iter_mut().enumerate().skip(1) {
                q.y += (k as f32 * 2.1).sin() * 0.8;
            }
            p.add(egui::Shape::line(jittered, stroke));
        }
    }
}

/// 终点图标：一条短横线 + 右侧终点标记。
pub(crate) fn paint_endpoint_icon(
    p: &egui::Painter,
    rect: egui::Rect,
    kind: crate::render::MindEndpoint,
    color: egui::Color32,
) {
    let tip = egui::pos2(rect.right() - 1.0, rect.center().y);
    p.line_segment(
        [
            egui::pos2(rect.left() + 1.0, rect.center().y),
            tip - egui::vec2(3.0, 0.0),
        ],
        egui::Stroke::new(1.4, color),
    );
    crate::render::paint_endpoint_marker(
        p,
        kind,
        tip,
        egui::Vec2::X,
        color,
        (rect.height() * 0.62).max(6.0),
    );
}

/// 线条类型按钮 + 实线 / 虚线 / 手绘弹窗。
pub(crate) fn mind_line_style_button(
    ui: &mut egui::Ui,
    width: f32,
    style: &mut crate::render::MindStyle,
    theme: &Theme,
) {
    let text = ui.visuals().text_color();
    let current = style.line_style;
    let resp = branch_dropdown_button(ui, width, theme, |p, rect| {
        paint_line_style_icon(p, rect, current, text);
    });
    egui::Popup::menu(&resp).show(|ui| {
        ui.set_min_width(206.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            for kind in crate::render::MindLineStyle::ALL {
                let selected = style.line_style == kind;
                let (rect, item) =
                    ui.allocate_exact_size(egui::vec2(64.0, 58.0), egui::Sense::click());
                if selected {
                    ui.painter().rect_filled(rect, 6.0, theme.border);
                } else if item.hovered() {
                    ui.painter().rect_filled(rect, 6.0, theme.panel);
                }
                let icon = egui::Rect::from_center_size(
                    egui::pos2(rect.center().x, rect.top() + 22.0),
                    egui::vec2(34.0, 24.0),
                );
                paint_line_style_icon(ui.painter(), icon, kind, ui.visuals().text_color());
                ui.painter().text(
                    egui::pos2(rect.center().x, rect.bottom() - 14.0),
                    egui::Align2::CENTER_CENTER,
                    kind.label(),
                    egui::FontId::proportional(13.0),
                    ui.visuals().text_color(),
                );
                if item.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    style.line_style = kind;
                    ui.close();
                }
            }
        });
    });
}

/// 线条终点按钮 + 4×3 终点弹窗。
pub(crate) fn mind_endpoint_button(
    ui: &mut egui::Ui,
    width: f32,
    style: &mut crate::render::MindStyle,
    theme: &Theme,
) {
    let text = ui.visuals().text_color();
    let current = style.endpoint;
    let resp = branch_dropdown_button(ui, width, theme, |p, rect| {
        paint_endpoint_icon(p, rect, current, text);
    });
    egui::Popup::menu(&resp).show(|ui| {
        ui.set_min_width(164.0);
        egui::Grid::new("markd_mind_endpoint_menu")
            .spacing([6.0, 6.0])
            .show(ui, |ui| {
                for (i, kind) in crate::render::MindEndpoint::ALL.iter().enumerate() {
                    let selected = style.endpoint == *kind;
                    let (rect, item) =
                        ui.allocate_exact_size(egui::vec2(48.0, 30.0), egui::Sense::click());
                    if selected {
                        ui.painter().rect_filled(rect, 5.0, theme.border);
                    } else if item.hovered() {
                        ui.painter().rect_filled(rect, 5.0, theme.panel);
                    }
                    let icon = rect.shrink(5.0);
                    paint_endpoint_icon(ui.painter(), icon, *kind, ui.visuals().text_color());
                    if item
                        .on_hover_text(kind.label())
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .clicked()
                    {
                        style.endpoint = *kind;
                        ui.close();
                    }
                    if (i + 1) % 3 == 0 {
                        ui.end_row();
                    }
                }
            });
    });
}

/// 线条颜色按钮 + 系统色板弹窗。
pub(crate) fn mind_line_color_button(
    ui: &mut egui::Ui,
    width: f32,
    style: &mut crate::render::MindStyle,
    recent: &mut Vec<egui::Color32>,
    hex: &mut String,
    more_open: &mut bool,
    theme: &Theme,
) {
    let current = style
        .line
        .unwrap_or_else(|| egui::Color32::from_rgb(0xB9, 0x50, 0x3E));
    let resp = branch_dropdown_button(ui, width, theme, |p, rect| {
        let swatch = egui::Rect::from_center_size(rect.center(), egui::vec2(rect.width(), 20.0));
        p.rect_filled(swatch, 5.0, current);
        p.rect_stroke(
            swatch,
            5.0,
            egui::Stroke::new(1.0, theme.border),
            egui::StrokeKind::Inside,
        );
    });
    let before = style.line;
    egui::Popup::menu(&resp).show(|ui| {
        mind_style_color_picker(
            ui,
            "markd_mind_line_color_system",
            &mut style.line,
            recent,
            hex,
            more_open,
            theme,
        );
    });
    if style.line != before {
        style.rainbow = false;
    }
}

/// 编号行：左侧标题，右侧当前编号样式的下拉按钮。
pub(crate) fn mind_numbering_row(
    ui: &mut egui::Ui,
    style: &mut crate::render::MindStyle,
    theme: &Theme,
) {
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new("编号").size(14.0));
        ui.with_layout(
            egui::Layout::right_to_left(egui::Align::Center),
            |ui| {
                let text = ui.visuals().text_color();
                let label = style.numbering.label();
                let resp = branch_dropdown_button(ui, 120.0, theme, |p, rect| {
                    p.text(
                        rect.left_center(),
                        egui::Align2::LEFT_CENTER,
                        label,
                        egui::FontId::proportional(14.0),
                        text,
                    );
                });
                egui::Popup::menu(&resp).show(|ui| {
                    ui.set_min_width(210.0);
                    let mut chosen_style = None;
                    for kind in crate::render::MindNumbering::ALL {
                        if numbering_item(
                            ui,
                            style.numbering == kind,
                            kind.label(),
                            theme,
                        ) {
                            chosen_style = Some(kind);
                        }
                    }
                    ui.separator();
                    let mut chosen_depth = None;
                    for depth in crate::render::MindNumberingDepth::ALL {
                        if numbering_item(
                            ui,
                            style.numbering_depth == depth,
                            depth.label(),
                            theme,
                        ) {
                            chosen_depth = Some(depth);
                        }
                    }
                    if let Some(kind) = chosen_style {
                        style.numbering = kind;
                        ui.close();
                    } else if let Some(depth) = chosen_depth {
                        style.numbering_depth = depth;
                        ui.close();
                    }
                });
            },
        );
    });
}

/// 编号弹窗里的一行：选中时左侧显示蓝色对勾。
fn numbering_item(
    ui: &mut egui::Ui,
    selected: bool,
    label: &str,
    theme: &Theme,
) -> bool {
    let (rect, resp) =
        ui.allocate_exact_size(egui::vec2(210.0, 30.0), egui::Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(rect, 5.0, theme.panel);
    }
    if selected {
        ui.painter().text(
            rect.left_center() + egui::vec2(12.0, 0.0),
            egui::Align2::LEFT_CENTER,
            "✓",
            egui::FontId::proportional(15.0),
            egui::Color32::from_rgb(0x2F, 0x6F, 0xE4),
        );
    }
    ui.painter().text(
        rect.left_center() + egui::vec2(30.0, 0.0),
        egui::Align2::LEFT_CENTER,
        label,
        egui::FontId::proportional(14.0),
        ui.visuals().text_color(),
    );
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
}

/// 彩虹分支行：左侧勾选框，右侧当前配色圆环按钮。
pub(crate) fn mind_rainbow_row(
    ui: &mut egui::Ui,
    style: &mut crate::render::MindStyle,
    theme: &Theme,
) {
    ui.horizontal(|ui| {
        let (rect, resp) =
            ui.allocate_exact_size(egui::vec2(18.0, 18.0), egui::Sense::click());
        let checked = style.rainbow;
        if checked {
            ui.painter()
                .rect_filled(rect, 4.0, egui::Color32::from_rgb(0x2F, 0x6F, 0xE4));
            let c = rect.center();
            let stroke = egui::Stroke::new(2.0, egui::Color32::WHITE);
            ui.painter()
                .line_segment([c + egui::vec2(-4.5, 0.0), c + egui::vec2(-1.0, 3.5)], stroke);
            ui.painter()
                .line_segment([c + egui::vec2(-1.0, 3.5), c + egui::vec2(5.0, -4.0)], stroke);
        } else {
            ui.painter().rect(
                rect,
                4.0,
                theme.bg,
                egui::Stroke::new(1.2, theme.border),
                egui::StrokeKind::Inside,
            );
        }
        if resp
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked()
        {
            style.rainbow = !checked;
        }
        ui.add_space(6.0);
        ui.label(egui::RichText::new("彩虹分支").size(14.0));
        ui.with_layout(
            egui::Layout::right_to_left(egui::Align::Center),
            |ui| {
                let palette = style.rainbow_palette as usize;
                let resp = branch_dropdown_button(ui, 104.0, theme, |p, rect| {
                    paint_rainbow_wheel(
                        p,
                        rect.center(),
                        rect.height().min(rect.width()) * 0.40,
                        palette,
                        theme,
                    );
                });
                egui::Popup::menu(&resp).show(|ui| mind_rainbow_menu(ui, style, theme));
            },
        );
    });
}

/// 四象限圆环：显示某套彩虹配色的前四种颜色。
fn paint_rainbow_wheel(
    painter: &egui::Painter,
    center: egui::Pos2,
    radius: f32,
    palette: usize,
    theme: &Theme,
) {
    use std::f32::consts::{FRAC_PI_2, TAU};
    let pal = crate::render::RAINBOW_PALETTES[palette % crate::render::RAINBOW_PALETTES.len()];
    let gap = 0.06;
    for i in 0..4 {
        let a0 = -FRAC_PI_2 + TAU * i as f32 / 4.0 + gap;
        let a1 = -FRAC_PI_2 + TAU * (i + 1) as f32 / 4.0 - gap;
        let mut pts = vec![center];
        for k in 0..=6 {
            let a = a0 + (a1 - a0) * k as f32 / 6.0;
            pts.push(center + egui::vec2(a.cos(), a.sin()) * radius);
        }
        let c = pal[i % pal.len()];
        painter.add(egui::Shape::convex_polygon(
            pts,
            egui::Color32::from_rgb(c[0], c[1], c[2]),
            egui::Stroke::NONE,
        ));
    }
    painter.circle_filled(center, radius * 0.46, theme.bg);
}

/// 彩虹配色弹窗：3 列圆环，选中项带浅灰底。
pub(crate) fn mind_rainbow_menu(
    ui: &mut egui::Ui,
    style: &mut crate::render::MindStyle,
    theme: &Theme,
) {
    ui.set_min_width(190.0);
    egui::Grid::new("markd_rainbow_palettes")
        .spacing([10.0, 10.0])
        .show(ui, |ui| {
            for i in 0..crate::render::RAINBOW_PALETTES.len() {
                let selected = style.rainbow_palette as usize == i;
                let (rect, resp) =
                    ui.allocate_exact_size(egui::vec2(56.0, 56.0), egui::Sense::click());
                if selected {
                    ui.painter().rect_filled(rect, 8.0, theme.border);
                } else if resp.hovered() {
                    ui.painter().rect_filled(rect, 8.0, theme.panel);
                }
                paint_rainbow_wheel(
                    ui.painter(),
                    rect.center(),
                    19.0,
                    i,
                    theme,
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
            if crate::render::RAINBOW_PALETTES.len() % 3 != 0 {
                ui.end_row();
            }
        });
}

pub(crate) fn mind_connector_button(
    ui: &mut egui::Ui,
    width: f32,
    style: &mut crate::render::MindStyle,
    theme: &Theme,
) {
    let text = ui.visuals().text_color();
    let current = style.connector;
    let resp = branch_dropdown_button(ui, width, theme, |p, rect| {
        crate::render::paint_connector_icon(p, current, rect, text, 1.4);
    });
    egui::Popup::menu(&resp).show(|ui| mind_connector_grid(ui, style, theme));
}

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
                if selected {
                    ui.painter().rect_filled(rect, 5.0, theme.border);
                } else if resp.hovered() {
                    ui.painter().rect_filled(rect, 5.0, theme.panel);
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

