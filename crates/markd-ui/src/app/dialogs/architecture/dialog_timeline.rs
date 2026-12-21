use super::*;

/// 时间线模板的朝向：水平时间线 / 垂直时间线。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TimelineOrientation {
    Horizontal,
    Vertical,
}

/// 弹窗里可选的 8 个预设时间线模板（每种朝向 4 个）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TimelineTemplate {
    HorizontalArrow,
    HorizontalIcon,
    HorizontalLine,
    HorizontalStem,
    VerticalPlain,
    VerticalBranch,
    VerticalIcon,
    VerticalImage,
}

impl TimelineTemplate {
    pub(crate) const ALL_HORIZONTAL: [Self; 4] = [
        Self::HorizontalArrow,
        Self::HorizontalIcon,
        Self::HorizontalLine,
        Self::HorizontalStem,
    ];
    pub(crate) const ALL_VERTICAL: [Self; 4] = [
        Self::VerticalPlain,
        Self::VerticalBranch,
        Self::VerticalIcon,
        Self::VerticalImage,
    ];

    pub(crate) fn orientation(self) -> TimelineOrientation {
        match self {
            Self::HorizontalArrow
            | Self::HorizontalIcon
            | Self::HorizontalLine
            | Self::HorizontalStem => TimelineOrientation::Horizontal,
            _ => TimelineOrientation::Vertical,
        }
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::HorizontalArrow => "箭头时间线",
            Self::HorizontalIcon => "图标时间线",
            Self::HorizontalLine => "节点时间线",
            Self::HorizontalStem => "分支时间线",
            Self::VerticalPlain => "经典垂直时间线",
            Self::VerticalBranch => "分支垂直时间线",
            Self::VerticalIcon => "图标垂直时间线",
            Self::VerticalImage => "图片垂直时间线",
        }
    }
}

/// 「插入时间线」弹窗状态：当前选中的模板 + 是否同时打开图形库。
#[derive(Clone, Debug)]
pub(crate) struct TimelineDialogState {
    pub selected: TimelineTemplate,
    pub open_library: bool,
}

impl Default for TimelineDialogState {
    fn default() -> Self {
        Self {
            selected: TimelineTemplate::HorizontalArrow,
            open_library: true,
        }
    }
}

const TL_ACCENT: egui::Color32 = egui::Color32::from_rgb(47, 125, 246);
const TL_ACCENT_DARK: egui::Color32 = egui::Color32::from_rgb(37, 99, 235);
const TL_SOFT: egui::Color32 = egui::Color32::from_rgb(234, 242, 255);
const TL_TEXT: egui::Color32 = egui::Color32::from_rgb(51, 65, 85);
const TL_DIM: egui::Color32 = egui::Color32::from_rgb(100, 116, 139);
const TL_WHITE: egui::Color32 = egui::Color32::from_rgb(255, 255, 255);

const TL_YEARS_H: [&str; 5] = ["2016", "2017", "2018", "2019", "2020"];
const TL_EVENTS_H: [&str; 5] = [
    "项目启动与需求调研",
    "方案设计与评审",
    "核心功能开发",
    "测试与上线准备",
    "正式发布",
];
const TL_ICONS_H: [&str; 5] = ["启", "研", "设", "开", "发"];

const TL_YEARS_V: [&str; 3] = ["2024", "2025", "2026"];
const TL_EVENTS_V: [&str; 3] = ["项目启动与需求调研", "核心功能开发与联调", "正式发布上线"];
const TL_ICONS_V: [&str; 3] = ["启", "研", "发"];

/// 给节点挂一组覆盖样式（颜色、字号、对齐），让模板在浅/深主题下都清楚可读。
fn style_node(
    graph: &mut markd_ui_architecture::ArchitectureGraph,
    id: markd_ui_architecture::NodeId,
    fill: Option<egui::Color32>,
    stroke: Option<egui::Color32>,
    text_color: Option<egui::Color32>,
    font_size: f32,
    bold: bool,
) {
    if let Some(node) = graph.node_mut(id) {
        node.style.fill = fill;
        node.style.stroke = stroke;
        node.style.text_color = text_color;
        node.style.font_size = Some(font_size);
        node.style.bold = Some(bold);
        node.style.stroke_width = Some(1.5);
    }
}

