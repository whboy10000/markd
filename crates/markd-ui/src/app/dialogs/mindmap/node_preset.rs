use super::*;

/// 一个预设节点样式：填充、边框、文字色与线型组合。
#[derive(Clone, Copy)]
pub(crate) struct MindNodePreset {
    fill: u32,
    border: Option<u32>,
    border_width: f32,
    text: Option<u32>,
    dashed: bool,
}

/// 「预置主题风格」的 12 个节点样式，顺序与参考图一致。
pub(crate) const MIND_NODE_PRESETS: [MindNodePreset; 12] = [
    MindNodePreset {
        fill: 0x4F9BE8,
        border: None,
        border_width: 0.0,
        text: None,
        dashed: false,
    },
    MindNodePreset {
        fill: 0x4CAF7D,
        border: None,
        border_width: 0.0,
        text: None,
        dashed: false,
    },
    MindNodePreset {
        fill: 0x4A90E2,
        border: None,
        border_width: 0.0,
        text: None,
        dashed: false,
    },
    MindNodePreset {
        fill: 0xE8464A,
        border: None,
        border_width: 0.0,
        text: None,
        dashed: false,
    },
    MindNodePreset {
        fill: 0xFFFFFF,
        border: Some(0xF29A3F),
        border_width: 1.6,
        text: Some(0xE08A2E),
        dashed: false,
    },
    MindNodePreset {
        fill: 0xFFFFFF,
        border: Some(0xA9C8FF),
        border_width: 1.2,
        text: Some(0x6B9FE8),
        dashed: false,
    },
    MindNodePreset {
        fill: 0xB7C4D6,
        border: None,
        border_width: 0.0,
        text: Some(0xFFFFFF),
        dashed: false,
    },
    MindNodePreset {
        fill: 0xFFFFFF,
        border: Some(0x243A5E),
        border_width: 2.0,
        text: Some(0x243A5E),
        dashed: false,
    },
    MindNodePreset {
        fill: 0xC9D6E8,
        border: None,
        border_width: 0.0,
        text: Some(0x243A5E),
        dashed: false,
    },
    MindNodePreset {
        fill: 0x1E1E1E,
        border: None,
        border_width: 0.0,
        text: None,
        dashed: false,
    },
    MindNodePreset {
        fill: 0xFFFFFF,
        border: Some(0x1E1E1E),
        border_width: 1.4,
        text: Some(0x1E1E1E),
        dashed: true,
    },
    MindNodePreset {
        fill: 0xD9D9D9,
        border: None,
        border_width: 0.0,
        text: Some(0x333333),
        dashed: false,
    },
];

/// 自动取黑/白文字色。
pub(crate) fn contrast_text(bg: egui::Color32) -> egui::Color32 {
    let lum = (bg.r() as f32 * 0.299 + bg.g() as f32 * 0.587 + bg.b() as f32 * 0.114) / 255.0;
    if lum < 0.58 {
        egui::Color32::WHITE
    } else {
        egui::Color32::from_gray(32)
    }
}

/// 胶囊轮廓采样点，用于画虚线预览。
pub(crate) fn pill_outline(rect: egui::Rect) -> Vec<egui::Pos2> {
    let r = rect.height() / 2.0;
    let cy = rect.center().y;
    let mut pts = Vec::with_capacity(30);
    for i in 0..=12 {
        let a = -std::f32::consts::FRAC_PI_2 + std::f32::consts::PI * i as f32 / 12.0;
        pts.push(egui::pos2(rect.right() - r + r * a.cos(), cy + r * a.sin()));
    }
    for i in 0..=12 {
        let a = std::f32::consts::FRAC_PI_2 + std::f32::consts::PI * i as f32 / 12.0;
        pts.push(egui::pos2(rect.left() + r + r * a.cos(), cy + r * a.sin()));
    }
    pts.push(pts[0]);
    pts
}

pub(crate) fn preset_matches(
    style: &crate::render::MindStyle,
    idx: usize,
    p: &MindNodePreset,
) -> bool {
    style.node_style_of(idx).is_some_and(|node| {
        node.fill == color_of(p.fill)
            && node.border == p.border.map(color_of)
            && node.dashed == p.dashed
    })
}

pub(crate) fn apply_node_preset(
    style: &mut crate::render::MindStyle,
    idx: usize,
    p: &MindNodePreset,
) {
    style.set_node_style(
        idx,
        crate::render::MindNodeStyle {
            fill: color_of(p.fill),
            border: p.border.map(color_of),
            border_width: p.border_width,
            text_color: p.text.map(color_of),
            dashed: p.dashed,
        },
    );
}

