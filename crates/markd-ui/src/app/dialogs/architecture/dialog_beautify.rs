use super::*;
use markd_ui_architecture::{ArchNode, ArchitectureGraph, ArchitectureStyle, NodeId, NodeShape};

/// 样式页「一键美化」下拉菜单的四个动作。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BeautifyAction {
    /// 统一配色、圆角、描边与文字颜色。
    Beautify,
    /// 按当前节点数量自动排成整齐网格。
    AdjustLayout,
    /// 打开批量替换颜色弹窗。
    ReplaceColor,
    /// 按行整理：同行顶对齐、等间距，行与行等间距。
    Tidy,
}

const BEAUTIFY_ACCENT: egui::Color32 = egui::Color32::from_rgb(0, 120, 255);

/// 一键美化使用的 6 组柔和配色：(填充, 描边/强调, 深色文字)。
const BEAUTIFY_PALETTE: [(egui::Color32, egui::Color32, egui::Color32); 6] = [
    (
        egui::Color32::from_rgb(234, 243, 255),
        egui::Color32::from_rgb(47, 111, 237),
        egui::Color32::from_rgb(30, 58, 138),
    ),
    (
        egui::Color32::from_rgb(232, 248, 241),
        egui::Color32::from_rgb(18, 138, 90),
        egui::Color32::from_rgb(20, 83, 45),
    ),
    (
        egui::Color32::from_rgb(255, 244, 229),
        egui::Color32::from_rgb(217, 119, 6),
        egui::Color32::from_rgb(124, 45, 18),
    ),
    (
        egui::Color32::from_rgb(243, 236, 255),
        egui::Color32::from_rgb(124, 58, 237),
        egui::Color32::from_rgb(76, 29, 149),
    ),
    (
        egui::Color32::from_rgb(232, 247, 250),
        egui::Color32::from_rgb(14, 116, 144),
        egui::Color32::from_rgb(22, 78, 99),
    ),
    (
        egui::Color32::from_rgb(253, 236, 242),
        egui::Color32::from_rgb(219, 39, 119),
        egui::Color32::from_rgb(131, 24, 67),
    ),
];

