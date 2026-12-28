use super::*;

/// 下拉菜单里的「图标 + 文字」条目；图标来自编译期嵌入的 SVG（IconCache）。
fn menu_icon_item(
    ui: &mut egui::Ui,
    cache: &mut markd_ui_icons::icons::IconCache,
    icon_key: &str,
    label: &str,
) -> bool {
    let texture = cache.ui_texture(ui, icon_key);
    let image = egui::Image::new(&texture)
        .fit_to_exact_size(egui::vec2(16.0, 16.0))
        .tint(ui.visuals().widgets.active.fg_stroke.color);
    ui.add(egui::Button::image_and_text(image, label).frame(false))
        .clicked()
}

/// 纯文字下拉工具按钮；`active=true` 时无论悬浮与否都持久高亮（`TYPO_TILE_ACTIVE`）。
/// 返回按钮响应，供调用方检测点击以切换单选工具。
/// 下拉菜单里的「手绘图标 + 文字」条目；图标由 draw_ribbon_icon 即时绘制。
fn menu_drawn_item(ui: &mut egui::Ui, glyph: &str, label: &str) -> bool {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(180.0, 22.0), egui::Sense::click());
    let icon_rect = egui::Rect::from_center_size(
        egui::pos2(rect.left() + 11.0, rect.center().y),
        egui::vec2(16.0, 16.0),
    );
    let fg = ui.visuals().widgets.active.fg_stroke.color;
    draw_ribbon_icon(ui.painter(), icon_rect, glyph, fg);
    ui.painter().text(
        egui::pos2(rect.left() + 26.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        egui::FontId::proportional(12.0),
        fg,
    );
    response.clicked()
}

/// 三分区工具按钮：左侧 SVG 图标 + 中间文字是主按钮（点击触发动作），
/// 右侧倒三角是独立的菜单按钮（点击展开下拉）。返回 (主按钮响应, 菜单响应, 菜单内容)。
/// `active=true` 时无论悬浮与否都持久高亮 `TYPO_TILE_ACTIVE`（四按钮统一）。
#[allow(clippy::too_many_arguments)]
pub(crate) fn tools_icon_text_menu_button<R>(
    ui: &mut egui::Ui,
    cache: &mut markd_ui_icons::icons::IconCache,
    id: &'static str,
    icon_key: &'static str,
    label: &str,
    size: egui::Vec2,
    active: bool,
    content: impl FnOnce(&mut egui::Ui, &mut markd_ui_icons::icons::IconCache) -> R,
) -> (
    egui::Response,
    egui::Response,
    Option<egui::InnerResponse<R>>,
) {
    let caret_w = 14.0;
    // 两个交互区：左侧主按钮占满剩余宽度，右侧窄条是菜单按钮。
    let (main_resp, menu_resp, inner) = ui
        .push_id(id, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
                let main = ui.add_sized(
                    egui::vec2(size.x - caret_w, size.y),
                    egui::Button::new("").frame(false),
                );
                let (menu, inner) = egui::containers::menu::MenuButton::from_button(
                    egui::Button::new("")
                        .min_size(egui::vec2(caret_w, size.y))
                        .frame(false),
                )
                .ui(ui, |ui| content(ui, cache));
                (main, menu, inner)
            })
            .inner
        })
        .inner;

    // 整个控件用一块背景 + 边框包起来，视觉上仍是一个按钮。
    let rect = egui::Rect::from_min_size(
        main_resp.rect.min,
        egui::vec2(main_resp.rect.width() + menu_resp.rect.width(), size.y),
    );
    let any_hover = main_resp.hovered() || menu_resp.hovered();
    let any_pressed =
        main_resp.is_pointer_button_down_on() || menu_resp.is_pointer_button_down_on();
    // 选中：始终高亮；未选中：悬浮/按下才高亮，离开恢复透明。
    let fill = if active || any_hover || any_pressed {
        TYPO_TILE_ACTIVE
    } else {
        TYPO_TILE_BG
    };
    let painter = ui.painter();
    painter.rect_filled(rect, 3.0, fill);
    painter.rect_stroke(
        rect,
        3.0,
        egui::Stroke::new(1.0, ui.visuals().widgets.noninteractive.bg_stroke.color),
        egui::StrokeKind::Inside,
    );
    // 激活背景是浅色，前景保持默认深色即可。
    let fg = ui.visuals().widgets.active.fg_stroke.color;
    let icon = (rect.height() * 0.68).min(16.0);
    let icon_x = rect.left() + 3.0 + icon * 0.5;
    cache.paint_ui(
        ui,
        egui::Rect::from_center_size(egui::pos2(icon_x, rect.center().y), egui::vec2(icon, icon)),
        icon_key,
        icon,
        fg,
    );
    let text_left = icon_x + icon * 0.5 + 2.0;
    let text_right = rect.right() - caret_w;
    painter.text(
        egui::pos2((text_left + text_right) * 0.5, rect.center().y),
        egui::Align2::CENTER_CENTER,
        label,
        egui::FontId::proportional(11.0),
        fg,
    );
    cache.paint_ui(
        ui,
        egui::Rect::from_center_size(
            egui::pos2(rect.right() - caret_w * 0.5 - 1.0, rect.center().y),
            egui::vec2(10.0, 10.0),
        ),
        "arch:arrow-down-s-line",
        10.0,
        fg,
    );
    (
        main_resp.on_hover_text(label.to_string()),
        menu_resp.on_hover_text(format!("{label}选项")),
        inner,
    )
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn tools_box(
    ui: &mut egui::Ui,
    icon_cache: &mut markd_ui_icons::icons::IconCache,
    auto_wrap: bool,
    auto_avoid: bool,
    repeat_connector: bool,
    repeat_shape: bool,
    active_tool: ActiveTool,
) -> Option<ToolsAction> {
    let mut action = None;
    let (rect, _) =
        ui.allocate_exact_size(egui::vec2(TOOLS_BOX_W, TYPO_BOX_H), egui::Sense::hover());
    let visuals = ui.visuals();
    let painter = ui.painter();
    painter.rect_filled(rect, 6.0, visuals.widgets.inactive.bg_fill);
    painter.rect_stroke(
        rect,
        6.0,
        egui::Stroke::new(1.0, visuals.widgets.noninteractive.bg_stroke.color),
        egui::StrokeKind::Inside,
    );
    let mut box_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect.shrink(10.0))
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    box_ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
    box_ui.add_space(4.0);
    {
        let ui = &mut box_ui;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(4.0, 0.0);
            let (select_main, _select_menu, _) = tools_icon_text_menu_button(
                ui,
                icon_cache,
                "tools_select",
                "arch:pointer-2",
                "选择",
                egui::vec2(TOOLS_BTN_W, TOOLS_BTN_H),
                active_tool == ActiveTool::Select,
                |ui, icon_cache| {
                    ui.set_width(190.0);
                    // 前两项用编译期嵌入的 SVG；后三项手绘虚线框图标。
                    if menu_icon_item(ui, icon_cache, "arch:pointer-2", "选择") {
                        action = Some(ToolsAction::Select);
                    }
                    if menu_icon_item(ui, icon_cache, "arch:taosuo-line", "套索选择") {
                        action = Some(ToolsAction::LassoSelect);
                    }
                    for (label, glyph, kind) in [
                        ("选中全部", "选全部", ToolsAction::SelectAll),
                        ("选中所有连接线", "选连线", ToolsAction::SelectAllEdges),
                        ("选中所有形状", "选形状", ToolsAction::SelectAllShapes),
                        ("选中所有文本框", "选文本", ToolsAction::SelectAllText),
                    ] {
                        if menu_drawn_item(ui, glyph, label) {
                            action = Some(kind);
                        }
                    }
                    // “更多选择”暂不需要，已移除。
                },
            );
            // 选择按钮主体点击 = 激活选择工具（进入拖拽画圆角矩形模式）。
            if select_main.clicked() {
                // 主体点击 = 下拉第一项"选择"。
                action = Some(ToolsAction::Select);
            }
            let (shape_main, _shape_menu, _) = tools_icon_text_menu_button(
                ui,
                icon_cache,
                "tools_shape",
                "arch:shape-roundrect",
                "形状",
                egui::vec2(TOOLS_BTN_W, TOOLS_BTN_H),
                active_tool == ActiveTool::Shape,
                |ui, _icon_cache| {
                    ui.set_width(190.0);
                    for (glyph, label, shape) in [
                        ("形矩形", "矩形工具", ShapeTool::Rect),
                        ("形椭圆", "椭圆工具", ShapeTool::Ellipse),
                        ("形线条", "线条工具", ShapeTool::Line),
                        ("形贝塞尔", "贝塞尔曲线工具", ShapeTool::Bezier),
                    ] {
                        if menu_drawn_item(ui, glyph, label) {
                            action = Some(ToolsAction::Shape(shape));
                        }
                    }
                    ui.separator();
                    let mut repeat = repeat_shape;
                    if ui.checkbox(&mut repeat, "重复当前工具").clicked() {
                        action = Some(ToolsAction::RepeatShape);
                    }
                },
            );
            // 形状按钮主体点击 = 激活形状工具并进入绘制模式（默认圆角矩形）。
            if shape_main.clicked() {
                action = Some(ToolsAction::Shape(ShapeTool::Rect));
            }
        });
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(4.0, 0.0);
            let (text_main, _text_menu, _) = tools_icon_text_menu_button(
                ui,
                icon_cache,
                "tools_text",
                "arch:text",
                "文本",
                egui::vec2(TOOLS_BTN_W, TOOLS_BTN_H),
                active_tool == ActiveTool::Text,
                |ui, _icon_cache| {
                    ui.set_width(210.0);
                    if menu_drawn_item(ui, "文本固定", "不自动调整文本框大小") {
                        action = Some(ToolsAction::TextNoAutoSize);
                    }
                    if menu_drawn_item(ui, "文本适应", "根据文字调整文本框大小") {
                        action = Some(ToolsAction::TextFitToText);
                    }
                    ui.separator();
                    let mut wrap = auto_wrap;
                    if ui.checkbox(&mut wrap, "自动换行").clicked() {
                        action = Some(ToolsAction::ToggleAutoWrap);
                    }
                },
            );
            // 左侧主体点击 = 激活文本工具并插入纯文本节点；右侧三角仍展开菜单。
            if text_main.clicked() {
                action = Some(ToolsAction::InsertText);
            }
            let (conn_main, _conn_menu, _) = tools_icon_text_menu_button(
                ui,
                icon_cache,
                "tools_connector",
                "arch:line",
                "连接线",
                egui::vec2(TOOLS_BTN_W, TOOLS_BTN_H),
                active_tool == ActiveTool::Connector,
                |ui, icon_cache| {
                    ui.set_width(190.0);
                    // 图标均为编译期嵌入的 SVG（见 markd-ui-icons 的 architecture_icon_bytes）。
                    // 直线连接线已移除：与默认“连接线”重复。
                    for (label, icon, connector) in [
                        ("连接线", "arch:line", ConnectorTool::Connector),
                        ("曲线连接线", "arch:vector-spline", ConnectorTool::Curved),
                        ("自由连接线", "arch:infinity-2", ConnectorTool::Freeform),
                    ] {
                        if menu_icon_item(ui, icon_cache, icon, label) {
                            action = Some(ToolsAction::Connector(connector));
                        }
                    }
                    if menu_icon_item(ui, icon_cache, "arch:vector-bezier-circle", "连接点工具")
                    {
                        action = Some(ToolsAction::ConnectorPoint);
                    }
                    ui.separator();
                    let mut repeat = repeat_connector;
                    if ui.checkbox(&mut repeat, "重复当前工具").clicked() {
                        action = Some(ToolsAction::ToggleRepeatConnector);
                    }
                    let mut avoid = auto_avoid;
                    if ui.checkbox(&mut avoid, "自动避障").clicked() {
                        action = Some(ToolsAction::ToggleAutoAvoid);
                    }
                },
            );
            // 连接线按钮主体点击 = 激活连接线工具。
            if conn_main.clicked() {
                // 主体点击 = 下拉第一项"连接线"。
                action = Some(ToolsAction::Connector(ConnectorTool::Connector));
            }
        });
    }
    action
}