fn set_align(
    graph: &mut markd_ui_architecture::ArchitectureGraph,
    id: markd_ui_architecture::NodeId,
    h: markd_ui_architecture::TextAlignH,
    v: markd_ui_architecture::TextAlignV,
) {
    if let Some(node) = graph.node_mut(id) {
        node.style.h_align = Some(h);
        node.style.v_align = Some(v);
    }
}

fn connect_plain(
    graph: &mut markd_ui_architecture::ArchitectureGraph,
    from: markd_ui_architecture::NodeId,
    to: markd_ui_architecture::NodeId,
) {
    if graph.connect(from, to)
        && let Some(edge) = graph.edge_mut(from, to)
    {
        edge.style = markd_ui_architecture::EdgeStyle::Straight;
        edge.arrow = markd_ui_architecture::ArrowEnd::None;
        // 时间线主轴的连接线保持笔直，不允许绕障碍弯折。
        edge.avoid_obstacles = false;
    }
}

fn connect_arrow(
    graph: &mut markd_ui_architecture::ArchitectureGraph,
    from: markd_ui_architecture::NodeId,
    to: markd_ui_architecture::NodeId,
) {
    if graph.connect(from, to)
        && let Some(edge) = graph.edge_mut(from, to)
    {
        edge.style = markd_ui_architecture::EdgeStyle::Straight;
        edge.arrow = markd_ui_architecture::ArrowEnd::End;
        edge.avoid_obstacles = false;
    }
}

