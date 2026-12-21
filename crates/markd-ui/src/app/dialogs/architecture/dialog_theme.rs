use super::*;
use markd_ui_architecture::{ArchTheme, ArchitectureStyle, NodeId, arch_theme_by_id, arch_themes};

/// 主题选择结果：Default 恢复跟随应用主题，Theme 应用指定内置主题。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ThemePick {
    Default,
    Theme(&'static ArchTheme),
}

const THEME_ACCENT: egui::Color32 = egui::Color32::from_rgb(0, 120, 255);
const THEME_CATEGORIES: [&str; 5] = ["全部", "商务风", "工程风", "时尚风", "简约风"];

/// 缩略预览需要的颜色集合。
#[derive(Clone, Copy)]
struct MiniPalette {
    background: egui::Color32,
    fills: [egui::Color32; 4],
    strokes: [egui::Color32; 4],
    line: egui::Color32,
    dark: bool,
}

impl MiniPalette {
    fn from_theme(t: &ArchTheme) -> Self {
        Self {
            background: t.background,
            fills: t.shape_fill,
            strokes: t.shape_stroke,
            line: t.line,
            dark: t.dark,
        }
    }

    fn from_style(s: &ArchitectureStyle) -> Self {
        let sum = s.background.r() as u32 + s.background.g() as u32 + s.background.b() as u32;
        let is_dark = sum < 380;
        Self {
            background: s.background,
            fills: s.shape_fill,
            strokes: s.shape_stroke,
            line: s.line,
            dark: is_dark,
        }
    }
}

/// 画一张主题缩略图：两个圆角卡片（上） + 圆形与菱形（下） + 连线 + 右侧四色点。
fn paint_theme_preview(
    painter: &egui::Painter,
    rect: egui::Rect,
    palette: &MiniPalette,
    show_card_bg: bool,
    border: egui::Stroke,
) {
    let x = rect.left();
    let y = rect.top();
    let w = rect.width();
    let s = w / 86.0;
    if show_card_bg || palette.dark {
        painter.rect_filled(rect, 5.0, palette.background);
    }
    painter.rect_stroke(rect, 5.0, border, egui::StrokeKind::Inside);
    let line = egui::Stroke::new((1.0 * s).max(1.0), palette.line);
    let box_stroke = egui::Stroke::new((1.2 * s).max(1.0), palette.strokes[0]);
    let p = |dx: f32, dy: f32| egui::pos2(x + dx * s, y + dy * s);

    // 连线（先画，避免压在形状上）。
    let top_left_box = egui::Rect::from_min_size(p(9.0, 11.0), egui::vec2(18.0, 10.0) * s);
    let top_right_box = egui::Rect::from_min_size(p(34.0, 11.0), egui::vec2(18.0, 10.0) * s);
    let circle_c = p(18.0, 36.0);
    let diamond_c = p(43.0, 38.0);
    painter.line_segment(
        [top_left_box.right_center(), top_right_box.left_center()],
        line,
    );
    // 上左卡片 → 下圆：垂直虚线效果用两段短线。
    painter.line_segment(
        [
            egui::pos2(top_left_box.center().x, top_left_box.bottom()),
            egui::pos2(circle_c.x, circle_c.y - 6.5 * s),
        ],
        line,
    );
    painter.line_segment(
        [
            egui::pos2(top_right_box.center().x, top_right_box.bottom()),
            egui::pos2(diamond_c.x, diamond_c.y - 7.5 * s),
        ],
        line,
    );
    // 两上角卡片：圆角矩形微调。
    painter.rect_filled(top_left_box, 2.5 * s, palette.fills[0]);
    painter.rect_stroke(top_left_box, 2.5 * s, box_stroke, egui::StrokeKind::Inside);
    painter.rect_filled(top_right_box, 2.5 * s, palette.fills[1]);
    painter.rect_stroke(
        top_right_box,
        2.5 * s,
        egui::Stroke::new((1.2 * s).max(1.0), palette.strokes[1]),
        egui::StrokeKind::Inside,
    );
    // 圆形（椭圆类）。
    painter.circle_filled(circle_c, 6.5 * s, palette.fills[3]);
    painter.circle_stroke(
        circle_c,
        6.5 * s,
        egui::Stroke::new((1.2 * s).max(1.0), palette.strokes[3]),
    );
    // 菱形。
    let r = 7.5 * s;
    let diamond = vec![
        diamond_c + egui::vec2(0.0, -r),
        diamond_c + egui::vec2(r, 0.0),
        diamond_c + egui::vec2(0.0, r),
        diamond_c + egui::vec2(-r, 0.0),
    ];
    painter.add(egui::Shape::convex_polygon(
        diamond.clone(),
        palette.fills[2],
        egui::Stroke::new((1.2 * s).max(1.0), palette.strokes[2]),
    ));
    // 右侧四个色点。
    for i in 0..4 {
        let c = p(73.0, 12.0 + i as f32 * 10.5);
        painter.circle_filled(c, 3.6 * s, palette.strokes[i]);
    }
}

/// 单张主题卡片，返回是否被点击。
fn theme_card(ui: &mut egui::Ui, palette: &MiniPalette, selected: bool, label: &str) -> bool {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(84.0, 58.0), egui::Sense::click());
    let visuals = ui.visuals().clone();
    let border = if selected {
        egui::Stroke::new(2.0, THEME_ACCENT)
    } else if resp.hovered() {
        egui::Stroke::new(1.5, visuals.widgets.hovered.bg_stroke.color)
    } else {
        egui::Stroke::new(
            1.0,
            if palette.dark {
                egui::Color32::from_rgba_unmultiplied(255, 255, 255, 40)
            } else {
                visuals.widgets.noninteractive.bg_stroke.color
            },
        )
    };
    paint_theme_preview(ui.painter(), rect, palette, palette.dark, border);
    resp.on_hover_text(label).clicked()
}