pub(crate) fn color_grid(
    ui: &mut egui::Ui,
    colors: &[egui::Color32],
    cols: usize,
    cell: f32,
    mut on_pick: impl FnMut(egui::Color32),
) {
    for (row, chunk) in colors.chunks(cols).enumerate() {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(3.0, 0.0);
            for (col, color) in chunk.iter().enumerate() {
                let (rect, response) =
                    ui.allocate_exact_size(egui::vec2(cell, cell), egui::Sense::click());
                ui.painter().rect_filled(rect, 2.0, *color);
                ui.painter().rect_stroke(
                    rect,
                    2.0,
                    egui::Stroke::new(1.0, egui::Color32::from_gray(180)),
                    egui::StrokeKind::Inside,
                );
                if response.clicked() {
                    on_pick(*color);
                }
                let _ = response.on_hover_text(format!("颜色 {}", row * cols + col + 1));
            }
        });
    }
}

pub(crate) fn styled_dropdown_button<R>(
    ui: &mut egui::Ui,
    cache: &mut markd_ui_icons::icons::IconCache,
    id: &'static str,
    label: &str,
    icon_key: &'static str,
    size: egui::Vec2,
    bottom_color: Option<egui::Color32>,
    content: impl FnOnce(&mut egui::Ui) -> R,
) {
    let (response, _) = ui
        .push_id(id, |ui| {
            egui::containers::menu::MenuButton::from_button(
                egui::Button::new("").min_size(size).frame(false),
            )
            .ui(ui, content)
        })
        .inner;
    let rect = response.rect;
    let visuals = ui.visuals();
    let fg = visuals.widgets.active.fg_stroke.color;
    let bg = if response.hovered() || response.clicked() {
        egui::Color32::from_rgb(0xE9, 0xE9, 0xE9)
    } else {
        egui::Color32::from_rgb(0xFC, 0xFC, 0xFC)
    };
    let painter = ui.painter();
    painter.rect_filled(rect, 3.0, bg);
    painter.rect_stroke(
        rect,
        3.0,
        egui::Stroke::new(1.0, egui::Color32::from_gray(210)),
        egui::StrokeKind::Inside,
    );
    let icon = 14.0;
    // 无底部色条的按钮让图标在按钮内垂直居中；带色条时图标位于色条上方的剩余空间里。
    let icon_y = if bottom_color.is_some() {
        rect.top() + 9.0
    } else {
        rect.center().y
    };
    cache.paint_ui(
        ui,
        egui::Rect::from_center_size(
            egui::pos2(rect.left() + 14.0, icon_y),
            egui::vec2(icon, icon),
        ),
        icon_key,
        icon,
        fg,
    );
    if let Some(color) = bottom_color {
        let strip = egui::Rect::from_center_size(
            egui::pos2(rect.left() + 14.0, rect.bottom() - 5.0),
            egui::vec2(20.0, 4.0),
        );
        painter.rect_filled(strip, 2.0, color);
        painter.rect_stroke(
            strip,
            2.0,
            egui::Stroke::new(1.0, egui::Color32::from_gray(160)),
            egui::StrokeKind::Inside,
        );
    }
    painter.text(
        egui::pos2(rect.left() + 30.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        egui::FontId::proportional(12.0),
        fg,
    );
    let caret = 10.0;
    cache.paint_ui(
        ui,
        egui::Rect::from_center_size(
            egui::pos2(rect.right() - 12.0, rect.center().y),
            egui::vec2(caret, caret),
        ),
        "arch:arrow-down-s-line",
        caret,
        fg,
    );
}

pub(crate) fn style_box(
    ui: &mut egui::Ui,
    cache: &mut markd_ui_icons::icons::IconCache,
    recent_colors: &[egui::Color32],
    border_color: egui::Color32,
    selected: usize,
) -> Option<StyleAction> {
    let presets = style_presets();
    let theme = theme_colors();
    let standard = standard_colors();
    let shadows = shadow_presets();
    let recent: Vec<_> = if recent_colors.is_empty() {
        standard.clone()
    } else {
        recent_colors.to_vec()
    };
    let mut action = None;

    let (rect, _) =
        ui.allocate_exact_size(egui::vec2(STYLE_BOX_W, TYPO_BOX_H), egui::Sense::hover());
    let visuals = ui.visuals();
    let fill = visuals.widgets.inactive.bg_fill;
    let stroke_color = visuals.widgets.noninteractive.bg_stroke.color;
    let fg = visuals.widgets.active.fg_stroke.color;
    let painter = ui.painter();
    painter.rect_filled(rect, 6.0, fill);
    painter.rect_stroke(
        rect,
        6.0,
        egui::Stroke::new(1.0, stroke_color),
        egui::StrokeKind::Inside,
    );

    let mut inner = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect.shrink(6.0))
            .layout(egui::Layout::top_down(egui::Align::Center)),
    );
    inner.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
    inner.vertical(|ui| {
        ui.add_space(4.0);
        ui.allocate_ui_with_layout(
            egui::vec2(rect.width() - 12.0, 30.0),
            egui::Layout::top_down(egui::Align::Center),
            |ui| {
                let (response, _) = ui
                    .push_id("style_presets", |ui| {
                        egui::containers::menu::MenuButton::from_button(
                            egui::Button::new("")
                                .min_size(egui::vec2(rect.width() - 12.0, 30.0))
                                .frame(false),
                        )
                        .ui(ui, |ui| {
                            ui.set_width(264.0);
                            ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
                            for (row, chunk) in presets.chunks(8).enumerate() {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing = egui::vec2(4.0, 0.0);
                                    for (col, preset) in chunk.iter().enumerate() {
                                        let index = row * 8 + col;
                                        let (cell, response) = ui.allocate_exact_size(
                                            egui::vec2(28.0, 28.0),
                                            egui::Sense::click(),
                                        );
                                        paint_style_swatch(
                                            ui.painter(),
                                            cell,
                                            *preset,
                                            index == selected,
                                        );
                                        if response.clicked() {
                                            action = Some(StyleAction::Preset(index));
                                        }
                                    }
                                });
                            }
                        })
                    })
                    .inner;
                let pr = response.rect;
                let y = pr.top() + (pr.height() - STYLE_SWATCH_H) * 0.5;
                let swatch_w =
                    ((pr.width() - 24.0 - 7.0 * STYLE_SWATCH_GAP) / 8.0).max(STYLE_SWATCH_W);
                for col in 0..8 {
                    let cell = egui::Rect::from_min_size(
                        egui::pos2(
                            pr.left() + 4.0 + col as f32 * (swatch_w + STYLE_SWATCH_GAP),
                            y,
                        ),
                        egui::vec2(swatch_w, STYLE_SWATCH_H),
                    );
                    paint_style_swatch(ui.painter(), cell, presets[col], col == selected);
                }
                ui.painter().text(
                    egui::pos2(pr.right() - 6.0, pr.center().y),
                    egui::Align2::RIGHT_CENTER,
                    "▾",
                    egui::FontId::proportional(11.0),
                    fg,
                );
            },
        );

        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(4.0, 0.0);
            ui.allocate_ui_with_layout(
                egui::vec2(92.0, 28.0),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    styled_dropdown_button(
                        ui,
                        cache,
                        "style_fill",
                        "填充",
                        "arch:paint-fill",
                        egui::vec2(92.0, 28.0),
                        None,
                        |ui| {
                            ui.set_width(236.0);
                            ui.label("填充颜色");
                            color_grid(ui, &recent, 8, 18.0, |c| {
                                action = Some(StyleAction::FillColor(c));
                            });
                            ui.separator();
                            ui.label("主题颜色");
                            color_grid(ui, &theme, 10, 16.0, |c| {
                                action = Some(StyleAction::FillColor(c));
                            });
                            ui.separator();
                            ui.label("标准颜色");
                            color_grid(ui, &standard, 12, 16.0, |c| {
                                action = Some(StyleAction::FillColor(c));
                            });
                            ui.separator();
                            let more_id = egui::Id::unique("arch_ribbon_fill_more");
                            let mut more = ui
                                .ctx()
                                .data(|d| d.get_temp::<egui::Color32>(more_id))
                                .unwrap_or(egui::Color32::WHITE);
                            let more_out = markd_ui_color_picker::color_button_rgba(
                                ui,
                                ("arch_ribbon_fill_color",),
                                &picker_theme(ui),
                                &mut more,
                            );
                            if more_out.changed {
                                ui.ctx().data_mut(|d| d.insert_temp(more_id, more));
                                action = Some(StyleAction::FillColor(more));
                            }
                            ui.label("更多颜色");
                            if ui.button("取色器").clicked() {
                                action = Some(StyleAction::Eyedropper);
                            }
                            if ui.button("无填充").clicked() {
                                action = Some(StyleAction::NoFill);
                            }
                            if ui.button("填充选项...").clicked() {
                                action = Some(StyleAction::FillOptions);
                            }
                        },
                    );
                },
            );
            ui.allocate_ui_with_layout(
                egui::vec2(92.0, 28.0),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    styled_dropdown_button(
                        ui,
                        cache,
                        "style_line",
                        "线条",
                        "arch:brush",
                        egui::vec2(92.0, 28.0),
                        Some(border_color),
                        |ui| {
                            ui.set_width(236.0);
                            ui.label("线条颜色");
                            color_grid(ui, &recent, 8, 18.0, |c| {
                                action = Some(StyleAction::StrokeColor(c));
                            });
                            ui.separator();
                            ui.label("主题颜色");
                            color_grid(ui, &theme, 10, 16.0, |c| {
                                action = Some(StyleAction::StrokeColor(c));
                            });
                            ui.separator();
                            ui.label("标准颜色");
                            color_grid(ui, &standard, 12, 16.0, |c| {
                                action = Some(StyleAction::StrokeColor(c));
                            });
                            ui.separator();
                            let more_id = egui::Id::unique("arch_ribbon_stroke_more");
                            let mut more = ui
                                .ctx()
                                .data(|d| d.get_temp::<egui::Color32>(more_id))
                                .unwrap_or(egui::Color32::BLACK);
                            let more_out = markd_ui_color_picker::color_button_rgba(
                                ui,
                                ("arch_ribbon_stroke_color",),
                                &picker_theme(ui),
                                &mut more,
                            );
                            if more_out.changed {
                                ui.ctx().data_mut(|d| d.insert_temp(more_id, more));
                                action = Some(StyleAction::StrokeColor(more));
                            }
                            ui.label("更多颜色");
                            if ui.button("取色器").clicked() {
                                action = Some(StyleAction::Eyedropper);
                            }
                            if ui.button("无边框").clicked() {
                                action = Some(StyleAction::NoStroke);
                            }
                            ui.separator();
                            ui.menu_button("粗细  ▸", |ui| {
                                for (label, width) in
                                    [("细", 1.0), ("中等", 2.0), ("粗", 4.0), ("特粗", 6.0)]
                                {
                                    if ui.button(label).clicked() {
                                        action = Some(StyleAction::StrokeWidth(width));
                                    }
                                }
                            });
                            ui.menu_button("虚线  ▸", |ui| {
                                for label in ["无", "方点", "短划线", "长划线"] {
                                    let _ = ui.button(label);
                                }
                            });
                            ui.menu_button("箭头  ▸", |ui| {
                                for label in ["无", "前端", "后端", "两端"] {
                                    let _ = ui.button(label);
                                }
                            });
                            if ui.button("线条选项...").clicked() {
                                action = Some(StyleAction::StrokeOptions);
                            }
                        },
                    );
                },
            );
            ui.allocate_ui_with_layout(
                egui::vec2(92.0, 28.0),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    styled_dropdown_button(
                        ui,
                        cache,
                        "style_shadow",
                        "阴影",
                        "arch:shadow",
                        egui::vec2(92.0, 28.0),
                        None,
                        |ui| {
                            ui.set_width(224.0);
                            if ui.button("无阴影").clicked() {
                                action = Some(StyleAction::NoShadow);
                            }
                            for (section, label) in [(0usize, "外"), (1, "内"), (2, "透视")] {
                                ui.separator();
                                ui.label(label);
                                let items: Vec<_> = shadows
                                    .iter()
                                    .filter(|(_, group)| *group == section)
                                    .map(|(preset, _)| *preset)
                                    .collect();
                                for chunk in items.chunks(3) {
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
                                        for preset in chunk {
                                            let (cell, response) = ui.allocate_exact_size(
                                                egui::vec2(30.0, 30.0),
                                                egui::Sense::click(),
                                            );
                                            let icon = egui::Rect::from_center_size(
                                                cell.center(),
                                                egui::vec2(16.0, 16.0),
                                            );
                                            let painter = ui.painter();
                                            painter.rect_filled(
                                                icon.translate(preset.offset * 0.35),
                                                2.0,
                                                preset.color,
                                            );
                                            painter.rect_filled(icon, 2.0, rgb(0x2563EB));
                                            painter.rect_stroke(
                                                icon,
                                                2.0,
                                                egui::Stroke::new(1.0, rgb(0x1D4ED8)),
                                                egui::StrokeKind::Inside,
                                            );
                                            if response.clicked() {
                                                action = Some(StyleAction::Shadow(*preset));
                                            }
                                        }
                                    });
                                }
                            }
                            ui.separator();
                            if ui.button("阴影选项...").clicked() {
                                action = Some(StyleAction::ShadowOptions);
                            }
                        },
                    );
                },
            );
        });
    });
    action
}