impl TimelineTemplate {
    /// 按模板生成一份已经排好版的架构图：节点位置、连线、颜色全部就绪，用户只需改文字。
    pub(crate) fn build_graph(self) -> markd_ui_architecture::ArchitectureGraph {
        use markd_ui_architecture::{ArchitectureGraph, NodeShape, TextAlignH, TextAlignV};
        let mut graph = ArchitectureGraph::new();
        match self.orientation() {
            TimelineOrientation::Horizontal => {
                let center_y = 300.0;
                let x0 = 70.0;
                let step = 172.0;
                let with_band = matches!(self, Self::HorizontalArrow | Self::HorizontalIcon);
                let with_icons = matches!(self, Self::HorizontalIcon);
                let with_stems = matches!(
                    self,
                    Self::HorizontalArrow | Self::HorizontalStem | Self::HorizontalIcon
                );
                let mut dates = Vec::with_capacity(5);
                for i in 0..5 {
                    let cx = x0 + step * i as f32;
                    let above = i % 2 == 0;
                    let date_id = if with_band {
                        let id = graph.add_node_with_size(
                            egui::vec2(cx - 38.0, center_y - 17.0),
                            egui::vec2(76.0, 34.0),
                            TL_YEARS_H[i],
                            NodeShape::Rounded,
                        );
                        style_node(
                            &mut graph,
                            id,
                            Some(TL_ACCENT),
                            Some(TL_ACCENT_DARK),
                            Some(TL_WHITE),
                            12.0,
                            true,
                        );
                        set_align(&mut graph, id, TextAlignH::Center, TextAlignV::Center);
                        if let Some(node) = graph.node_mut(id) {
                            node.style.corner_radius = Some(17.0);
                        }
                        id
                    } else {
                        // 线型模板：时间轴上的小圆点。
                        let id = graph.add_node_with_size(
                            egui::vec2(cx - 9.0, center_y - 9.0),
                            egui::vec2(18.0, 18.0),
                            "●",
                            NodeShape::Ellipse,
                        );
                        style_node(
                            &mut graph,
                            id,
                            Some(TL_ACCENT),
                            Some(TL_ACCENT_DARK),
                            Some(TL_ACCENT),
                            8.0,
                            false,
                        );
                        set_align(&mut graph, id, TextAlignH::Center, TextAlignV::Center);
                        // 年份文字放在圆点的另一侧（与事件说明交错）。
                        let year_y = if above {
                            center_y - 40.0
                        } else {
                            center_y + 12.0
                        };
                        let year_id = graph.add_node_with_size(
                            egui::vec2(cx - 34.0, year_y),
                            egui::vec2(68.0, 24.0),
                            TL_YEARS_H[i],
                            NodeShape::Text,
                        );
                        style_node(
                            &mut graph,
                            year_id,
                            None,
                            None,
                            Some(TL_ACCENT_DARK),
                            12.0,
                            true,
                        );
                        set_align(&mut graph, year_id, TextAlignH::Center, TextAlignV::Center);
                        id
                    };
                    dates.push(date_id);

                    // 事件说明：与时间点交错放在轴线上方 / 下方。
                    let (event_y, icon_y) = if above {
                        (center_y - 180.0, center_y - 86.0)
                    } else {
                        (center_y + 84.0, center_y + 44.0)
                    };
                    if with_icons {
                        let icon_id = graph.add_node_with_size(
                            egui::vec2(cx - 23.0, icon_y),
                            egui::vec2(46.0, 46.0),
                            TL_ICONS_H[i],
                            NodeShape::Ellipse,
                        );
                        style_node(
                            &mut graph,
                            icon_id,
                            Some(TL_SOFT),
                            Some(TL_ACCENT),
                            Some(TL_ACCENT_DARK),
                            15.0,
                            true,
                        );
                        set_align(&mut graph, icon_id, TextAlignH::Center, TextAlignV::Center);
                        connect_plain(&mut graph, date_id, icon_id);
                    }
                    let event_id = graph.add_node_with_size(
                        egui::vec2(cx - 80.0, event_y),
                        egui::vec2(160.0, 58.0),
                        TL_EVENTS_H[i],
                        NodeShape::Text,
                    );
                    style_node(&mut graph, event_id, None, None, Some(TL_TEXT), 12.5, false);
                    set_align(&mut graph, event_id, TextAlignH::Center, TextAlignV::Center);
                    if with_stems {
                        // 说明文字与时间点之间拉一根细竖线作为引导。
                        connect_plain(&mut graph, date_id, event_id);
                    }
                    if i > 0 {
                        if with_band {
                            connect_arrow(&mut graph, dates[i - 1], date_id);
                        } else {
                            connect_plain(&mut graph, dates[i - 1], date_id);
                        }
                    }
                }
            }
            TimelineOrientation::Vertical => {
                let axis_x = 470.0;
                let y0 = 150.0;
                let step = 165.0;
                let with_plain = matches!(self, Self::VerticalPlain);
                let with_icons = matches!(self, Self::VerticalIcon);
                let with_images = matches!(self, Self::VerticalImage);
                let mut dots = Vec::with_capacity(3);
                for i in 0..3 {
                    let cy = y0 + step * i as f32;
                    let dot = graph.add_node_with_size(
                        egui::vec2(axis_x - 9.0, cy - 9.0),
                        egui::vec2(18.0, 18.0),
                        "●",
                        NodeShape::Ellipse,
                    );
                    style_node(
                        &mut graph,
                        dot,
                        Some(TL_ACCENT),
                        Some(TL_ACCENT_DARK),
                        Some(TL_ACCENT),
                        8.0,
                        false,
                    );
                    set_align(&mut graph, dot, TextAlignH::Center, TextAlignV::Center);
                    dots.push(dot);
                    // 偶数行在右侧放日期 / 图标，左侧放说明；奇数行反向交错。
                    let right_side = i % 2 == 0;
                    let (date_x, event_x) = if right_side {
                        (axis_x + 30.0, axis_x - 240.0)
                    } else {
                        (axis_x - 94.0, axis_x + 46.0)
                    };
                    if with_plain {
                        let date_id = graph.add_node_with_size(
                            egui::vec2(date_x, cy - 13.0),
                            egui::vec2(64.0, 26.0),
                            TL_YEARS_V[i],
                            NodeShape::Text,
                        );
                        style_node(
                            &mut graph,
                            date_id,
                            None,
                            None,
                            Some(TL_ACCENT_DARK),
                            13.0,
                            true,
                        );
                        set_align(&mut graph, date_id, TextAlignH::Center, TextAlignV::Center);
                        let event_id = graph.add_node_with_size(
                            egui::vec2(event_x, cy - 26.0),
                            egui::vec2(196.0, 52.0),
                            TL_EVENTS_V[i],
                            NodeShape::Text,
                        );
                        style_node(&mut graph, event_id, None, None, Some(TL_TEXT), 12.5, false);
                        set_align(
                            &mut graph,
                            event_id,
                            if right_side {
                                TextAlignH::Left
                            } else {
                                TextAlignH::Right
                            },
                            TextAlignV::Center,
                        );
                    } else if with_icons || with_images {
                        // 圆形图标 / 图片占位与文字交错放在轴线两侧。
                        let (icon_x, event_x) = if right_side {
                            (axis_x + 34.0, axis_x - 250.0)
                        } else {
                            (axis_x - 84.0, axis_x + 46.0)
                        };
                        let is_image = with_images;
                        let size = if is_image { 54.0 } else { 48.0 };
                        let icon_id = graph.add_node_with_size(
                            egui::vec2(icon_x, cy - size * 0.5),
                            egui::vec2(size, size),
                            if is_image { "图" } else { TL_ICONS_V[i] },
                            NodeShape::Ellipse,
                        );
                        style_node(
                            &mut graph,
                            icon_id,
                            Some(if is_image {
                                egui::Color32::from_rgb(241, 245, 249)
                            } else {
                                TL_SOFT
                            }),
                            Some(if is_image {
                                egui::Color32::from_rgb(148, 163, 184)
                            } else {
                                TL_ACCENT
                            }),
                            Some(if is_image { TL_DIM } else { TL_ACCENT_DARK }),
                            15.0,
                            true,
                        );
                        set_align(&mut graph, icon_id, TextAlignH::Center, TextAlignV::Center);
                        connect_plain(&mut graph, dot, icon_id);
                        let event_id = graph.add_node_with_size(
                            egui::vec2(event_x, cy - 26.0),
                            egui::vec2(196.0, 52.0),
                            TL_EVENTS_V[i],
                            NodeShape::Text,
                        );
                        style_node(&mut graph, event_id, None, None, Some(TL_TEXT), 12.5, false);
                        set_align(
                            &mut graph,
                            event_id,
                            if right_side {
                                TextAlignH::Right
                            } else {
                                TextAlignH::Left
                            },
                            TextAlignV::Center,
                        );
                        connect_plain(&mut graph, dot, event_id);
                    } else {
                        // 分支垂直：日期靠近轴线，说明放在横向支线末端。
                        let date_id = graph.add_node_with_size(
                            egui::vec2(date_x, cy - 34.0),
                            egui::vec2(64.0, 24.0),
                            TL_YEARS_V[i],
                            NodeShape::Text,
                        );
                        style_node(
                            &mut graph,
                            date_id,
                            None,
                            None,
                            Some(TL_ACCENT_DARK),
                            12.5,
                            true,
                        );
                        set_align(&mut graph, date_id, TextAlignH::Center, TextAlignV::Center);
                        let event_id = graph.add_node_with_size(
                            egui::vec2(event_x, cy - 26.0),
                            egui::vec2(196.0, 52.0),
                            TL_EVENTS_V[i],
                            NodeShape::Text,
                        );
                        style_node(&mut graph, event_id, None, None, Some(TL_TEXT), 12.5, false);
                        set_align(
                            &mut graph,
                            event_id,
                            if right_side {
                                TextAlignH::Left
                            } else {
                                TextAlignH::Right
                            },
                            TextAlignV::Center,
                        );
                        connect_plain(&mut graph, dot, event_id);
                    }
                    if i > 0 {
                        connect_plain(&mut graph, dots[i - 1], dot);
                    }
                }
            }
        }
        graph
    }
}