/// 样式页的「一键美化」下拉按钮：手绘魔法棒图标 + 文案 + 小三角。
pub(crate) fn beautify_dropdown_button(
    ui: &mut egui::Ui,
    size: egui::Vec2,
) -> Option<BeautifyAction> {
    let mut choice = None;
    let (response, _) = ui
        .push_id("arch_style_beautify_dropdown", |ui| {
            egui::containers::menu::MenuButton::from_button(
                egui::Button::new("").min_size(size).frame(false),
            )
            .ui(ui, |ui| {
                ui.set_width(168.0);
                ui.spacing_mut().item_spacing = egui::vec2(0.0, 2.0);
                for (item, glyph, label) in [
                    (BeautifyAction::Beautify, "beautify", "一键美化"),
                    (BeautifyAction::AdjustLayout, "quick-layout", "一键调整布局"),
                    (
                        BeautifyAction::ReplaceColor,
                        "replace-color",
                        "批量替换颜色",
                    ),
                    (BeautifyAction::Tidy, "tidy", "一键整理"),
                ] {
                    let (cell, resp) =
                        ui.allocate_exact_size(egui::vec2(168.0, 34.0), egui::Sense::click());
                    let visuals = ui.visuals().clone();
                    if resp.hovered() {
                        ui.painter()
                            .rect_filled(cell, 4.0, visuals.widgets.hovered.bg_fill);
                    }
                    let fg = visuals.widgets.active.fg_stroke.color;
                    let icon_rect = egui::Rect::from_center_size(
                        egui::pos2(cell.left() + 19.0, cell.center().y),
                        egui::vec2(20.0, 20.0),
                    );
                    draw_ribbon_icon(ui.painter(), icon_rect, glyph, fg);
                    ui.painter().text(
                        egui::pos2(cell.left() + 38.0, cell.center().y),
                        egui::Align2::LEFT_CENTER,
                        label,
                        egui::FontId::proportional(13.0),
                        fg,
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
        rect.center_top() + egui::vec2(0.0, RIBBON_ICON_H * 0.5),
        egui::vec2(24.0, 24.0),
    );
    draw_ribbon_icon(painter, icon_rect, "beautify", fg);
    painter.text(
        egui::pos2(
            rect.center().x,
            rect.center_bottom().y - RIBBON_TEXT_H * 0.5 - 2.0,
        ),
        egui::Align2::CENTER_CENTER,
        "一键美化",
        egui::FontId::proportional(10.0),
        fg,
    );
    // 底部小三角：提示这是下拉按钮。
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

/// 批量替换颜色弹窗状态：从图中收集到的颜色、目标色、替换色与作用范围。
#[derive(Clone, Debug)]
pub(crate) struct ReplaceColorDialogState {
    pub colors: Vec<(egui::Color32, usize)>,
    pub target: Option<egui::Color32>,
    pub replacement: egui::Color32,
    pub replace_fill: bool,
    pub replace_stroke: bool,
    pub replace_text: bool,
    pub selected_only: bool,
}

fn color_key(c: egui::Color32) -> [u8; 4] {
    c.to_array()
}

/// 节点是否为图片/图表/地图/表格/代码等自带绘制的内容，美化与颜色替换时不碰它们的外框。
pub(crate) fn is_rich_content(node: &ArchNode) -> bool {
    node.is_code_block
        || node.image.is_some()
        || node.chart.is_some()
        || node.map.is_some()
        || node.table.is_some()
        || node.formula.is_some()
        || node.bpmn.is_some()
        || node.dataviz.is_some()
}

fn collect_effective_colors(
    graph: &ArchitectureGraph,
    style: &ArchitectureStyle,
) -> Vec<(egui::Color32, usize)> {
    let mut counts: std::collections::HashMap<[u8; 4], (egui::Color32, usize)> =
        std::collections::HashMap::new();
    let mut add = |c: egui::Color32| {
        let entry = counts.entry(color_key(c)).or_insert((c, 0));
        entry.1 += 1;
    };
    for (_, node) in graph.nodes() {
        if is_rich_content(node) {
            continue;
        }
        if node.shape != NodeShape::Text {
            add(node.style.fill.unwrap_or_else(|| style.fill(node.shape)));
            add(node
                .style
                .stroke
                .unwrap_or_else(|| style.stroke(node.shape)));
        }
        if !node.text.trim().is_empty() {
            add(node.style.text_color.unwrap_or_else(|| {
                if node.link.is_some() {
                    style.link
                } else {
                    style.text
                }
            }));
        }
        if let Some(hl) = node.style.highlight {
            add(hl);
        }
    }
    let mut list: Vec<(egui::Color32, usize)> = counts.into_values().collect();
    list.sort_by(|a, b| {
        b.1.cmp(&a.1)
            .then_with(|| color_key(a.0).cmp(&color_key(b.0)))
    });
    list
}

impl ArchitectureDialog {
    fn action_targets(&self) -> Vec<NodeId> {
        if self.canvas.selected_nodes.is_empty() {
            self.graph.nodes().map(|(id, _)| id).collect()
        } else {
            self.canvas
                .selected_nodes
                .iter()
                .copied()
                .filter(|id| self.graph.node(*id).is_some())
                .collect()
        }
    }

    /// 一键美化：按节点顺序循环套用柔和配色、统一圆角/描边/阴影与文字色。
    /// 纯文本节点只染文字颜色，图片/图表/地图/表格/代码等富内容节点保持原样。
    pub(crate) fn apply_beautify(&mut self) -> usize {
        let ids = self.action_targets();
        if ids.is_empty() {
            return 0;
        }
        let mut targets = Vec::new();
        for (idx, id) in ids.iter().enumerate() {
            let Some(node) = self.graph.node(*id) else {
                continue;
            };
            if is_rich_content(node) {
                continue;
            }
            targets.push((*id, idx));
        }
        if targets.is_empty() {
            return 0;
        }
        self.canvas.push_history(&self.graph);
        let mut count = 0usize;
        for (id, idx) in targets {
            let (fill, stroke, text) = BEAUTIFY_PALETTE[idx % BEAUTIFY_PALETTE.len()];
            if let Some(node) = self.graph.node_mut(id) {
                if node.shape == NodeShape::Text {
                    node.style.text_color = Some(text);
                } else {
                    node.style.fill = Some(fill);
                    node.style.stroke = Some(stroke);
                    node.style.stroke_width = Some(1.5);
                    node.style.corner_radius = Some(10.0);
                    node.style.shadow = Some(egui::Color32::from_rgba_unmultiplied(15, 23, 42, 30));
                    node.style.text_color = Some(text);
                }
                count += 1;
            }
        }
        self.image_notice = Some(format!("已美化 {count} 个节点"));
        count
    }

    /// 一键调整布局：优先排选中节点，否则排全部；按数量自动选择行列并保持原区域左上角。
    pub(crate) fn apply_quick_layout(&mut self) -> usize {
        let mut ids = self.action_targets();
        if ids.len() < 2 {
            // 仅选中 1 个时退回整理全部节点。
            ids = self.graph.nodes().map(|(id, _)| id).collect();
        }
        if ids.len() < 2 {
            self.image_notice = Some("节点不足，无法调整布局".to_string());
            return 0;
        }
        let origin = ids
            .iter()
            .filter_map(|id| self.graph.node(*id))
            .fold(egui::vec2(f32::MAX, f32::MAX), |acc, n| {
                egui::vec2(acc.x.min(n.pos.x), acc.y.min(n.pos.y))
            });
        let max_w = ids
            .iter()
            .filter_map(|id| self.graph.node(*id))
            .map(|n| n.size.x)
            .fold(0.0f32, f32::max);
        let max_h = ids
            .iter()
            .filter_map(|id| self.graph.node(*id))
            .map(|n| n.size.y)
            .fold(0.0f32, f32::max);
        // 按阅读顺序（先上后下、先左后右）排序，布局后不打乱原有层次感。
        ids.sort_by(|a, b| {
            let (na, nb) = (self.graph.node(*a), self.graph.node(*b));
            match (na, nb) {
                (Some(na), Some(nb)) => na
                    .pos
                    .y
                    .partial_cmp(&nb.pos.y)
                    .unwrap_or(std::cmp::Ordering::Equal)
                    .then_with(|| {
                        na.pos
                            .x
                            .partial_cmp(&nb.pos.x)
                            .unwrap_or(std::cmp::Ordering::Equal)
                    }),
                _ => std::cmp::Ordering::Equal,
            }
        });
        self.canvas.push_history(&self.graph);
        let n = ids.len();
        let cols = if n <= 3 {
            n
        } else {
            (n as f32).sqrt().ceil() as usize
        }
        .max(1);
        let gap_x = 64.0f32;
        let gap_y = 56.0f32;
        let cell_w = max_w + gap_x;
        let cell_h = max_h + gap_y;
        for (i, id) in ids.iter().enumerate() {
            let col = i % cols;
            let row = i / cols;
            let Some(node) = self.graph.node(*id) else {
                continue;
            };
            let size = node.size;
            // 每个格子里居中放置，视觉更整齐。
            let cell_origin = egui::vec2(
                origin.x + col as f32 * cell_w,
                origin.y + row as f32 * cell_h,
            );
            let target = cell_origin + egui::vec2((max_w - size.x) * 0.5, (max_h - size.y) * 0.5);
            if let Some(node) = self.graph.node_mut(*id) {
                node.pos = egui::vec2(target.x.round(), target.y.round());
            }
        }
        self.image_notice = Some(format!("已调整 {n} 个节点的布局"));
        n
    }

    /// 一键整理：按当前纵向位置分行，同行顶对齐、等水平间距，行与行等垂直间距。
    pub(crate) fn apply_tidy_up(&mut self) -> usize {
        let ids = self.action_targets();
        if ids.len() < 2 {
            return 0;
        }
        let mut items: Vec<(NodeId, egui::Vec2, egui::Vec2)> = ids
            .iter()
            .filter_map(|id| self.graph.node(*id).map(|n| (*id, n.pos, n.size)))
            .collect();
        if items.len() < 2 {
            return 0;
        }
        items.sort_by(|a, b| {
            a.1.y
                .partial_cmp(&b.1.y)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| {
                    a.1.x
                        .partial_cmp(&b.1.x)
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
        });
        // 纵向中心相差 48 以内视为同一行。
        let mut rows: Vec<Vec<(NodeId, egui::Vec2, egui::Vec2)>> = Vec::new();
        let mut row_center = 0.0f32;
        for item in items {
            let cy = item.1.y + item.2.y * 0.5;
            if let Some(row) = rows.last_mut()
                && (cy - row_center).abs() <= 48.0
            {
                row.push(item);
                continue;
            }
            row_center = cy;
            rows.push(vec![item]);
        }
        let origin_x = rows
            .iter()
            .flat_map(|r| r.iter())
            .map(|it| it.1.x)
            .fold(f32::MAX, f32::min);
        let origin_y = rows
            .iter()
            .flat_map(|r| r.iter())
            .map(|it| it.1.y)
            .fold(f32::MAX, f32::min);
        let gap_x = 48.0f32;
        let gap_y = 56.0f32;
        self.canvas.push_history(&self.graph);
        let mut cursor_y = origin_y;
        let mut count = 0usize;
        for mut row in rows {
            row.sort_by(|a, b| {
                a.1.x
                    .partial_cmp(&b.1.x)
                    .unwrap_or(std::cmp::Ordering::Equal)
            });
            let row_top = row
                .iter()
                .map(|it| it.1.y)
                .fold(f32::MAX, f32::min)
                .min(cursor_y);
            let row_h = row.iter().map(|it| it.2.y).fold(0.0f32, f32::max);
            let mut cursor_x = origin_x;
            for (id, _, size) in row {
                if let Some(node) = self.graph.node_mut(id) {
                    // 整行顶对齐到统一基线；行高不同时保持顶边齐平。
                    node.pos = egui::vec2(cursor_x.round(), row_top.round());
                    cursor_x += size.x + gap_x;
                    count += 1;
                }
            }
            cursor_y = row_top + row_h + gap_y;
        }
        self.image_notice = Some(format!("已整理 {count} 个节点"));
        count
    }

    /// 打开批量替换颜色弹窗，并收集当前架构图里实际使用的颜色。
    pub(crate) fn open_replace_color_dialog(&mut self, style: &ArchitectureStyle) {
        let colors = collect_effective_colors(&self.graph, style);
        let target = colors.first().map(|(c, _)| *c);
        let mut replacement = egui::Color32::from_rgb(37, 99, 235);
        if target == Some(replacement) {
            replacement = egui::Color32::from_rgb(220, 38, 38);
        }
        self.replace_color_dialog = Some(ReplaceColorDialogState {
            colors,
            target,
            replacement,
            replace_fill: true,
            replace_stroke: true,
            replace_text: true,
            selected_only: false,
        });
    }

    /// 按弹窗设置把节点上的目标色替换为新颜色，返回替换次数。
    pub(crate) fn apply_color_replacement(
        &mut self,
        state: &ReplaceColorDialogState,
        style: &ArchitectureStyle,
    ) -> usize {
        let Some(target) = state.target else {
            return 0;
        };
        let replacement = state.replacement;
        if target == replacement {
            return 0;
        }
        let ids: Vec<NodeId> = if state.selected_only {
            self.canvas.selected_nodes.iter().copied().collect()
        } else {
            self.graph.nodes().map(|(id, _)| id).collect()
        };
        if ids.is_empty() {
            return 0;
        }
        let mut planned = 0usize;
        for id in &ids {
            let Some(node) = self.graph.node(*id) else {
                continue;
            };
            if is_rich_content(node) {
                continue;
            }
            if state.replace_fill
                && node.shape != NodeShape::Text
                && node.style.fill.unwrap_or_else(|| style.fill(node.shape)) == target
            {
                planned += 1;
            }
            if state.replace_stroke
                && node.shape != NodeShape::Text
                && node
                    .style
                    .stroke
                    .unwrap_or_else(|| style.stroke(node.shape))
                    == target
            {
                planned += 1;
            }
            if state.replace_text && node.style.text_color.unwrap_or(style.text) == target {
                planned += 1;
            }
            if state.replace_text && node.style.highlight == Some(target) {
                planned += 1;
            }
        }
        if planned == 0 {
            return 0;
        }
        self.canvas.push_history(&self.graph);
        let mut replaced = 0usize;
        for id in ids {
            let Some(node) = self.graph.node_mut(id) else {
                continue;
            };
            if is_rich_content(node) {
                continue;
            }
            if state.replace_fill
                && node.shape != NodeShape::Text
                && node.style.fill.unwrap_or_else(|| style.fill(node.shape)) == target
            {
                node.style.fill = Some(replacement);
                replaced += 1;
            }
            if state.replace_stroke
                && node.shape != NodeShape::Text
                && node
                    .style
                    .stroke
                    .unwrap_or_else(|| style.stroke(node.shape))
                    == target
            {
                node.style.stroke = Some(replacement);
                replaced += 1;
            }
            if state.replace_text && node.style.text_color.unwrap_or(style.text) == target {
                node.style.text_color = Some(replacement);
                replaced += 1;
            }
            if state.replace_text && node.style.highlight == Some(target) {
                node.style.highlight = Some(replacement);
                replaced += 1;
            }
        }
        replaced
    }

    /// 「批量替换颜色」弹窗：选择图中已有颜色、目标颜色与作用范围后替换。
    pub(crate) fn draw_replace_color_modal(
        &mut self,
        ctx: &egui::Context,
        style: &ArchitectureStyle,
    ) {
        let Some(mut state) = self.replace_color_dialog.take() else {
            return;
        };
        let mut window_open = true;
        let mut confirm = false;
        let mut cancel = false;

        egui::Window::new("批量替换颜色")
            .id(egui::Id::NULL.with("markd_architecture_replace_color"))
            .open(&mut window_open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .fixed_size(egui::vec2(470.0, 330.0))
            .show(ctx, |ui| {
                ui.add_space(2.0);
                ui.label(
                    egui::RichText::new("选择要替换的颜色")
                        .strong()
                        .color(ui.visuals().text_color()),
                );
                ui.add_space(6.0);
                if state.colors.is_empty() {
                    ui.label("当前图中没有可替换的颜色。");
                } else {
                    egui::Frame::new()
                        .stroke(egui::Stroke::new(
                            1.0,
                            ui.visuals().widgets.noninteractive.bg_stroke.color,
                        ))
                        .corner_radius(4.0)
                        .inner_margin(egui::Margin::same(8))
                        .show(ui, |ui| {
                            ui.set_min_height(80.0);
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
                                for (color, count) in &state.colors {
                                    let selected = state.target == Some(*color);
                                    let (rect, resp) = ui.allocate_exact_size(
                                        egui::vec2(72.0, 30.0),
                                        egui::Sense::click(),
                                    );
                                    let visuals = ui.visuals().clone();
                                    if resp.hovered() {
                                        ui.painter().rect_filled(
                                            rect,
                                            4.0,
                                            visuals.widgets.hovered.bg_fill,
                                        );
                                    }
                                    ui.painter().rect_stroke(
                                        rect,
                                        4.0,
                                        egui::Stroke::new(
                                            if selected { 2.0 } else { 1.0 },
                                            if selected {
                                                BEAUTIFY_ACCENT
                                            } else {
                                                visuals.widgets.noninteractive.bg_stroke.color
                                            },
                                        ),
                                        egui::StrokeKind::Inside,
                                    );
                                    let sw = egui::Rect::from_center_size(
                                        egui::pos2(rect.left() + 16.0, rect.center().y),
                                        egui::vec2(16.0, 16.0),
                                    );
                                    ui.painter().rect_filled(sw, 3.0, *color);
                                    ui.painter().rect_stroke(
                                        sw,
                                        3.0,
                                        egui::Stroke::new(
                                            1.0,
                                            visuals.widgets.noninteractive.bg_stroke.color,
                                        ),
                                        egui::StrokeKind::Inside,
                                    );
                                    ui.painter().text(
                                        egui::pos2(sw.right() + 6.0, rect.center().y),
                                        egui::Align2::LEFT_CENTER,
                                        format!("×{count}"),
                                        egui::FontId::proportional(12.0),
                                        visuals.widgets.active.fg_stroke.color,
                                    );
                                    if resp.clicked() {
                                        state.target = Some(*color);
                                    }
                                }
                            });
                        });
                }
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    ui.label("替换为");
                    markd_ui_color_picker::color_button_rgba(
                        ui,
                        ("arch_beautify_replacement",),
                        &picker_theme(ui),
                        &mut state.replacement,
                    );
                    ui.label(
                        egui::RichText::new(match state.target {
                            Some(c) => format!("原色 #{:02X}{:02X}{:02X}", c.r(), c.g(), c.b()),
                            None => "未选择原色".to_string(),
                        })
                        .size(12.0)
                        .color(ui.visuals().weak_text_color()),
                    );
                });
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.checkbox(&mut state.replace_fill, "填充色");
                    ui.checkbox(&mut state.replace_stroke, "边框色");
                    ui.checkbox(&mut state.replace_text, "文字/高亮色");
                });
                ui.add_space(4.0);
                ui.checkbox(
                    &mut state.selected_only,
                    "仅替换选中节点（不勾选则替换全部）",
                );
                ui.add_space(14.0);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let dark = ui.visuals().dark_mode;
                    let can_apply = state.target.is_some()
                        && state.target != Some(state.replacement)
                        && (state.replace_fill || state.replace_stroke || state.replace_text);
                    if ui
                        .add_enabled(
                            can_apply,
                            egui::Button::new(
                                egui::RichText::new("替换")
                                    .strong()
                                    .color(egui::Color32::WHITE),
                            )
                            .fill(BEAUTIFY_ACCENT)
                            .min_size(egui::vec2(80.0, 32.0)),
                        )
                        .clicked()
                    {
                        confirm = true;
                    }
                    if ui
                        .add(
                            egui::Button::new(egui::RichText::new("取消").color(if dark {
                                egui::Color32::from_rgb(226, 232, 240)
                            } else {
                                egui::Color32::from_rgb(51, 65, 85)
                            }))
                            .fill(if dark {
                                egui::Color32::from_rgb(55, 61, 74)
                            } else {
                                egui::Color32::from_rgb(241, 245, 249)
                            })
                            .min_size(egui::vec2(80.0, 32.0)),
                        )
                        .clicked()
                    {
                        cancel = true;
                    }
                });
            });

        if confirm {
            let replaced = self.apply_color_replacement(&state, style);
            self.image_notice = Some(if replaced == 0 {
                "没有找到可替换的颜色".to_string()
            } else {
                format!("已替换 {replaced} 处颜色")
            });
            self.replace_color_dialog = None;
        } else if cancel || !window_open {
            self.replace_color_dialog = None;
        } else {
            self.replace_color_dialog = Some(state);
        }
    }
}