pub(crate) fn lock_check(
    ui: &mut egui::Ui,
    label: &str,
    flags: u32,
    bit: u32,
    action: &mut Option<ArrangeAction>,
) {
    // 「一键锁定」的选中态由全部大小/位置锁定项是否都已置位推导。
    let mut checked = if bit == LOCK_ALL {
        flags & LOCK_BASIC_MASK == LOCK_BASIC_MASK
    } else {
        flags & bit != 0
    };
    if ui.checkbox(&mut checked, label).clicked() {
        *action = Some(ArrangeAction::Lock(bit, checked));
    }
}

/// 图标+文字下拉菜单条目：左侧手绘图标 + 文字；禁用时置灰且不可点。
fn arrange_menu_item(ui: &mut egui::Ui, glyph: &str, label: &str, enabled: bool) -> bool {
    let width = ui.available_width().max(140.0);
    let sense = if enabled {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, 28.0), sense);
    let visuals = ui.visuals();
    let mut fg = visuals.widgets.active.fg_stroke.color;
    if !enabled {
        fg = fg.gamma_multiply(0.38);
    }
    let painter = ui.painter();
    if enabled && response.hovered() {
        painter.rect_filled(
            rect.shrink2(egui::vec2(3.0, 1.0)),
            3.0,
            visuals.widgets.hovered.bg_fill,
        );
    }
    let icon_rect = egui::Rect::from_center_size(
        egui::pos2(rect.left() + 19.0, rect.center().y),
        egui::vec2(16.0, 16.0),
    );
    draw_ribbon_icon(painter, icon_rect, glyph, fg);
    painter.text(
        egui::pos2(rect.left() + 36.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        egui::FontId::proportional(12.5),
        fg,
    );
    enabled && response.clicked()
}

/// 三分区下拉工具按钮：左侧手绘图标 + 中间文字 + 右侧倒三角。
/// 点击按钮（含倒三角）展开下拉菜单；菜单展开期间按钮保持高亮。
fn ribbon_icon_menu_button<R>(
    ui: &mut egui::Ui,
    id: &'static str,
    glyph: &str,
    label: &str,
    content: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::Response {
    ribbon_icon_menu_button_w(ui, id, glyph, label, ARRANGE_BTN_W, content)
}

/// 同上，但可指定按钮宽度（用于「替换形状」这类文字较长的按钮）。
fn ribbon_icon_menu_button_w<R>(
    ui: &mut egui::Ui,
    id: &'static str,
    glyph: &str,
    label: &str,
    width: f32,
    content: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::Response {
    let (response, open) = ui
        .push_id(id, |ui| {
            egui::containers::menu::MenuButton::from_button(
                egui::Button::new("")
                    .min_size(egui::vec2(width, ARRANGE_BTN_H))
                    .frame(false),
            )
            .ui(ui, content)
        })
        .inner;
    let rect = response.rect;
    let visuals = ui.visuals();
    let fill = if response.hovered() || response.clicked() || open.is_some() {
        TYPO_TILE_ACTIVE
    } else {
        TYPO_TILE_BG
    };
    let painter = ui.painter();
    painter.rect_filled(rect, 3.0, fill);
    painter.rect_stroke(
        rect,
        3.0,
        egui::Stroke::new(1.0, visuals.widgets.noninteractive.bg_stroke.color),
        egui::StrokeKind::Inside,
    );
    let fg = visuals.widgets.active.fg_stroke.color;
    let icon_rect = egui::Rect::from_center_size(
        egui::pos2(rect.left() + 9.0, rect.center().y),
        egui::vec2(14.0, 14.0),
    );
    draw_ribbon_icon(painter, icon_rect, glyph, fg);
    let caret_w = 13.0;
    let text_left = icon_rect.right() + 0.5;
    let text_right = rect.right() - caret_w;
    painter.text(
        egui::pos2((text_left + text_right) * 0.5, rect.center().y),
        egui::Align2::CENTER_CENTER,
        label,
        egui::FontId::proportional(11.0),
        fg,
    );
    // 右侧倒三角下拉箭头。
    let cx = rect.right() - 7.0;
    let cy = rect.center().y;
    painter.add(egui::Shape::convex_polygon(
        vec![
            egui::pos2(cx - 3.2, cy - 1.8),
            egui::pos2(cx + 3.2, cy - 1.8),
            egui::pos2(cx, cy + 2.3),
        ],
        fg,
        egui::Stroke::NONE,
    ));
    response
}

/// 下拉菜单顶部标题行：左侧标题文字 + 右上角图钉。
fn arrange_menu_header(ui: &mut egui::Ui, title: &str) {
    let (header_rect, _) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 26.0), egui::Sense::hover());
    let fg = ui.visuals().widgets.active.fg_stroke.color;
    let painter = ui.painter();
    painter.text(
        egui::pos2(header_rect.left() + 6.0, header_rect.center().y),
        egui::Align2::LEFT_CENTER,
        title,
        egui::FontId::proportional(13.0),
        fg,
    );
    let pin_rect = egui::Rect::from_center_size(
        egui::pos2(header_rect.right() - 12.0, header_rect.center().y),
        egui::vec2(14.0, 14.0),
    );
    draw_ribbon_icon(painter, pin_rect, "图钉", fg);
}