/// 「节点样式」网格：4 列 × 3 行胶囊预览。
pub(crate) fn mind_node_preset_grid(
    ui: &mut egui::Ui,
    style: &mut crate::render::MindStyle,
    idx: usize,
    hex: &mut String,
    theme: &Theme,
) {
    ui.set_min_width(356.0);
    ui.label(egui::RichText::new("预置主题风格").strong());
    ui.add_space(4.0);
    egui::Grid::new("markd_mind_node_presets")
        .spacing([6.0, 6.0])
        .show(ui, |ui| {
            for (i, p) in MIND_NODE_PRESETS.iter().enumerate() {
                let (rect, resp) =
                    ui.allocate_exact_size(egui::vec2(80.0, 34.0), egui::Sense::click());
                let radius = rect.height() / 2.0;
                let fill = color_of(p.fill);
                let painter = ui.painter();
                painter.rect_filled(rect, radius, fill);
                if let Some(b) = p.border {
                    let stroke = egui::Stroke::new(p.border_width.max(1.0), color_of(b));
                    if p.dashed {
                        let pts = pill_outline(rect.shrink(1.0));
                        painter.extend(egui::Shape::dashed_line(&pts, stroke, 4.0, 3.0));
                    } else {
                        painter.rect_stroke(rect, radius, stroke, egui::StrokeKind::Inside);
                    }
                }
                if preset_matches(style, idx, p) {
                    painter.rect_stroke(
                        rect.expand(1.0),
                        radius + 1.0,
                        egui::Stroke::new(1.6, theme.accent),
                        egui::StrokeKind::Outside,
                    );
                }
                let text = p.text.map(color_of).unwrap_or_else(|| contrast_text(fill));
                painter.text(
                    rect.center(),
                    egui::Align2::CENTER_CENTER,
                    "主题",
                    egui::FontId::proportional(13.0),
                    text,
                );
                if resp.clicked() {
                    apply_node_preset(style, idx, p);
                    *hex = color_hex(color_of(p.fill));
                    ui.close();
                }
                if (i + 1) % 4 == 0 {
                    ui.end_row();
                }
            }
        });
}

/// 主题画廊卡片：白色底 + 迷你双侧思维导图。
pub(crate) fn paint_mind_theme_card(
    painter: &egui::Painter,
    rect: egui::Rect,
    kind: crate::render::MindThemeKind,
    selected: bool,
    theme: &Theme,
) {
    let card_bg = kind.canvas_bg().unwrap_or(egui::Color32::WHITE);
    painter.rect_filled(rect, 6.0, card_bg);
    painter.rect_stroke(
        rect,
        6.0,
        egui::Stroke::new(
            if selected { 2.0 } else { 1.0 },
            if selected { theme.accent } else { theme.border },
        ),
        egui::StrokeKind::Inside,
    );
    let c = rect.center();
    for i in 0..3 {
        let dy = (i as f32 - 1.0) * 15.0;
        for (side, color) in [
            (-1.0, kind.color(i + 1, theme.accent)),
            (1.0, kind.color(i + 4, theme.accent)),
        ] {
            let end = egui::pos2(c.x + side * 44.0, c.y + dy);
            painter.line_segment(
                [egui::pos2(c.x + side * 16.0, c.y), end],
                egui::Stroke::new(1.6, color),
            );
            let branch_rect = egui::Rect::from_center_size(end, egui::vec2(18.0, 7.0));
            painter.rect_filled(branch_rect, 2.0, color);
            if color.r() > 225 && color.g() > 225 && color.b() > 225 {
                painter.rect_stroke(
                    branch_rect,
                    2.0,
                    egui::Stroke::new(1.0, egui::Color32::from_gray(170)),
                    egui::StrokeKind::Inside,
                );
            }
        }
    }
    let root_fill = kind.color(0, theme.accent);
    let root_rect = egui::Rect::from_center_size(c, egui::vec2(34.0, 13.0));
    painter.rect_filled(root_rect, 3.0, root_fill);
    // 白色 / 极浅的中心节点在浅色卡片上要有一圈描边才看得见。
    if root_fill.r() > 225 && root_fill.g() > 225 && root_fill.b() > 225 {
        painter.rect_stroke(
            root_rect,
            3.0,
            egui::Stroke::new(1.0, egui::Color32::from_gray(140)),
            egui::StrokeKind::Inside,
        );
    }
}

/// 主题间距预设：分支水平/垂直、子级水平/垂直。
pub(crate) const SPACING_PRESETS: [(&str, [f32; 4]); 3] = [
    ("紧凑", [40.0, 18.0, 64.0, 26.0]),
    ("标准", [56.0, 26.0, 96.0, 36.0]),
    ("宽松", [80.0, 36.0, 128.0, 50.0]),
];

/// 当前间距匹配的预设名；都不匹配时显示「自定义」。
pub(crate) fn spacing_preset_name(style: &crate::render::MindStyle) -> &'static str {
    let gaps = [
        style.branch_gap_h,
        style.branch_gap_v,
        style.child_gap_h,
        style.child_gap_v,
    ];
    SPACING_PRESETS
        .iter()
        .find(|(_, preset)| {
            preset
                .iter()
                .zip(gaps.iter())
                .all(|(a, b)| (a - b).abs() < 0.5)
        })
        .map(|(name, _)| *name)
        .unwrap_or("自定义")
}

