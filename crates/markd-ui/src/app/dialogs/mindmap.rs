use super::*;

/// 字体颜色色板：按钮文字同时是 hover 提示与测试定位用的名字。
pub(super) const FONT_COLORS: [([u8; 3], &str); 12] = [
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
pub(super) fn font_color_text(rgb: [u8; 3]) -> Color32 {
    let lum = (rgb[0] as f32 * 0.299 + rgb[1] as f32 * 0.587 + rgb[2] as f32 * 0.114) / 255.0;
    if lum < 0.55 {
        Color32::WHITE
    } else {
        Color32::from_gray(24)
    }
}

/// 配色下拉左侧的六段色条。
pub(super) fn paint_mind_palette(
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

/// 配色下拉里的一行：勾选 + 六段色条 + 名称。
pub(super) fn mind_palette_row(
    ui: &mut egui::Ui,
    kind: MindThemeKind,
    selected: bool,
    theme: &Theme,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(
        egui::vec2(ui.available_width().clamp(180.0, 260.0), 27.0),
        egui::Sense::click(),
    );
    if resp.hovered() {
        ui.painter()
            .rect_filled(rect, 5.0, ui.visuals().widgets.hovered.weak_bg_fill);
    }
    if selected {
        ui.painter().text(
            egui::pos2(rect.left() + 8.0, rect.center().y),
            egui::Align2::CENTER_CENTER,
            "✓",
            egui::FontId::proportional(13.0),
            theme.accent,
        );
    }
    let strip = egui::Rect::from_min_size(
        egui::pos2(rect.left() + 26.0, rect.center().y - 7.0),
        egui::vec2(96.0, 14.0),
    );
    paint_mind_palette(ui.painter(), strip, kind);
    ui.painter().text(
        egui::pos2(rect.right() - 10.0, rect.center().y),
        egui::Align2::RIGHT_CENTER,
        kind.label(),
        egui::FontId::proportional(12.0),
        ui.visuals().text_color(),
    );
    resp
}

/// 形状选择网格：三列迷你图标，点选即套用。
pub(super) fn mind_shape_grid(ui: &mut egui::Ui, style: &mut crate::render::MindStyle, theme: &Theme) {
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

/// 节点背景色的系统色板（5 行 × 11 列），分组与参考图一致。
pub(super) const MIND_SYSTEM_COLORS: [[u32; 11]; 5] = [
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
pub(super) const MIND_STANDARD_COLORS: [u32; 11] = [
    0xFFFFFF, 0x7F7F7F, 0x000000, 0xE53935, 0xFB8C00, 0xFDD835, 0x7CB342, 0x00ACC1, 0x1E88E5,
    0x8E24AA, 0xD81B60,
];

pub(super) fn color_of(v: u32) -> egui::Color32 {
    egui::Color32::from_rgb((v >> 16) as u8, ((v >> 8) & 0xFF) as u8, (v & 0xFF) as u8)
}

pub(super) fn color_hex(c: egui::Color32) -> String {
    format!("{:02X}{:02X}{:02X}", c.r(), c.g(), c.b())
}

pub(super) fn parse_hex_color(s: &str) -> Option<egui::Color32> {
    let t = s.trim().trim_start_matches('#');
    if t.len() != 6 || !t.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    u32::from_str_radix(t, 16).ok().map(color_of)
}

pub(super) fn push_recent(list: &mut Vec<egui::Color32>, c: egui::Color32) {
    list.retain(|x| *x != c);
    list.insert(0, c);
    list.truncate(11);
}

pub(super) fn apply_fill(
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

pub(super) fn fill_swatch(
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

/// 节点背景色选择器：系统色 + 标准色 + 最近使用 + Hex + 更多颜色 + 填充类型。
pub(super) fn mind_color_picker(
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
        let mut c = style.fill.unwrap_or_else(|| color_of(0x337AC9));
        if egui::color_picker::color_picker_color32(ui, &mut c, egui::color_picker::Alpha::Opaque) {
            apply_fill(style, recent, hex, c);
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

/// 一个预设节点样式：填充、边框、文字色与线型组合。
#[derive(Clone, Copy)]
pub(super) struct MindNodePreset {
    fill: u32,
    border: Option<u32>,
    border_width: f32,
    text: Option<u32>,
    dashed: bool,
}

/// 「预置主题风格」的 12 个节点样式，顺序与参考图一致。
pub(super) const MIND_NODE_PRESETS: [MindNodePreset; 12] = [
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
pub(super) fn contrast_text(bg: egui::Color32) -> egui::Color32 {
    let lum = (bg.r() as f32 * 0.299 + bg.g() as f32 * 0.587 + bg.b() as f32 * 0.114) / 255.0;
    if lum < 0.58 {
        egui::Color32::WHITE
    } else {
        egui::Color32::from_gray(32)
    }
}

/// 胶囊轮廓采样点，用于画虚线预览。
pub(super) fn pill_outline(rect: egui::Rect) -> Vec<egui::Pos2> {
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

pub(super) fn preset_matches(style: &crate::render::MindStyle, p: &MindNodePreset) -> bool {
    style.fill == Some(color_of(p.fill))
        && style.border == p.border.map(color_of)
        && style.dashed == p.dashed
}

pub(super) fn apply_node_preset(style: &mut crate::render::MindStyle, p: &MindNodePreset) {
    style.fill = Some(color_of(p.fill));
    style.border = p.border.map(color_of);
    style.border_width = p.border_width;
    style.text_color = p.text.map(color_of);
    style.dashed = p.dashed;
}

/// 「节点样式」网格：4 列 × 3 行胶囊预览。
pub(super) fn mind_node_preset_grid(
    ui: &mut egui::Ui,
    style: &mut crate::render::MindStyle,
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
                if preset_matches(style, p) {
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
                    apply_node_preset(style, p);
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
pub(super) fn paint_mind_theme_card(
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

/// 骨架画廊分组：家族名 + (骨架, 方向, 卡片名)。
pub(super) const SKELETON_GROUPS: [(&str, &[(MindSkeleton, MindDir, &str)]); 7] = [
    (
        "思维导图(逻辑图)",
        &[
            (MindSkeleton::Logic, MindDir::Right, "向右"),
            (MindSkeleton::Logic, MindDir::Left, "向左"),
            (MindSkeleton::Logic, MindDir::Both, "双侧"),
            (MindSkeleton::LogicLine, MindDir::Right, "直线向右"),
            (MindSkeleton::LogicLine, MindDir::Left, "直线向左"),
            (MindSkeleton::LogicLine, MindDir::Both, "直线双侧"),
        ],
    ),
    (
        "树状图",
        &[
            (MindSkeleton::TreeRight, MindDir::Right, "向右"),
            (MindSkeleton::TreeLeft, MindDir::Right, "向左"),
            (MindSkeleton::TreeDown, MindDir::Right, "向下"),
            (MindSkeleton::TreeUp, MindDir::Right, "向上"),
            (MindSkeleton::TreeBoth, MindDir::Both, "双侧"),
            (MindSkeleton::TreeFan, MindDir::Right, "扇形"),
        ],
    ),
    (
        "时间轴",
        &[
            (MindSkeleton::TimelineDown, MindDir::Right, "向下"),
            (MindSkeleton::TimelineUp, MindDir::Right, "向上"),
            (MindSkeleton::TimelineRight, MindDir::Right, "向右"),
            (MindSkeleton::TimelineLeft, MindDir::Right, "向左"),
            (MindSkeleton::TimelineCenter, MindDir::Both, "居中"),
        ],
    ),
    (
        "组织结构图",
        &[
            (MindSkeleton::OrgDown, MindDir::Right, "向下"),
            (MindSkeleton::OrgUp, MindDir::Right, "向上"),
            (MindSkeleton::OrgRight, MindDir::Right, "向右"),
        ],
    ),
    (
        "鱼骨图",
        &[
            (MindSkeleton::FishboneRight, MindDir::Right, "向右"),
            (MindSkeleton::FishboneLeft, MindDir::Right, "向左"),
        ],
    ),
    (
        "树形表格",
        &[
            (MindSkeleton::TreeTableDown, MindDir::Right, "向下"),
            (MindSkeleton::TreeTableRight, MindDir::Right, "向右"),
        ],
    ),
    (
        "其他",
        &[
            (MindSkeleton::Radial, MindDir::Both, "中心放射"),
            (MindSkeleton::Network, MindDir::Both, "网络"),
            (MindSkeleton::Star, MindDir::Both, "星形"),
            (MindSkeleton::CenterMap, MindDir::Both, "中心导图"),
        ],
    ),
];

/// 骨架所属的家族名，显示在下拉框左侧。
pub(super) fn skeleton_family(s: MindSkeleton) -> &'static str {
    match s {
        MindSkeleton::Logic | MindSkeleton::LogicLine => "思维导图(逻辑图)",
        MindSkeleton::OrgDown
        | MindSkeleton::OrgUp
        | MindSkeleton::OrgRight
        | MindSkeleton::OrgLeft => "组织结构图",
        MindSkeleton::FishboneRight | MindSkeleton::FishboneLeft => "鱼骨图",
        MindSkeleton::TreeRight
        | MindSkeleton::TreeLeft
        | MindSkeleton::TreeDown
        | MindSkeleton::TreeUp
        | MindSkeleton::TreeBoth
        | MindSkeleton::TreeFan => "树状图",
        MindSkeleton::TimelineDown
        | MindSkeleton::TimelineUp
        | MindSkeleton::TimelineRight
        | MindSkeleton::TimelineLeft
        | MindSkeleton::TimelineCenter => "时间轴",
        MindSkeleton::BracketRight | MindSkeleton::BracketLeft => "括号图",
        MindSkeleton::TreeTableDown | MindSkeleton::TreeTableRight => "树形表格",
        MindSkeleton::Radial
        | MindSkeleton::Network
        | MindSkeleton::Star
        | MindSkeleton::CenterMap => "其他",
    }
}

/// 骨架画廊卡片：白底 + 迷你骨架示意，选中时描边用主题强调色。
pub(super) fn paint_mind_skeleton_card(
    painter: &egui::Painter,
    rect: egui::Rect,
    skeleton: MindSkeleton,
    dir: MindDir,
    name: &str,
    selected: bool,
    theme: &Theme,
) {
    painter.rect_filled(rect, 6.0, egui::Color32::WHITE);
    painter.rect_stroke(
        rect,
        6.0,
        egui::Stroke::new(
            if selected { 2.0 } else { 1.0 },
            if selected { theme.accent } else { theme.border },
        ),
        egui::StrokeKind::Inside,
    );
    let area = egui::Rect::from_min_max(
        rect.min + egui::vec2(8.0, 8.0),
        rect.max - egui::vec2(8.0, 16.0),
    );
    paint_mind_skeleton_glyph(painter, area, skeleton, dir, theme);
    painter.text(
        egui::pos2(rect.center().x, rect.bottom() - 9.0),
        egui::Align2::CENTER_CENTER,
        name,
        egui::FontId::proportional(10.0),
        theme.dim,
    );
}

/// 骨架缩略图本身（不含卡片底色和文字），下拉预览与画廊卡片共用。
pub(super) fn paint_mind_skeleton_glyph(
    painter: &egui::Painter,
    area: egui::Rect,
    skeleton: MindSkeleton,
    dir: MindDir,
    theme: &Theme,
) {
    let c = area.center();
    let ink = egui::Stroke::new(1.3, theme.dim);
    let node = |p: egui::Pos2, w: f32, h: f32, fill: egui::Color32| {
        painter.rect_filled(egui::Rect::from_center_size(p, egui::vec2(w, h)), 2.5, fill);
    };
    match skeleton {
        MindSkeleton::Logic | MindSkeleton::LogicLine | MindSkeleton::CenterMap
            if dir == MindDir::Both || skeleton == MindSkeleton::CenterMap =>
        {
            node(c, 22.0, 8.0, theme.accent);
            for dy in [-10.0, 10.0] {
                for sx in [-1.0, 1.0] {
                    let p = egui::pos2(c.x + sx * 29.0, c.y + dy);
                    painter.line_segment([c, p], ink);
                    node(p, 16.0, 6.0, theme.dim);
                }
            }
        }
        MindSkeleton::Logic
        | MindSkeleton::LogicLine
        | MindSkeleton::CenterMap
        | MindSkeleton::OrgRight
        | MindSkeleton::OrgLeft => {
            let left = dir == MindDir::Left || skeleton == MindSkeleton::OrgLeft;
            let root = egui::pos2(
                if left {
                    area.right() - 12.0
                } else {
                    area.left() + 12.0
                },
                c.y,
            );
            node(root, 22.0, 8.0, theme.accent);
            for dy in [-10.0, 10.0] {
                let p = egui::pos2(
                    if left {
                        area.left() + 12.0
                    } else {
                        area.right() - 12.0
                    },
                    c.y + dy,
                );
                painter.line_segment([root, p], ink);
                node(p, 16.0, 6.0, theme.dim);
            }
        }
        MindSkeleton::OrgDown | MindSkeleton::OrgUp => {
            let up = skeleton == MindSkeleton::OrgUp;
            let root = egui::pos2(
                c.x,
                if up {
                    area.bottom() - 6.0
                } else {
                    area.top() + 6.0
                },
            );
            node(root, 22.0, 8.0, theme.accent);
            for dx in [-18.0, 18.0] {
                let p = egui::pos2(
                    c.x + dx,
                    if up {
                        area.top() + 6.0
                    } else {
                        area.bottom() - 6.0
                    },
                );
                painter.line_segment([root, p], ink);
                node(p, 16.0, 6.0, theme.dim);
            }
        }
        MindSkeleton::TreeDown | MindSkeleton::TreeUp | MindSkeleton::TreeTableDown => {
            let up = skeleton == MindSkeleton::TreeUp;
            let root = egui::pos2(
                c.x,
                if up {
                    area.bottom() - 6.0
                } else {
                    area.top() + 6.0
                },
            );
            node(root, 22.0, 8.0, theme.accent);
            for dx in [-18.0, 18.0] {
                let p = egui::pos2(
                    c.x + dx,
                    if up {
                        area.top() + 6.0
                    } else {
                        area.bottom() - 6.0
                    },
                );
                let mid = (root.y + p.y) / 2.0;
                painter.line_segment([root, egui::pos2(root.x, mid)], ink);
                painter.line_segment([egui::pos2(root.x, mid), egui::pos2(p.x, mid)], ink);
                painter.line_segment([egui::pos2(p.x, mid), p], ink);
                node(p, 16.0, 6.0, theme.dim);
            }
        }
        MindSkeleton::TreeBoth => {
            node(c, 22.0, 8.0, theme.accent);
            for dx in [-26.0, 26.0] {
                for dy in [-10.0, 10.0] {
                    let p = egui::pos2(c.x + dx, c.y + dy);
                    painter.line_segment([c, p], ink);
                    node(p, 16.0, 6.0, theme.dim);
                }
            }
        }
        MindSkeleton::TreeFan => {
            let root = egui::pos2(area.left() + 12.0, c.y);
            node(root, 22.0, 8.0, theme.accent);
            for dy in [-12.0, 0.0, 12.0] {
                let p = egui::pos2(area.right() - 12.0, c.y + dy);
                painter.line_segment([root, p], ink);
                node(p, 16.0, 6.0, theme.dim);
            }
        }
        MindSkeleton::TreeRight | MindSkeleton::TreeLeft | MindSkeleton::TreeTableRight => {
            let left = skeleton == MindSkeleton::TreeLeft;
            let root = egui::pos2(
                if left {
                    area.right() - 12.0
                } else {
                    area.left() + 12.0
                },
                c.y,
            );
            node(root, 22.0, 8.0, theme.accent);
            for dy in [-10.0, 10.0] {
                let p = egui::pos2(
                    if left {
                        area.left() + 12.0
                    } else {
                        area.right() - 12.0
                    },
                    c.y + dy,
                );
                let mid = (root.x + p.x) / 2.0;
                painter.line_segment([root, egui::pos2(mid, root.y)], ink);
                painter.line_segment([egui::pos2(mid, root.y), egui::pos2(mid, p.y)], ink);
                painter.line_segment([egui::pos2(mid, p.y), p], ink);
                node(p, 16.0, 6.0, theme.dim);
            }
        }
        MindSkeleton::FishboneRight | MindSkeleton::FishboneLeft => {
            let left = skeleton == MindSkeleton::FishboneLeft;
            let root = egui::pos2(
                if left {
                    area.right() - 12.0
                } else {
                    area.left() + 12.0
                },
                c.y,
            );
            node(root, 22.0, 8.0, theme.accent);
            let spine_end = egui::pos2(
                if left {
                    area.left() + 18.0
                } else {
                    area.right() - 18.0
                },
                c.y,
            );
            painter.line_segment([root, spine_end], ink);
            for dy in [-9.0, 9.0] {
                let p = egui::pos2(
                    if left {
                        area.left() + 12.0
                    } else {
                        area.right() - 12.0
                    },
                    c.y + dy,
                );
                painter.line_segment([spine_end, p], ink);
                node(p, 16.0, 6.0, theme.dim);
            }
        }
        MindSkeleton::TimelineDown | MindSkeleton::TimelineUp => {
            let up = skeleton == MindSkeleton::TimelineUp;
            let root = egui::pos2(
                c.x,
                if up {
                    area.bottom() - 6.0
                } else {
                    area.top() + 6.0
                },
            );
            let end = egui::pos2(
                c.x,
                if up {
                    area.top() + 6.0
                } else {
                    area.bottom() - 6.0
                },
            );
            painter.line_segment([root, end], ink);
            for t in [0.0_f32, 0.55, 1.0] {
                let p = egui::pos2(c.x, root.y + (end.y - root.y) * t);
                painter.circle_filled(p, 2.0, theme.accent);
            }
            node(root, 22.0, 8.0, theme.accent);
        }
        MindSkeleton::TimelineRight | MindSkeleton::TimelineLeft | MindSkeleton::TimelineCenter => {
            let left = skeleton == MindSkeleton::TimelineLeft;
            let (start, end) = if skeleton == MindSkeleton::TimelineCenter {
                (
                    egui::pos2(area.left() + 12.0, c.y),
                    egui::pos2(area.right() - 12.0, c.y),
                )
            } else if left {
                (
                    egui::pos2(area.right() - 12.0, c.y),
                    egui::pos2(area.left() + 12.0, c.y),
                )
            } else {
                (
                    egui::pos2(area.left() + 12.0, c.y),
                    egui::pos2(area.right() - 12.0, c.y),
                )
            };
            painter.line_segment([start, end], ink);
            for t in [0.0_f32, 0.5, 1.0] {
                painter.circle_filled(
                    egui::pos2(start.x + (end.x - start.x) * t, c.y),
                    2.0,
                    theme.accent,
                );
            }
        }
        MindSkeleton::Radial | MindSkeleton::Network | MindSkeleton::Star => {
            node(c, 20.0, 8.0, theme.accent);
            let n = if skeleton == MindSkeleton::Star { 4 } else { 6 };
            let radius = if skeleton == MindSkeleton::Network {
                28.0
            } else {
                26.0
            };
            for k in 0..n {
                let a = std::f32::consts::TAU * k as f32 / n as f32 - std::f32::consts::FRAC_PI_2;
                let p = egui::pos2(c.x + a.cos() * radius, c.y + a.sin() * radius);
                painter.line_segment([c, p], ink);
                node(p, 16.0, 6.0, theme.dim);
            }
        }
        MindSkeleton::BracketRight | MindSkeleton::BracketLeft => {
            let left = skeleton == MindSkeleton::BracketLeft;
            let root = egui::pos2(
                if left {
                    area.right() - 12.0
                } else {
                    area.left() + 12.0
                },
                c.y,
            );
            node(root, 22.0, 8.0, theme.accent);
            let spine_x = c.x + if left { -8.0 } else { 8.0 };
            painter.line_segment([root, egui::pos2(spine_x, root.y)], ink);
            let top = c.y - 12.0;
            let bottom = c.y + 12.0;
            painter.line_segment([egui::pos2(spine_x, top), egui::pos2(spine_x, bottom)], ink);
            for y in [top, bottom] {
                let p = egui::pos2(
                    if left {
                        area.left() + 12.0
                    } else {
                        area.right() - 12.0
                    },
                    y,
                );
                painter.line_segment([egui::pos2(spine_x, y), p], ink);
                node(p, 16.0, 6.0, theme.dim);
            }
        }
    }
}

/// 思维导图工具卡：与主编辑器工具条同尺寸、同版式——上方图标、下方文字。
/// 用于需要「选中 / 禁用」状态的开关型功能。
pub(super) fn mind_tool_toggle(
    ui: &mut egui::Ui,
    icon: &str,
    label: &str,
    selected: bool,
    enabled: bool,
    hover: &str,
    theme: &Theme,
) -> egui::Response {
    let sense = if enabled {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(56.7, 64.3), sense);
    if ui.is_rect_visible(rect) {
        let bg = if selected {
            theme.accent.gamma_multiply(0.14)
        } else if enabled && resp.hovered() {
            ui.visuals().widgets.hovered.weak_bg_fill
        } else {
            ui.visuals().widgets.inactive.weak_bg_fill
        };
        let fg = if !enabled {
            theme.dim.gamma_multiply(0.55)
        } else if selected {
            theme.accent
        } else {
            ui.visuals().text_color()
        };
        let painter = ui.painter();
        painter.rect_filled(rect, egui::CornerRadius::same(7), bg);
        if selected {
            painter.rect_stroke(
                rect,
                egui::CornerRadius::same(7),
                egui::Stroke::new(1.2, theme.accent),
                egui::StrokeKind::Inside,
            );
        }
        let icon_rect = egui::Rect::from_min_max(
            rect.min,
            egui::pos2(rect.max.x, rect.top() + rect.height() * 0.56),
        );
        super::paint::toolbar_icon(painter, icon_rect, fg, icon);
        painter.text(
            egui::pos2(rect.center().x, rect.top() + rect.height() * 0.79),
            egui::Align2::CENTER_CENTER,
            label,
            egui::FontId::proportional(10.5),
            fg,
        );
    }
    if enabled {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(hover)
    } else {
        resp
    }
}