/// 下拉菜单里的图标按钮：手绘图标 + hover 圆角底色 + 悬停提示。
fn arrange_icon_button(ui: &mut egui::Ui, glyph: &str, tooltip: &str) -> bool {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(30.0, 26.0), egui::Sense::click());
    let visuals = ui.visuals();
    if response.hovered() {
        ui.painter()
            .rect_filled(rect, 3.0, visuals.widgets.hovered.bg_fill);
    }
    let fg = visuals.widgets.active.fg_stroke.color;
    let icon_rect = egui::Rect::from_center_size(rect.center(), egui::vec2(17.0, 17.0));
    draw_ribbon_icon(ui.painter(), icon_rect, glyph, fg);
    response.on_hover_text(tooltip).clicked()
}

/// 镜像菜单里的图标按钮。
fn mirror_icon_button(ui: &mut egui::Ui, glyph: &str) -> bool {
    arrange_icon_button(ui, glyph, glyph)
}

/// 对齐/等距菜单里的网格图标按钮：按固定列宽占位，让各列铺满菜单宽度。
fn align_icon_button(ui: &mut egui::Ui, glyph: &str, tooltip: &str, cell_w: f32) -> bool {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(cell_w, 30.0), egui::Sense::click());
    let visuals = ui.visuals();
    if response.hovered() {
        let hover_rect = egui::Rect::from_center_size(rect.center(), egui::vec2(30.0, 26.0));
        ui.painter()
            .rect_filled(hover_rect, 3.0, visuals.widgets.hovered.bg_fill);
    }
    let fg = visuals.widgets.active.fg_stroke.color;
    let icon_rect = egui::Rect::from_center_size(rect.center(), egui::vec2(18.0, 18.0));
    draw_ribbon_icon(ui.painter(), icon_rect, glyph, fg);
    response.on_hover_text(tooltip).clicked()
}

/// 等大小菜单里的图标按钮：多选时可用，单选/无选时置灰不可点。
fn equal_size_icon_button(
    ui: &mut egui::Ui,
    glyph: &str,
    tooltip: &str,
    enabled: bool,
    cell_w: f32,
) -> bool {
    let sense = if enabled {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(egui::vec2(cell_w, 30.0), sense);
    let visuals = ui.visuals();
    if enabled && response.hovered() {
        let hover_rect = egui::Rect::from_center_size(rect.center(), egui::vec2(30.0, 26.0));
        ui.painter()
            .rect_filled(hover_rect, 3.0, visuals.widgets.hovered.bg_fill);
    }
    let mut fg = visuals.widgets.active.fg_stroke.color;
    if !enabled {
        fg = fg.gamma_multiply(0.38);
    }
    let icon_rect = egui::Rect::from_center_size(rect.center(), egui::vec2(20.0, 20.0));
    draw_ribbon_icon(ui.painter(), icon_rect, glyph, fg);
    response.on_hover_text(tooltip).clicked() && enabled
}

/// 宽高之间的链环按钮：高亮表示已锁定纵横比。
fn aspect_lock_button(ui: &mut egui::Ui, locked: bool) -> bool {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(28.0, 24.0), egui::Sense::click());
    let visuals = ui.visuals();
    if locked || response.hovered() {
        let fill = if locked {
            TYPO_TILE_ACTIVE
        } else {
            visuals.widgets.hovered.bg_fill
        };
        ui.painter().rect_filled(rect, 3.0, fill);
    }
    let fg = visuals.widgets.active.fg_stroke.color;
    let icon_rect = egui::Rect::from_center_size(rect.center(), egui::vec2(17.0, 17.0));
    draw_ribbon_icon(
        ui.painter(),
        icon_rect,
        if locked {
            "保持比例"
        } else {
            "解除比例"
        },
        fg,
    );
    response
        .on_hover_text(if locked {
            "宽高比例已锁定（点击解除）"
        } else {
            "点击锁定宽高比例"
        })
        .clicked()
}

/// 间距设置行：左侧手绘间距图标 + 右侧带边框的毫米数值输入框。
fn spacing_setting_row(
    ui: &mut egui::Ui,
    glyph: &str,
    value_mm: f32,
    horizontal: bool,
    action: &mut Option<ArrangeAction>,
) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
        ui.add_space(8.0);
        let (rect, response) = ui.allocate_exact_size(egui::vec2(26.0, 28.0), egui::Sense::hover());
        let fg = ui.visuals().widgets.active.fg_stroke.color;
        let icon_rect = egui::Rect::from_center_size(rect.center(), egui::vec2(18.0, 18.0));
        draw_ribbon_icon(ui.painter(), icon_rect, glyph, fg);
        let _ = response.on_hover_text(glyph);
        ui.add_space(5.0);
        let mut value = value_mm;
        let resp = ui.add_sized(
            [96.0, 22.0],
            egui::DragValue::new(&mut value)
                .range(0.0..=999.0)
                .speed(0.5)
                .fixed_decimals(1)
                .suffix(" mm"),
        );
        if resp.changed() {
            *action = Some(ArrangeAction::Spacing(value, horizontal));
        }
    });
}