/// 样式页的「主题样式」下拉按钮：按钮上显示当前主题预览，点开是带分类筛选的预览网格。
pub(crate) fn theme_picker_button(
    ui: &mut egui::Ui,
    current_theme_id: Option<&str>,
    current_style: &ArchitectureStyle,
    selected_category: &mut usize,
    size: egui::Vec2,
) -> Option<ThemePick> {
    theme_picker_button_as(
        ui,
        "主题样式",
        "arch_style_theme_picker",
        current_theme_id,
        current_style,
        selected_category,
        size,
    )
}

/// 画布页的「风格配色」下拉：与样式页主题面板共用同一套主题缩略图与分类筛选。
pub(crate) fn palette_picker_button(
    ui: &mut egui::Ui,
    current_theme_id: Option<&str>,
    current_style: &ArchitectureStyle,
    selected_category: &mut usize,
    size: egui::Vec2,
) -> Option<ThemePick> {
    theme_picker_button_as(
        ui,
        "风格配色",
        "arch_canvas_palette_picker",
        current_theme_id,
        current_style,
        selected_category,
        size,
    )
}

fn theme_picker_button_as(
    ui: &mut egui::Ui,
    label: &str,
    id_salt: &str,
    current_theme_id: Option<&str>,
    current_style: &ArchitectureStyle,
    selected_category: &mut usize,
    size: egui::Vec2,
) -> Option<ThemePick> {
    let mut picked: Option<ThemePick> = None;
    let (response, _) = ui
        .push_id(id_salt, |ui| {
            egui::containers::menu::MenuButton::from_button(
                egui::Button::new("").min_size(size).frame(false),
            )
            .config(
                egui::containers::menu::MenuConfig::new()
                    .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside),
            )
            .ui(ui, |ui| {
                ui.set_width(470.0);
                let current = current_theme_id.and_then(arch_theme_by_id);
                let current_name = current.map(|t| t.name).unwrap_or("默认主题");
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(label)
                            .strong()
                            .color(ui.visuals().text_color()),
                    );
                    ui.label(
                        egui::RichText::new(format!("当前：{current_name}"))
                            .size(12.0)
                            .color(ui.visuals().weak_text_color()),
                    );
                });
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(4.0, 2.0);
                    for (i, label) in THEME_CATEGORIES.iter().enumerate() {
                        if ui
                            .selectable_label(*selected_category == i, *label)
                            .clicked()
                        {
                            *selected_category = i;
                        }
                    }
                });
                ui.separator();
                egui::ScrollArea::vertical()
                    .id_salt("arch_theme_grid_scroll")
                    .max_height(306.0)
                    .show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
                            let category = THEME_CATEGORIES
                                .get(*selected_category)
                                .copied()
                                .unwrap_or("全部");
                            let default_palette = MiniPalette::from_style(current_style);
                            // 「默认」始终可选，用于恢复跟随应用主题。
                            if *selected_category == 0
                                && theme_card(
                                    ui,
                                    &default_palette,
                                    current_theme_id.is_none(),
                                    "默认主题（跟随应用主题）",
                                )
                            {
                                picked = Some(ThemePick::Default);
                                ui.close();
                            }
                            for theme in arch_themes() {
                                if category != "全部" && theme.category != category {
                                    continue;
                                }
                                let palette = MiniPalette::from_theme(theme);
                                let selected = current_theme_id == Some(theme.id);
                                if theme_card(ui, &palette, selected, theme.name) {
                                    picked = Some(ThemePick::Theme(theme));
                                    ui.close();
                                }
                            }
                        });
                    });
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
    // 上半区：当前主题的迷你预览卡片。
    let current_palette = current_theme_id
        .and_then(arch_theme_by_id)
        .map(MiniPalette::from_theme)
        .unwrap_or_else(|| MiniPalette::from_style(current_style));
    let preview_rect = egui::Rect::from_center_size(
        egui::pos2(rect.center().x, rect.top() + 18.0),
        egui::vec2(56.0, 26.0),
    );
    paint_theme_preview(
        painter,
        preview_rect,
        &current_palette,
        true,
        egui::Stroke::new(1.0, visuals.widgets.noninteractive.bg_stroke.color),
    );
    // 下半区：文案 + 下拉小三角。
    painter.text(
        egui::pos2(
            rect.center().x,
            rect.center_bottom().y - RIBBON_TEXT_H * 0.5 - 2.0,
        ),
        egui::Align2::CENTER_CENTER,
        label,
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
    picked
}

impl ArchitectureDialog {
    /// 应用主题样式：写入图主题 id，并清掉会遮挡主题的节点级颜色覆盖，
    /// 让整张图统一换成所选主题的配色；操作可撤销。
    pub(crate) fn apply_theme_pick(&mut self, pick: ThemePick) {
        self.canvas.push_history(&self.graph);
        let notice = match pick {
            ThemePick::Default => {
                self.graph.set_theme_id(None);
                "已恢复默认主题".to_string()
            }
            ThemePick::Theme(theme) => {
                self.graph.set_theme_id(Some(theme.id));
                format!("已应用主题「{}」", theme.name)
            }
        };
        let ids: Vec<NodeId> = self.graph.nodes().map(|(id, _)| id).collect();
        for id in ids {
            let Some(node) = self.graph.node_mut(id) else {
                continue;
            };
            if is_rich_content(node) {
                continue;
            }
            node.style.fill = None;
            node.style.stroke = None;
            node.style.stroke_width = None;
            node.style.corner_radius = None;
            node.style.shadow = None;
            node.style.text_color = None;
        }
        self.image_notice = Some(notice);
    }
}