/// 在卡片里画时间线缩略预览（全部用 egui 图元手绘，不依赖外部图片）。
fn paint_timeline_preview(
    painter: &egui::Painter,
    rect: egui::Rect,
    template: TimelineTemplate,
    accent: egui::Color32,
    fg: egui::Color32,
    dim: egui::Color32,
) {
    let r = rect.shrink2(egui::vec2(14.0, 10.0));
    match template.orientation() {
        TimelineOrientation::Horizontal => {
            let cy = r.center().y;
            let x0 = r.left() + r.width() * 0.08;
            let step = r.width() * 0.84 / 4.0;
            let band = matches!(
                template,
                TimelineTemplate::HorizontalArrow | TimelineTemplate::HorizontalIcon
            );
            let icons = matches!(template, TimelineTemplate::HorizontalIcon);
            let stems = matches!(
                template,
                TimelineTemplate::HorizontalArrow
                    | TimelineTemplate::HorizontalStem
                    | TimelineTemplate::HorizontalIcon
            );
            if band {
                // 箭头时间带：一整条蓝色带子 + 右端箭头尖。
                let band_h = 13.0;
                let band_rect = egui::Rect::from_min_max(
                    egui::pos2(r.left(), cy - band_h * 0.5),
                    egui::pos2(r.right() - 8.0, cy + band_h * 0.5),
                );
                painter.rect_filled(band_rect, 2.0, accent.gamma_multiply(0.85));
                let tip = egui::pos2(r.right(), cy);
                painter.add(egui::Shape::convex_polygon(
                    vec![
                        egui::pos2(r.right() - 10.0, cy - band_h * 0.5),
                        tip,
                        egui::pos2(r.right() - 10.0, cy + band_h * 0.5),
                    ],
                    accent.gamma_multiply(0.85),
                    egui::Stroke::NONE,
                ));
            } else {
                painter.line_segment(
                    [egui::pos2(x0, cy), egui::pos2(r.right() - 6.0, cy)],
                    egui::Stroke::new(1.6, accent),
                );
            }
            for i in 0..5 {
                let x = x0 + step * i as f32;
                let above = i % 2 == 0;
                if band {
                    painter.text(
                        egui::pos2(x, cy),
                        egui::Align2::CENTER_CENTER,
                        TL_YEARS_H[i],
                        egui::FontId::proportional(6.5),
                        egui::Color32::WHITE,
                    );
                } else {
                    painter.circle_filled(egui::pos2(x, cy), 4.0, accent);
                    painter.text(
                        egui::pos2(x, if above { cy - 12.0 } else { cy + 12.0 }),
                        egui::Align2::CENTER_CENTER,
                        TL_YEARS_H[i],
                        egui::FontId::proportional(6.0),
                        fg,
                    );
                }
                // 说明文字块：用两三条细横杠模拟文字行。
                let text_cy = if above {
                    r.top() + 17.0
                } else {
                    r.bottom() - 17.0
                };
                if stems {
                    painter.line_segment(
                        [egui::pos2(x, cy), egui::pos2(x, text_cy)],
                        egui::Stroke::new(0.8, dim.gamma_multiply(0.8)),
                    );
                }
                if icons && !stems {
                    // 不会走到这里；保留结构清晰。
                }
                if icons {
                    let iy = if above { cy - 20.0 } else { cy + 20.0 };
                    let c = egui::pos2(x, iy);
                    painter.circle_filled(c, 9.0, egui::Color32::WHITE);
                    painter.circle_stroke(c, 9.0, egui::Stroke::new(1.4, accent));
                    painter.text(
                        c,
                        egui::Align2::CENTER_CENTER,
                        TL_ICONS_H[i],
                        egui::FontId::proportional(8.0),
                        accent,
                    );
                }
                let lines = 2;
                for k in 0..lines {
                    let w = if k == 0 { 30.0 } else { 24.0 };
                    let y = text_cy - 3.0
                        + k as f32 * 5.0
                        + if icons {
                            if above { 14.0 } else { -14.0 }
                        } else {
                            0.0
                        };
                    painter.rect_filled(
                        egui::Rect::from_center_size(egui::pos2(x, y), egui::vec2(w, 2.2)),
                        1.0,
                        dim.gamma_multiply(0.75),
                    );
                }
            }
        }
        TimelineOrientation::Vertical => {
            let cx = match template {
                TimelineTemplate::VerticalPlain => r.center().x - 12.0,
                _ => r.left() + r.width() * 0.42,
            };
            let y0 = r.top() + 14.0;
            let step = (r.height() - 28.0) / 2.0;
            let icons = matches!(
                template,
                TimelineTemplate::VerticalIcon | TimelineTemplate::VerticalImage
            );
            let images = matches!(template, TimelineTemplate::VerticalImage);
            painter.line_segment(
                [
                    egui::pos2(cx, y0 - 4.0),
                    egui::pos2(cx, y0 + step * 2.0 + 4.0),
                ],
                egui::Stroke::new(1.6, accent),
            );
            for i in 0..3 {
                let y = y0 + step * i as f32;
                let right = i % 2 == 0;
                painter.circle_filled(egui::pos2(cx, y), 4.0, accent);
                let text_x = if right { cx + 34.0 } else { cx - 34.0 };
                if matches!(template, TimelineTemplate::VerticalPlain) {
                    painter.text(
                        egui::pos2(text_x, y),
                        egui::Align2::CENTER_CENTER,
                        TL_YEARS_V[i],
                        egui::FontId::proportional(7.0),
                        fg,
                    );
                    // 另一侧放两行说明文字杠。
                    let ex = if right { cx - 36.0 } else { cx + 36.0 };
                    for k in 0..2 {
                        let w = if k == 0 { 36.0 } else { 28.0 };
                        painter.rect_filled(
                            egui::Rect::from_center_size(
                                egui::pos2(ex, y - 4.0 + k as f32 * 6.0),
                                egui::vec2(w, 2.5),
                            ),
                            1.0,
                            dim.gamma_multiply(0.75),
                        );
                    }
                } else if icons {
                    let side = if right { 1.0 } else { -1.0 };
                    let c = egui::pos2(cx + side * 22.0, y);
                    painter.line_segment(
                        [egui::pos2(cx, y), c],
                        egui::Stroke::new(0.9, dim.gamma_multiply(0.8)),
                    );
                    let (fill, stroke, label) = if images {
                        (dim.gamma_multiply(0.25), dim, "▧".to_string())
                    } else {
                        (egui::Color32::WHITE, accent, TL_ICONS_V[i].to_string())
                    };
                    painter.circle_filled(c, 10.0, fill);
                    painter.circle_stroke(c, 10.0, egui::Stroke::new(1.4, stroke));
                    painter.text(
                        c,
                        egui::Align2::CENTER_CENTER,
                        label,
                        egui::FontId::proportional(8.5),
                        if images { dim } else { accent },
                    );
                    // 文字在轴线另一侧。
                    let ex = cx - side * 40.0;
                    painter.line_segment(
                        [egui::pos2(cx, y), egui::pos2(ex + side * 24.0, y)],
                        egui::Stroke::new(0.9, dim.gamma_multiply(0.6)),
                    );
                    for k in 0..2 {
                        let w = if k == 0 { 40.0 } else { 30.0 };
                        painter.rect_filled(
                            egui::Rect::from_center_size(
                                egui::pos2(ex, y - 4.0 + k as f32 * 6.0),
                                egui::vec2(w, 2.5),
                            ),
                            1.0,
                            dim.gamma_multiply(0.75),
                        );
                    }
                } else {
                    // 分支垂直：横向支线连到文字，日期靠轴线。
                    let side = if right { 1.0 } else { -1.0 };
                    painter.line_segment(
                        [egui::pos2(cx, y), egui::pos2(cx + side * 20.0, y)],
                        egui::Stroke::new(1.0, dim.gamma_multiply(0.85)),
                    );
                    painter.text(
                        egui::pos2(cx + side * 31.0, y - 6.0),
                        egui::Align2::LEFT_CENTER,
                        TL_YEARS_V[i],
                        egui::FontId::proportional(6.5),
                        fg,
                    );
                    for k in 0..2 {
                        let w = if k == 0 { 38.0 } else { 28.0 };
                        painter.rect_filled(
                            egui::Rect::from_center_size(
                                egui::pos2(cx + side * 38.0, y + 4.0 + k as f32 * 5.0),
                                egui::vec2(w, 2.2),
                            ),
                            1.0,
                            dim.gamma_multiply(0.75),
                        );
                    }
                }
            }
        }
    }
}