pub(crate) fn arrange_box(
    ui: &mut egui::Ui,
    lock_flags: u32,
    can_front: bool,
    can_back: bool,
    can_group: bool,
    can_ungroup: bool,
    rotation_deg: f32,
    gap_x_mm: f32,
    gap_y_mm: f32,
    size_px: egui::Vec2,
    pos_px: egui::Vec2,
    size_unit: u8,
    size_precision: u8,
    size_remember: bool,
    size_lock_aspect: bool,
    can_equal_size: bool,
) -> Option<ArrangeAction> {
    use markd_ui_architecture::{AlignMode, DistributeMode, ZOrderMove};
    let mut action = None;
    let (rect, _) =
        ui.allocate_exact_size(egui::vec2(ARRANGE_BOX_W, TYPO_BOX_H), egui::Sense::hover());
    let visuals = ui.visuals();
    let fill = visuals.widgets.inactive.bg_fill;
    let stroke_color = visuals.widgets.noninteractive.bg_stroke.color;
    let painter = ui.painter();
    painter.rect_filled(rect, 6.0, fill);
    painter.rect_stroke(
        rect,
        6.0,
        egui::Stroke::new(1.0, stroke_color),
        egui::StrokeKind::Inside,
    );
    let mut inner = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect.shrink(8.0))
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    inner.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
    inner.add_space(3.0);
    for row in 0..2 {
        inner.horizontal(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(3.0, 3.0);
            let first = row * 4;
            for item in first..first + 4 {
                match item {
                    0 => {
                        // 位置按钮：左图标（手绘层级图标）+ 中文字「位置」+ 右倒三角下拉按钮。
                        ribbon_icon_menu_button(ui, "arrange_z", "位置", "位置", |ui| {
                            ui.set_width(150.0);
                            arrange_menu_header(ui, "位置");
                            ui.separator();
                            for (glyph, label, enabled, mv) in [
                                ("置于顶层", "置于顶层", can_front, ZOrderMove::Front),
                                ("置于底层", "置于底层", can_back, ZOrderMove::Back),
                                ("上移一层", "上移一层", can_front, ZOrderMove::Forward),
                                ("下移一层", "下移一层", can_back, ZOrderMove::Backward),
                            ] {
                                if arrange_menu_item(ui, glyph, label, enabled) {
                                    action = Some(ArrangeAction::ZOrder(mv));
                                    ui.close();
                                }
                            }
                        });
                    }
                    1 => {
                        // 组合按钮：左图标 + 中文字「组合」+ 右倒三角；下拉含组合/取消组合。
                        ribbon_icon_menu_button(ui, "arrange_group", "组合", "组合", |ui| {
                            ui.set_width(140.0);
                            if arrange_menu_item(ui, "组合", "组合", can_group) {
                                action = Some(ArrangeAction::Group);
                                ui.close();
                            }
                            if arrange_menu_item(ui, "取消组合", "取消组合", can_ungroup) {
                                action = Some(ArrangeAction::Ungroup);
                                ui.close();
                            }
                        });
                    }
                    2 => {
                        // 翻转按钮：左图标 + 中文字「翻转」+ 右倒三角；下拉含左右/上下镜像。
                        ribbon_icon_menu_button(ui, "arrange_flip", "翻转", "翻转", |ui| {
                            ui.set_width(156.0);
                            arrange_menu_header(ui, "翻转");
                            ui.separator();
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing = egui::vec2(4.0, 0.0);
                                ui.add_space(4.0);
                                ui.label(egui::RichText::new("镜像:").size(12.5));
                                ui.add_space(4.0);
                                if mirror_icon_button(ui, "左右镜像") {
                                    action = Some(ArrangeAction::FlipH);
                                    ui.close();
                                }
                                if mirror_icon_button(ui, "上下镜像") {
                                    action = Some(ArrangeAction::FlipV);
                                    ui.close();
                                }
                            });
                        });
                    }
                    3 => {
                        // 旋转按钮：左图标 + 中文字「旋转」+ 右倒三角；下拉含顺/逆时针、
                        // 回正、自动调整角度四个手绘图标按钮和角度输入框。
                        ribbon_icon_menu_button(ui, "arrange_rotate", "旋转", "旋转", |ui| {
                            ui.set_width(252.0);
                            arrange_menu_header(ui, "旋转");
                            ui.separator();
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing = egui::vec2(3.0, 0.0);
                                ui.add_space(4.0);
                                ui.label(egui::RichText::new("旋转:").size(12.5));
                                ui.add_space(2.0);
                                if arrange_icon_button(ui, "顺时针旋转", "顺时针旋转 90°")
                                {
                                    action = Some(ArrangeAction::Rotate(90.0));
                                    ui.close();
                                }
                                if arrange_icon_button(ui, "逆时针旋转", "逆时针旋转 90°")
                                {
                                    action = Some(ArrangeAction::Rotate(-90.0));
                                    ui.close();
                                }
                                if arrange_icon_button(ui, "回正", "回正（0°）") {
                                    action = Some(ArrangeAction::RotateReset);
                                    ui.close();
                                }
                                if arrange_icon_button(
                                    ui,
                                    "自动调整角度",
                                    "自动调整角度（吸附到最近的 90°）",
                                ) {
                                    action = Some(ArrangeAction::RotateAuto);
                                    ui.close();
                                }
                                ui.add_space(2.0);
                                let mut angle = rotation_deg;
                                let resp = ui.add_sized(
                                    [64.0, 22.0],
                                    egui::DragValue::new(&mut angle)
                                        .range(0.0..=360.0)
                                        .speed(1.0)
                                        .suffix(" deg"),
                                );
                                if resp.changed() {
                                    action = Some(ArrangeAction::RotateTo(angle));
                                }
                            });
                        });
                    }
                    4 => {
                        // 对齐按钮：左图标 + 中文字「对齐」+ 右倒三角；下拉分三组：
                        // 对齐（6 个）、等距分布（8 个）、间距设置（2 行）。
                        ribbon_icon_menu_button(ui, "arrange_align", "对齐", "对齐", |ui| {
                            ui.set_width(168.0);
                            arrange_menu_header(ui, "对齐");
                            ui.separator();
                            ui.add_space(2.0);
                            ui.horizontal(|ui| {
                                ui.add_space(6.0);
                                ui.label(egui::RichText::new("对齐 :").size(12.5));
                            });
                            ui.add_space(1.0);
                            for row in [
                                [
                                    ("左对齐", "左对齐", AlignMode::Left),
                                    ("垂直居中", "垂直居中", AlignMode::CenterX),
                                    ("右对齐", "右对齐", AlignMode::Right),
                                ],
                                [
                                    ("上对齐", "上对齐", AlignMode::Top),
                                    ("水平居中", "水平居中", AlignMode::CenterY),
                                    ("下对齐", "下对齐", AlignMode::Bottom),
                                ],
                            ] {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
                                    ui.add_space(4.0);
                                    for (glyph, tip, mode) in row {
                                        if align_icon_button(ui, glyph, tip, 50.0) {
                                            action = Some(ArrangeAction::Align(mode));
                                            ui.close();
                                        }
                                    }
                                });
                            }
                            ui.add_space(4.0);
                            ui.separator();
                            ui.add_space(2.0);
                            ui.horizontal(|ui| {
                                ui.add_space(6.0);
                                ui.label(egui::RichText::new("等距分布 :").size(12.5));
                            });
                            ui.add_space(1.0);
                            for row in [
                                [
                                    (
                                        "等距-垂直-间隙",
                                        "垂直等间距（间隙相等）",
                                        DistributeMode::Gap,
                                        false,
                                    ),
                                    (
                                        "等距-垂直-上边",
                                        "垂直按上边沿等距",
                                        DistributeMode::Start,
                                        false,
                                    ),
                                    (
                                        "等距-垂直-中心",
                                        "垂直按中心等距",
                                        DistributeMode::Center,
                                        false,
                                    ),
                                    (
                                        "等距-垂直-下边",
                                        "垂直按下边沿等距",
                                        DistributeMode::End,
                                        false,
                                    ),
                                ],
                                [
                                    (
                                        "等距-水平-间隙",
                                        "水平等间距（间隙相等）",
                                        DistributeMode::Gap,
                                        true,
                                    ),
                                    (
                                        "等距-水平-左边",
                                        "水平按左边沿等距",
                                        DistributeMode::Start,
                                        true,
                                    ),
                                    (
                                        "等距-水平-中心",
                                        "水平按中心等距",
                                        DistributeMode::Center,
                                        true,
                                    ),
                                    (
                                        "等距-水平-右边",
                                        "水平按右边沿等距",
                                        DistributeMode::End,
                                        true,
                                    ),
                                ],
                            ] {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
                                    ui.add_space(4.0);
                                    for (glyph, tip, mode, horizontal) in row {
                                        if align_icon_button(ui, glyph, tip, 38.0) {
                                            action =
                                                Some(ArrangeAction::Distribute(mode, horizontal));
                                            ui.close();
                                        }
                                    }
                                });
                            }
                            ui.add_space(4.0);
                            ui.separator();
                            ui.add_space(2.0);
                            ui.horizontal(|ui| {
                                ui.add_space(6.0);
                                ui.label(egui::RichText::new("间距设置 :").size(12.5));
                            });
                            ui.add_space(1.0);
                            spacing_setting_row(ui, "垂直间距", gap_y_mm, false, &mut action);
                            spacing_setting_row(ui, "水平间距", gap_x_mm, true, &mut action);
                        });
                    }
                    5 => {
                        // 大小按钮：左图标 + 中文字「大小」+ 右倒三角；下拉可精确控制
                        // 宽/高（支持锁定纵横比）、X/Y 位置、等大小，以及视图单位/精确度。
                        ribbon_icon_menu_button(ui, "arrange_size", "大小", "大小", |ui| {
                            ui.set_width(280.0);
                            arrange_menu_header(ui, "大小");
                            ui.separator();
                            ui.add_space(2.0);
                            ui.horizontal(|ui| {
                                ui.add_space(6.0);
                                ui.label(egui::RichText::new("大小 :").size(12.5));
                            });
                            ui.add_space(2.0);
                            let suffix = arch_unit_suffix(size_unit);
                            let decimals = size_precision as usize;
                            let speed = match size_unit {
                                0 => 0.5,
                                1 => 0.05,
                                _ => 1.0,
                            };
                            let mut w_val = arch_px_to_unit(size_px.x, size_unit);
                            let mut h_val = arch_px_to_unit(size_px.y, size_unit);
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing = egui::vec2(4.0, 0.0);
                                ui.add_space(6.0);
                                ui.label("W:");
                                let w_resp = ui.add_sized(
                                    [94.0, 22.0],
                                    egui::DragValue::new(&mut w_val)
                                        .range(0.0..=100_000.0)
                                        .speed(speed)
                                        .fixed_decimals(decimals)
                                        .suffix(suffix),
                                );
                                if w_resp.changed() {
                                    action = Some(ArrangeAction::Size(
                                        arch_unit_to_px(w_val, size_unit),
                                        true,
                                        size_lock_aspect,
                                    ));
                                }
                                if aspect_lock_button(ui, size_lock_aspect) {
                                    action = Some(ArrangeAction::ToggleSizeAspect);
                                }
                                ui.label("H:");
                                let h_resp = ui.add_sized(
                                    [94.0, 22.0],
                                    egui::DragValue::new(&mut h_val)
                                        .range(0.0..=100_000.0)
                                        .speed(speed)
                                        .fixed_decimals(decimals)
                                        .suffix(suffix),
                                );
                                if h_resp.changed() {
                                    action = Some(ArrangeAction::Size(
                                        arch_unit_to_px(h_val, size_unit),
                                        false,
                                        size_lock_aspect,
                                    ));
                                }
                            });
                            ui.add_space(5.0);
                            ui.horizontal(|ui| {
                                ui.add_space(6.0);
                                ui.label(egui::RichText::new("X/Y 位置 :").size(12.5));
                            });
                            ui.add_space(2.0);
                            let mut x_val = arch_px_to_unit(pos_px.x, size_unit);
                            let mut y_val = arch_px_to_unit(pos_px.y, size_unit);
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing = egui::vec2(4.0, 0.0);
                                ui.add_space(6.0);
                                ui.label("X:");
                                let x_resp = ui.add_sized(
                                    [94.0, 22.0],
                                    egui::DragValue::new(&mut x_val)
                                        .range(-100_000.0..=100_000.0)
                                        .speed(speed)
                                        .fixed_decimals(decimals)
                                        .suffix(suffix),
                                );
                                if x_resp.changed() {
                                    action = Some(ArrangeAction::Position(
                                        arch_unit_to_px(x_val, size_unit),
                                        true,
                                    ));
                                }
                                ui.add_space(32.0);
                                ui.label("Y:");
                                let y_resp = ui.add_sized(
                                    [94.0, 22.0],
                                    egui::DragValue::new(&mut y_val)
                                        .range(-100_000.0..=100_000.0)
                                        .speed(speed)
                                        .fixed_decimals(decimals)
                                        .suffix(suffix),
                                );
                                if y_resp.changed() {
                                    action = Some(ArrangeAction::Position(
                                        arch_unit_to_px(y_val, size_unit),
                                        false,
                                    ));
                                }
                            });
                            ui.add_space(5.0);
                            ui.separator();
                            ui.add_space(2.0);
                            ui.horizontal(|ui| {
                                ui.add_space(6.0);
                                ui.label(egui::RichText::new("等大小 :").size(12.5));
                            });
                            ui.add_space(1.0);
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
                                ui.add_space(6.0);
                                for (glyph, tip, mode) in [
                                    ("等宽", "等宽", 0u8),
                                    ("等高", "等高", 1),
                                    ("等角度", "等角度（与主选中节点角度一致）", 3),
                                    ("等尺寸", "等尺寸", 2),
                                ] {
                                    if equal_size_icon_button(ui, glyph, tip, can_equal_size, 66.0)
                                    {
                                        action = Some(ArrangeAction::EqualSize(mode));
                                        ui.close();
                                    }
                                }
                            });
                            ui.add_space(4.0);
                            ui.separator();
                            ui.add_space(2.0);
                            ui.horizontal(|ui| {
                                ui.add_space(6.0);
                                ui.label(egui::RichText::new("视图").size(12.5));
                            });
                            ui.add_space(2.0);
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing = egui::vec2(4.0, 0.0);
                                ui.add_space(6.0);
                                ui.label("单位 :");
                                let unit_label = ["毫米", "厘米", "像素"]
                                    .get(size_unit as usize)
                                    .copied()
                                    .unwrap_or("毫米");
                                egui::ComboBox::from_id_salt("arch_size_unit_combo")
                                    .selected_text(unit_label)
                                    .width(78.0)
                                    .show_ui(ui, |ui| {
                                        for (i, label) in
                                            ["毫米", "厘米", "像素"].iter().enumerate()
                                        {
                                            if ui
                                                .selectable_label(size_unit == i as u8, *label)
                                                .clicked()
                                            {
                                                action =
                                                    Some(ArrangeAction::SetSizeViewUnit(i as u8));
                                                ui.close();
                                            }
                                        }
                                    });
                                ui.add_space(2.0);
                                ui.label("精确度 :");
                                let prec_label = ["0", "0.0", "0.00"]
                                    .get(size_precision as usize)
                                    .copied()
                                    .unwrap_or("0.0");
                                egui::ComboBox::from_id_salt("arch_size_precision_combo")
                                    .selected_text(prec_label)
                                    .width(72.0)
                                    .show_ui(ui, |ui| {
                                        for (i, label) in ["0", "0.0", "0.00"].iter().enumerate() {
                                            if ui
                                                .selectable_label(size_precision == i as u8, *label)
                                                .clicked()
                                            {
                                                action = Some(ArrangeAction::SetSizeViewPrecision(
                                                    i as u8,
                                                ));
                                                ui.close();
                                            }
                                        }
                                    });
                            });
                            ui.add_space(6.0);
                            ui.horizontal(|ui| {
                                ui.add_space(8.0);
                                let mut remember = size_remember;
                                if ui.checkbox(&mut remember, "记住我的选择").changed() {
                                    action = Some(ArrangeAction::SetSizeRemember(remember));
                                }
                            });
                            ui.add_space(2.0);
                        });
                    }
                    6 => {
                        ribbon_icon_menu_button(ui, "arrange_lock", "锁定", "锁定", |ui| {
                            ui.set_width(190.0);
                            ui.spacing_mut().item_spacing.y = 4.0;
                            ui.add_space(2.0);
                            ui.horizontal(|ui| {
                                ui.add_space(8.0);
                                ui.label(egui::RichText::new("一键锁定").size(12.5).strong());
                            });
                            ui.horizontal(|ui| {
                                ui.add_space(8.0);
                                lock_check(ui, "一键锁定", lock_flags, LOCK_ALL, &mut action);
                            });
                            ui.add_space(2.0);
                            ui.separator();
                            ui.add_space(2.0);
                            ui.horizontal(|ui| {
                                ui.add_space(8.0);
                                ui.label(egui::RichText::new("大小").size(12.5).strong());
                            });
                            ui.horizontal(|ui| {
                                ui.add_space(8.0);
                                lock_check(ui, "锁定高度", lock_flags, LOCK_HEIGHT, &mut action);
                            });
                            ui.horizontal(|ui| {
                                ui.add_space(8.0);
                                lock_check(ui, "锁定宽度", lock_flags, LOCK_WIDTH, &mut action);
                            });
                            ui.horizontal(|ui| {
                                ui.add_space(8.0);
                                lock_check(ui, "锁定纵横比", lock_flags, LOCK_ASPECT, &mut action);
                            });
                            ui.add_space(2.0);
                            ui.separator();
                            ui.add_space(2.0);
                            ui.horizontal(|ui| {
                                ui.add_space(8.0);
                                ui.label(egui::RichText::new("位置").size(12.5).strong());
                            });
                            ui.horizontal(|ui| {
                                ui.add_space(8.0);
                                lock_check(ui, "锁定水平位置", lock_flags, LOCK_X, &mut action);
                            });
                            ui.horizontal(|ui| {
                                ui.add_space(8.0);
                                lock_check(ui, "锁定垂直位置", lock_flags, LOCK_Y, &mut action);
                            });
                            ui.horizontal(|ui| {
                                ui.add_space(8.0);
                                lock_check(ui, "锁定旋转", lock_flags, LOCK_ROTATION, &mut action);
                            });
                            ui.horizontal(|ui| {
                                ui.add_space(8.0);
                                lock_check(ui, "锁定起点", lock_flags, LOCK_START, &mut action);
                            });
                            ui.horizontal(|ui| {
                                ui.add_space(8.0);
                                lock_check(ui, "锁定终点", lock_flags, LOCK_END, &mut action);
                            });
                            ui.add_space(2.0);
                        });
                    }
                    _ => {
                        ribbon_icon_menu_button(
                            ui,
                            "arrange_shape",
                            "替换形状",
                            "替换",
                            |ui| {
                                use markd_ui_architecture::{NodeShape, ShapeGlyph};
                                ui.set_width(196.0);
                                ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
                                // 4 列 × 6 行基本图形，图标全部手绘（draw_basic_shape_icon）。
                                // (图标, 提示, shape, glyph, 圆角半径, 是否调整为正圆/正方)
                                let choices: [(
                                    &str,
                                    &str,
                                    NodeShape,
                                    Option<ShapeGlyph>,
                                    Option<f32>,
                                    bool,
                                ); 24] = [
                                    ("正方形", "正方形", NodeShape::Rect, None, None, true),
                                    ("矩形", "矩形", NodeShape::Rect, None, None, false),
                                    ("圆形", "圆形", NodeShape::Ellipse, None, None, true),
                                    ("椭圆", "椭圆", NodeShape::Ellipse, None, None, false),
                                    (
                                        "圆角正方形",
                                        "圆角正方形",
                                        NodeShape::Rounded,
                                        None,
                                        Some(20.0),
                                        true,
                                    ),
                                    (
                                        "圆角矩形",
                                        "圆角矩形",
                                        NodeShape::Rounded,
                                        None,
                                        Some(14.0),
                                        false,
                                    ),
                                    (
                                        "小圆角矩形",
                                        "小圆角矩形",
                                        NodeShape::Rounded,
                                        None,
                                        Some(7.0),
                                        false,
                                    ),
                                    (
                                        "单角圆角矩形",
                                        "单角圆角矩形",
                                        NodeShape::Rounded,
                                        None,
                                        Some(12.0),
                                        false,
                                    ),
                                    (
                                        "顶部圆角矩形",
                                        "顶部圆角矩形",
                                        NodeShape::Rounded,
                                        None,
                                        Some(14.0),
                                        false,
                                    ),
                                    (
                                        "对角圆角矩形",
                                        "对角圆角矩形",
                                        NodeShape::Rounded,
                                        None,
                                        Some(10.0),
                                        false,
                                    ),
                                    (
                                        "双线矩形",
                                        "双线矩形",
                                        NodeShape::Rect,
                                        Some(ShapeGlyph::DoubleRect { round: 0 }),
                                        None,
                                        false,
                                    ),
                                    ("三角形", "三角形", NodeShape::Triangle, None, None, false),
                                    (
                                        "锐角三角形",
                                        "三角形",
                                        NodeShape::Triangle,
                                        None,
                                        None,
                                        false,
                                    ),
                                    (
                                        "等腰三角形",
                                        "三角形",
                                        NodeShape::Triangle,
                                        None,
                                        None,
                                        false,
                                    ),
                                    ("八边形", "八边形", NodeShape::Octagon, None, None, false),
                                    ("五边形", "五边形", NodeShape::Pentagon, None, None, false),
                                    ("菱形", "菱形", NodeShape::Diamond, None, None, false),
                                    ("椭圆形", "椭圆", NodeShape::Ellipse, None, None, false),
                                    (
                                        "圆环",
                                        "圆环",
                                        NodeShape::Ellipse,
                                        Some(ShapeGlyph::Ellipse {
                                            ring: true,
                                            heavy: true,
                                        }),
                                        None,
                                        false,
                                    ),
                                    (
                                        "同心圆",
                                        "同心圆",
                                        NodeShape::Ellipse,
                                        Some(ShapeGlyph::Ellipse {
                                            ring: true,
                                            heavy: false,
                                        }),
                                        None,
                                        false,
                                    ),
                                    (
                                        "平行四边形",
                                        "平行四边形",
                                        NodeShape::Rect,
                                        Some(ShapeGlyph::Polygon {
                                            sides: 4,
                                            rot: 0,
                                            skew: 1,
                                        }),
                                        None,
                                        false,
                                    ),
                                    (
                                        "梯形",
                                        "梯形",
                                        NodeShape::Rect,
                                        Some(ShapeGlyph::Polygon {
                                            sides: 4,
                                            rot: 0,
                                            skew: 2,
                                        }),
                                        None,
                                        false,
                                    ),
                                    (
                                        "圆角三角形",
                                        "圆角三角形",
                                        NodeShape::Triangle,
                                        None,
                                        None,
                                        false,
                                    ),
                                    (
                                        "直角三角形",
                                        "直角三角形",
                                        NodeShape::RightTriangle,
                                        None,
                                        None,
                                        false,
                                    ),
                                ];
                                for chunk in choices.chunks(4) {
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
                                        for (icon, tip, shape, glyph, radius, square) in chunk {
                                            let (cell, response) = ui.allocate_exact_size(
                                                egui::vec2(42.0, 42.0),
                                                egui::Sense::click(),
                                            );
                                            let visuals = ui.visuals();
                                            if response.hovered() || response.clicked() {
                                                ui.painter().rect_filled(
                                                    cell,
                                                    4.0,
                                                    visuals.widgets.hovered.bg_fill,
                                                );
                                            }
                                            let fg = visuals.widgets.active.fg_stroke.color;
                                            let icon_rect = egui::Rect::from_center_size(
                                                cell.center(),
                                                egui::vec2(28.0, 28.0),
                                            );
                                            draw_basic_shape_icon(
                                                ui.painter(),
                                                icon_rect,
                                                icon,
                                                fg,
                                            );
                                            if response.on_hover_text(*tip).clicked() {
                                                action = Some(ArrangeAction::ReplaceShape {
                                                    shape: *shape,
                                                    glyph: *glyph,
                                                    corner_radius: *radius,
                                                    square: *square,
                                                });
                                                ui.close();
                                            }
                                        }
                                    });
                                }
                            },
                        );
                    }
                }
            }
        });
    }
    action
}

/// 撤销/重做/复制/粘贴/格式刷/剪切/删除快捷盒子：两排（4 + 3）。
/// 底部状态栏的视图导航按钮：外框 + 内框，和参考图的嵌套方框一致。
pub(crate) fn view_nav_button(ui: &mut egui::Ui, open: bool) -> bool {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(20.0, 20.0), egui::Sense::click());
    let color = if response.hovered() || open {
        ui.visuals().widgets.active.fg_stroke.color
    } else {
        ui.visuals().widgets.inactive.fg_stroke.color
    };
    let stroke = egui::Stroke::new(1.4, color);
    let painter = ui.painter();
    painter.rect_stroke(rect.shrink(1.0), 2.0, stroke, egui::StrokeKind::Inside);
    painter.rect_stroke(rect.shrink(6.0), 1.0, stroke, egui::StrokeKind::Inside);
    response
        .on_hover_text(if open {
            "关闭视图导航"
        } else {
            "打开视图导航"
        })
        .clicked()
}

#[allow(dead_code)]
/// 撤销/重做/复制/粘贴 + 格式刷/剪切/删除/空白页的 2×4 宫格，只显示图标；图标直接用架构图 SVG 资源。
pub(crate) fn history_actions_box(
    ui: &mut egui::Ui,
    cache: &mut markd_ui_icons::icons::IconCache,
) -> Option<QuickAction> {
    let (rect, _) =
        ui.allocate_exact_size(egui::vec2(QUICK_BOX_W, TYPO_BOX_H), egui::Sense::hover());
    let visuals = ui.visuals();
    let painter = ui.painter();
    painter.rect_filled(rect, 5.0, visuals.widgets.inactive.bg_fill);
    painter.rect_stroke(
        rect,
        5.0,
        egui::Stroke::new(1.0, visuals.widgets.noninteractive.bg_stroke.color),
        egui::StrokeKind::Inside,
    );
    let items = [
        (QuickAction::Undo, "undo", Some("arch:arrow-go-back-line")),
        (
            QuickAction::Redo,
            "redo",
            Some("arch:arrow-go-forward-line"),
        ),
        (QuickAction::Copy, "copy", Some("arch:file-copy-line")),
        (QuickAction::Paste, "paste", Some("arch:clipboard-line")),
        (
            QuickAction::FormatPainter,
            "format",
            Some("arch:brush-2-line"),
        ),
        (QuickAction::Cut, "cut", Some("arch:scissors-2-line")),
        (
            QuickAction::Delete,
            "delete",
            Some("arch:delete-bin-4-line"),
        ),
        (
            QuickAction::BlankPage,
            "blank-page",
            Some("arch:file-3-line"),
        ),
    ];
    let mut action = None;
    let fg = visuals.widgets.active.fg_stroke.color;
    let step = QUICK_BOX_ITEM + QUICK_BOX_GAP;
    let row_y = |row: usize| rect.top() + 14.0 + row as f32 * (QUICK_BOX_ITEM + 4.0);
    for (i, (kind, glyph, svg_key)) in items.iter().enumerate() {
        let row = i / 4;
        let col = i % 4;
        let start_x = rect.left() + 10.0;
        let cell = egui::Rect::from_min_size(
            egui::pos2(start_x + col as f32 * step, row_y(row)),
            egui::vec2(QUICK_BOX_ITEM, QUICK_BOX_ITEM),
        );
        let response = ui.interact(cell, ui.scope_id().with(*glyph), egui::Sense::click());
        let bg = if response.hovered() || response.clicked() {
            visuals.widgets.hovered.bg_fill
        } else {
            egui::Color32::TRANSPARENT
        };
        painter.rect_filled(cell, 4.0, bg);
        painter.rect_stroke(
            cell,
            4.0,
            egui::Stroke::new(1.0, visuals.widgets.noninteractive.bg_stroke.color),
            egui::StrokeKind::Inside,
        );
        if response.clicked() {
            action = Some(*kind);
        }
        if let Some(key) = svg_key {
            cache.paint_ui(ui, cell, key, QUICK_BOX_ITEM * 0.7, fg);
        } else {
            let icon_rect = egui::Rect::from_center_size(
                cell.center(),
                egui::vec2(QUICK_BOX_ITEM * 0.6, QUICK_BOX_ITEM * 0.6),
            );
            draw_ribbon_icon(&painter, icon_rect, glyph, fg);
        }
        let _ = response.on_hover_text(kind.label());
    }
    action
}