impl ArchitectureDialog {
    /// 点击插入页「时间线」后弹出的模板选择弹窗。
    pub(crate) fn draw_timeline_modal(&mut self, ctx: &egui::Context) {
        let Some(mut state) = self.timeline_dialog.take() else {
            return;
        };
        let mut window_open = true;
        let mut confirm = false;
        let mut cancel = false;

        egui::Window::new("插入时间线")
            .id(egui::Id::NULL.with("markd_architecture_timeline"))
            .open(&mut window_open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .fixed_size(egui::vec2(660.0, 600.0))
            .show(ctx, |ui| {
                let accent = TL_ACCENT;
                let card_size = egui::vec2(302.0, 128.0);
                egui::ScrollArea::vertical()
                    .id_salt("arch_timeline_templates_scroll")
                    .max_height(470.0)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        for (heading, orientation) in [
                            ("水平时间线", TimelineOrientation::Horizontal),
                            ("垂直时间线", TimelineOrientation::Vertical),
                        ] {
                            ui.add_space(4.0);
                            ui.label(egui::RichText::new(heading).size(17.0).strong().color(
                                if ui.visuals().dark_mode {
                                    egui::Color32::from_rgb(230, 235, 245)
                                } else {
                                    egui::Color32::from_rgb(30, 41, 59)
                                },
                            ));
                            ui.add_space(4.0);
                            let templates = match orientation {
                                TimelineOrientation::Horizontal => TimelineTemplate::ALL_HORIZONTAL,
                                TimelineOrientation::Vertical => TimelineTemplate::ALL_VERTICAL,
                            };
                            egui::Grid::new(match orientation {
                                TimelineOrientation::Horizontal => "arch_timeline_h_grid",
                                TimelineOrientation::Vertical => "arch_timeline_v_grid",
                            })
                            .num_columns(2)
                            .spacing(egui::vec2(12.0, 12.0))
                            .show(ui, |ui| {
                                for (i, template) in templates.into_iter().enumerate() {
                                    let selected = state.selected == template;
                                    let (rect, response) =
                                        ui.allocate_exact_size(card_size, egui::Sense::click());
                                    if response.hovered() {
                                        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                                    }
                                    let dark = ui.visuals().dark_mode;
                                    let card_bg = if dark {
                                        egui::Color32::from_rgb(34, 39, 49)
                                    } else {
                                        egui::Color32::WHITE
                                    };
                                    let border = if selected {
                                        accent
                                    } else if response.hovered() {
                                        accent.gamma_multiply(0.65)
                                    } else if dark {
                                        egui::Color32::from_rgb(64, 72, 88)
                                    } else {
                                        egui::Color32::from_rgb(226, 232, 240)
                                    };
                                    let painter = ui.painter_at(rect);
                                    painter.rect_filled(rect, 8.0, card_bg);
                                    painter.rect_stroke(
                                        rect,
                                        8.0,
                                        egui::Stroke::new(if selected { 2.0 } else { 1.0 }, border),
                                        egui::StrokeKind::Inside,
                                    );
                                    let fg = if dark {
                                        egui::Color32::from_rgb(226, 232, 240)
                                    } else {
                                        TL_TEXT
                                    };
                                    let dim = if dark {
                                        egui::Color32::from_rgb(148, 163, 184)
                                    } else {
                                        egui::Color32::from_rgb(148, 163, 184)
                                    };
                                    paint_timeline_preview(
                                        &painter, rect, template, accent, fg, dim,
                                    );
                                    let response = response.on_hover_text(template.label());
                                    if response.clicked() {
                                        state.selected = template;
                                    }
                                    if response.double_clicked() {
                                        state.selected = template;
                                        confirm = true;
                                    }
                                    if i % 2 == 1 {
                                        ui.end_row();
                                    }
                                }
                            });
                            ui.add_space(10.0);
                        }
                    });

                ui.separator();
                ui.horizontal(|ui| {
                    ui.checkbox(&mut state.open_library, "同时打开时间线相关图库");
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .add(
                                egui::Button::new(egui::RichText::new("取消").color(
                                    if ui.visuals().dark_mode {
                                        egui::Color32::from_rgb(226, 232, 240)
                                    } else {
                                        egui::Color32::from_rgb(51, 65, 85)
                                    },
                                ))
                                .fill(if ui.visuals().dark_mode {
                                    egui::Color32::from_rgb(55, 61, 74)
                                } else {
                                    egui::Color32::from_rgb(241, 245, 249)
                                })
                                .min_size(egui::vec2(84.0, 32.0)),
                            )
                            .clicked()
                        {
                            cancel = true;
                        }
                        if ui
                            .add(
                                egui::Button::new(
                                    egui::RichText::new("确定")
                                        .strong()
                                        .color(egui::Color32::WHITE),
                                )
                                .fill(accent)
                                .min_size(egui::vec2(84.0, 32.0)),
                            )
                            .clicked()
                        {
                            confirm = true;
                        }
                    });
                });
            });

        if confirm {
            let template = state.selected;
            let open_library = state.open_library;
            self.insert_timeline_template(template);
            if open_library {
                self.library_open = true;
                self.library_force_smart_open = true;
            }
            self.timeline_dialog = None;
        } else if cancel || !window_open {
            self.timeline_dialog = None;
        } else {
            self.timeline_dialog = Some(state);
        }
    }

    /// 把选中的时间线模板放到画布上（整份模板已经是排好版的图，用户直接改文字即可）。
    pub(crate) fn insert_timeline_template(&mut self, template: TimelineTemplate) {
        self.canvas.push_history(&self.graph);
        self.graph = template.build_graph();
        self.canvas.clear_selection();
    }
}