pub(crate) fn paint_ribbon_box(
    ui: &mut egui::Ui,
    rect: egui::Rect,
    glyph: &str,
    label: &str,
    enabled: bool,
    hovered: bool,
    active: bool,
) {
    let visuals = ui.visuals();
    let mut fg = visuals.widgets.active.fg_stroke.color;
    if !enabled {
        fg = fg.gamma_multiply(0.45);
    }
    let fill = if active {
        visuals.selection.bg_fill.gamma_multiply(0.18)
    } else if hovered && enabled {
        visuals.widgets.hovered.bg_fill
    } else {
        visuals.widgets.inactive.bg_fill
    };
    let stroke = egui::Stroke::new(
        1.0,
        if active {
            visuals.selection.bg_fill.gamma_multiply(0.75)
        } else if enabled {
            visuals.widgets.noninteractive.bg_stroke.color
        } else {
            fg.gamma_multiply(0.5)
        },
    );
    let painter = ui.painter();
    painter.rect_filled(rect, 5.0, fill);
    painter.rect_stroke(rect, 5.0, stroke, egui::StrokeKind::Inside);
    let icon_rect = egui::Rect::from_center_size(
        rect.center_top() + egui::vec2(0.0, RIBBON_ICON_H * 0.5),
        egui::vec2(24.0, 24.0),
    );
    draw_ribbon_icon(&painter, icon_rect, glyph, fg);
    let bottom = rect.center_bottom() - egui::vec2(0.0, RIBBON_TEXT_H * 0.5);
    painter.text(
        egui::pos2(rect.left() + 8.0, bottom.y),
        egui::Align2::LEFT_CENTER,
        label,
        egui::FontId::proportional(10.0),
        fg,
    );
}

pub(crate) fn ribbon_button(ui: &mut egui::Ui, glyph: &str, label: &str, enabled: bool) -> bool {
    let (rect, response) =
        ui.allocate_exact_size(egui::vec2(RIBBON_BOX_W, RIBBON_BOX_H), egui::Sense::click());
    paint_ribbon_box(ui, rect, glyph, label, enabled, response.hovered(), false);
    enabled && response.clicked()
}

/// 带持久激活态的 Ribbon 开关按钮（显示网格 / 显示跨线 / 显示打印分隔线等）。
pub(crate) fn ribbon_toggle_button(
    ui: &mut egui::Ui,
    glyph: &str,
    label: &str,
    enabled: bool,
    active: bool,
) -> bool {
    let (rect, response) =
        ui.allocate_exact_size(egui::vec2(RIBBON_BOX_W, RIBBON_BOX_H), egui::Sense::click());
    paint_ribbon_box(ui, rect, glyph, label, enabled, response.hovered(), active);
    enabled && response.clicked()
}

/// 下拉版 Ribbon 盒子：上半手绘图标 + 下半文字 + 右下小三角，返回下拉内容的返回值。
pub(crate) fn menu_ribbon_button<R>(
    ui: &mut egui::Ui,
    id_salt: &str,
    glyph: &str,
    label: &str,
    size: egui::Vec2,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> Option<R> {
    let (response, inner) = ui
        .push_id(id_salt, |ui| {
            egui::containers::menu::MenuButton::from_button(
                egui::Button::new("").min_size(size).frame(false),
            )
            .config(
                egui::containers::menu::MenuConfig::new()
                    .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside),
            )
            .ui(ui, add_contents)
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
    draw_ribbon_icon(&painter, icon_rect, glyph, fg);
    let bottom = rect.center_bottom() - egui::vec2(0.0, RIBBON_TEXT_H * 0.5);
    painter.text(
        egui::pos2(rect.left() + 8.0, bottom.y),
        egui::Align2::LEFT_CENTER,
        label,
        egui::FontId::proportional(10.0),
        fg,
    );
    let caret_c = egui::pos2(rect.right() - 9.0, bottom.y);
    painter.add(egui::Shape::convex_polygon(
        vec![
            caret_c + egui::vec2(-3.0, -1.5),
            caret_c + egui::vec2(3.0, -1.5),
            caret_c + egui::vec2(0.0, 1.8),
        ],
        fg,
        egui::Stroke::NONE,
    ));
    inner.map(|r| r.inner)
}

/// 组合盒子里的小按钮：保持 Ribbon 视觉，但按容器可用空间缩放图标与文字。
pub(crate) fn ribbon_button_sized(
    ui: &mut egui::Ui,
    glyph: &str,
    label: &str,
    size: egui::Vec2,
    enabled: bool,
) -> bool {
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    let visuals = ui.visuals();
    let mut fg = visuals.widgets.active.fg_stroke.color;
    if !enabled {
        fg = fg.gamma_multiply(0.45);
    }
    let fill = if response.hovered() && enabled {
        visuals.widgets.hovered.bg_fill
    } else {
        visuals.widgets.inactive.bg_fill
    };
    let stroke = egui::Stroke::new(
        1.0,
        if enabled {
            visuals.widgets.noninteractive.bg_stroke.color
        } else {
            fg.gamma_multiply(0.5)
        },
    );
    let painter = ui.painter();
    painter.rect_filled(rect, 5.0, fill);
    painter.rect_stroke(rect, 5.0, stroke, egui::StrokeKind::Inside);
    let icon_rect = egui::Rect::from_center_size(
        rect.center_top() + egui::vec2(0.0, INSERT_ICON_SIZE * 0.5 + 3.0),
        egui::vec2(INSERT_ICON_SIZE, INSERT_ICON_SIZE),
    );
    draw_ribbon_icon(&painter, icon_rect, glyph, fg);
    painter.text(
        egui::pos2(rect.center().x, rect.bottom() - 12.0),
        egui::Align2::CENTER_CENTER,
        label,
        egui::FontId::proportional(INSERT_FONT_SIZE),
        fg,
    );
    enabled && response.clicked()
}

/// 使用编译期嵌入 SVG 的插入页按钮：上半图标、下半文字。
#[allow(clippy::too_many_arguments)]
pub(crate) fn svg_ribbon_button_sized(
    ui: &mut egui::Ui,
    cache: &mut markd_ui_icons::icons::IconCache,
    icon_key: &str,
    label: &str,
    size: egui::Vec2,
    enabled: bool,
    font_size: f32,
) -> bool {
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    let visuals = ui.visuals();
    let mut fg = visuals.widgets.active.fg_stroke.color;
    if !enabled {
        fg = fg.gamma_multiply(0.45);
    }
    let fill = if response.hovered() && enabled {
        visuals.widgets.hovered.bg_fill
    } else {
        visuals.widgets.inactive.bg_fill
    };
    let stroke = egui::Stroke::new(
        1.0,
        if enabled {
            visuals.widgets.noninteractive.bg_stroke.color
        } else {
            fg.gamma_multiply(0.5)
        },
    );
    let painter = ui.painter();
    painter.rect_filled(rect, 5.0, fill);
    painter.rect_stroke(rect, 5.0, stroke, egui::StrokeKind::Inside);
    let icon_rect = egui::Rect::from_center_size(
        rect.center_top() + egui::vec2(0.0, INSERT_ICON_SIZE * 0.5 + 3.0),
        egui::vec2(INSERT_ICON_SIZE, INSERT_ICON_SIZE),
    );
    cache.paint_ui(ui, icon_rect, icon_key, INSERT_ICON_SIZE, fg);
    painter.text(
        egui::pos2(rect.center().x, rect.bottom() - 12.0),
        egui::Align2::CENTER_CENTER,
        label,
        egui::FontId::proportional(font_size),
        fg,
    );
    enabled && response.clicked()
}

/// 图表下拉菜单里的两个选项：基础图示图表与金融级常用图表模板。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ChartChoice {
    Diagram,
    Financial,
}

/// 菜单行左侧的小图标：图示图表是蓝底白柱状图，金融图表是深色底红绿 K 线。
fn paint_chart_menu_icon(
    painter: &egui::Painter,
    rect: egui::Rect,
    kind: ChartChoice,
    bg: egui::Color32,
) {
    match kind {
        ChartChoice::Diagram => {
            painter.rect_filled(rect, 5.0, egui::Color32::from_rgb(0x3B, 0x9C, 0xF5));
            let w = rect.width();
            let white = egui::Color32::WHITE;
            let bar_w = (w * 0.10).max(1.6);
            let base_y = rect.bottom() - w * 0.24;
            for (i, h) in [0.24f32, 0.46, 0.34].into_iter().enumerate() {
                let x = rect.left() + w * (0.28 + i as f32 * 0.20);
                painter.rect_filled(
                    egui::Rect::from_min_max(
                        egui::pos2(x - bar_w * 0.5, base_y - w * h),
                        egui::pos2(x + bar_w * 0.5, base_y),
                    ),
                    1.0,
                    white,
                );
            }
            painter.line_segment(
                [
                    egui::pos2(rect.left() + w * 0.20, base_y + 1.0),
                    egui::pos2(rect.right() - w * 0.18, base_y + 1.0),
                ],
                egui::Stroke::new(1.4, white),
            );
        }
        ChartChoice::Financial => {
            // 金融级常用图表：深色圆角底 + 红绿蜡烛线（K 线）。
            let _ = bg;
            let w = rect.width();
            painter.rect_filled(rect, 5.0, egui::Color32::from_rgb(0x1E, 0x29, 0x3B));
            let red = egui::Color32::from_rgb(0xF0, 0x4A, 0x4A);
            let green = egui::Color32::from_rgb(0x2E, 0xA6, 0x6A);
            let base_y = rect.bottom() - w * 0.18;
            let body_w = (w * 0.16).max(2.0);
            // (中心 x 比例, 实体上沿, 实体下沿, 最高, 最低, 颜色)
            let candles = [
                (0.28, 0.48, 0.72, 0.38, 0.80, green),
                (0.50, 0.26, 0.52, 0.18, 0.62, red),
                (0.72, 0.38, 0.64, 0.28, 0.74, green),
            ];
            for (xr, top, bot, high, low, color) in candles {
                let cx = rect.left() + w * xr;
                let y_top = rect.top() + w * top;
                let y_bot = rect.top() + w * bot;
                let y_high = rect.top() + w * high;
                let y_low = rect.top() + w * low;
                let _ = base_y;
                painter.line_segment(
                    [egui::pos2(cx, y_high), egui::pos2(cx, y_low)],
                    egui::Stroke::new((w * 0.045).max(1.0), color),
                );
                painter.rect_filled(
                    egui::Rect::from_min_max(
                        egui::pos2(cx - body_w * 0.5, y_top),
                        egui::pos2(cx + body_w * 0.5, y_bot),
                    ),
                    1.0,
                    color,
                );
            }
        }
    }
}

/// 插入页「图表」下拉按钮：上半为编译期嵌入的 line-chart-line.svg 图标、
/// 下半为文字「图表」；点击展开「图示图表 / 金融图表」两个选项。
pub(crate) fn chart_dropdown_button(
    ui: &mut egui::Ui,
    cache: &mut markd_ui_icons::icons::IconCache,
    size: egui::Vec2,
) -> Option<ChartChoice> {
    let mut choice = None;
    let (response, _) = ui
        .push_id("arch_insert_chart_dropdown", |ui| {
            egui::containers::menu::MenuButton::from_button(
                egui::Button::new("").min_size(size).frame(false),
            )
            .ui(ui, |ui| {
                ui.set_width(176.0);
                ui.spacing_mut().item_spacing = egui::vec2(0.0, 2.0);
                for (item, label) in [
                    (ChartChoice::Diagram, "图示图表"),
                    (ChartChoice::Financial, "金融图表"),
                ] {
                    let (cell, resp) =
                        ui.allocate_exact_size(egui::vec2(176.0, 34.0), egui::Sense::click());
                    let visuals = ui.visuals().clone();
                    let painter = ui.painter();
                    if resp.hovered() {
                        painter.rect_filled(cell, 4.0, visuals.widgets.hovered.bg_fill);
                    }
                    let icon_rect = egui::Rect::from_center_size(
                        egui::pos2(cell.left() + 16.0, cell.center().y),
                        egui::vec2(22.0, 22.0),
                    );
                    paint_chart_menu_icon(painter, icon_rect, item, visuals.window_fill);
                    painter.text(
                        egui::pos2(cell.left() + 34.0, cell.center().y),
                        egui::Align2::LEFT_CENTER,
                        label,
                        egui::FontId::proportional(13.0),
                        visuals.widgets.active.fg_stroke.color,
                    );
                    if resp.clicked() {
                        choice = Some(item);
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
        rect.center_top() + egui::vec2(0.0, INSERT_ICON_SIZE * 0.5 + 3.0),
        egui::vec2(INSERT_ICON_SIZE, INSERT_ICON_SIZE),
    );
    cache.paint_ui(ui, icon_rect, "arch:line-chart-line", INSERT_ICON_SIZE, fg);
    painter.text(
        egui::pos2(rect.center().x, rect.bottom() - 12.0),
        egui::Align2::CENTER_CENTER,
        "图表",
        egui::FontId::proportional(INSERT_FONT_SIZE),
        fg,
    );
    // 右下角小三角提示这是下拉按钮。
    let caret_c = egui::pos2(rect.right() - 7.0, rect.bottom() - 9.0);
    painter.add(egui::Shape::convex_polygon(
        vec![
            caret_c + egui::vec2(-3.0, -1.6),
            caret_c + egui::vec2(3.0, -1.6),
            caret_c + egui::vec2(0.0, 1.8),
        ],
        fg,
        egui::Stroke::NONE,
    ));
    choice
}
