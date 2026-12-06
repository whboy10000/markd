//! 各功能弹窗：查找、命令面板、设置、关于、文件操作确认等。

use super::*;
use crate::render::{MindDir, MindShape, MindSkeleton, MindThemeKind};

/// 字体颜色色板：按钮文字同时是 hover 提示与测试定位用的名字。
const FONT_COLORS: [([u8; 3], &str); 12] = [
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
fn font_color_text(rgb: [u8; 3]) -> Color32 {
    let lum = (rgb[0] as f32 * 0.299 + rgb[1] as f32 * 0.587 + rgb[2] as f32 * 0.114) / 255.0;
    if lum < 0.55 {
        Color32::WHITE
    } else {
        Color32::from_gray(24)
    }
}

/// 配色下拉左侧的六段色条。
fn paint_mind_palette(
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
fn mind_palette_row(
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
fn mind_shape_grid(ui: &mut egui::Ui, style: &mut crate::render::MindStyle, theme: &Theme) {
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
const MIND_SYSTEM_COLORS: [[u32; 11]; 5] = [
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
const MIND_STANDARD_COLORS: [u32; 11] = [
    0xFFFFFF, 0x7F7F7F, 0x000000, 0xE53935, 0xFB8C00, 0xFDD835, 0x7CB342, 0x00ACC1, 0x1E88E5,
    0x8E24AA, 0xD81B60,
];

fn color_of(v: u32) -> egui::Color32 {
    egui::Color32::from_rgb((v >> 16) as u8, ((v >> 8) & 0xFF) as u8, (v & 0xFF) as u8)
}

fn color_hex(c: egui::Color32) -> String {
    format!("{:02X}{:02X}{:02X}", c.r(), c.g(), c.b())
}

fn parse_hex_color(s: &str) -> Option<egui::Color32> {
    let t = s.trim().trim_start_matches('#');
    if t.len() != 6 || !t.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    u32::from_str_radix(t, 16).ok().map(color_of)
}

fn push_recent(list: &mut Vec<egui::Color32>, c: egui::Color32) {
    list.retain(|x| *x != c);
    list.insert(0, c);
    list.truncate(11);
}

fn apply_fill(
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

fn fill_swatch(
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
fn mind_color_picker(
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
struct MindNodePreset {
    fill: u32,
    border: Option<u32>,
    border_width: f32,
    text: Option<u32>,
    dashed: bool,
}

/// 「预置主题风格」的 12 个节点样式，顺序与参考图一致。
const MIND_NODE_PRESETS: [MindNodePreset; 12] = [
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
fn contrast_text(bg: egui::Color32) -> egui::Color32 {
    let lum = (bg.r() as f32 * 0.299 + bg.g() as f32 * 0.587 + bg.b() as f32 * 0.114) / 255.0;
    if lum < 0.58 {
        egui::Color32::WHITE
    } else {
        egui::Color32::from_gray(32)
    }
}

/// 胶囊轮廓采样点，用于画虚线预览。
fn pill_outline(rect: egui::Rect) -> Vec<egui::Pos2> {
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

fn preset_matches(style: &crate::render::MindStyle, p: &MindNodePreset) -> bool {
    style.fill == Some(color_of(p.fill))
        && style.border == p.border.map(color_of)
        && style.dashed == p.dashed
}

fn apply_node_preset(style: &mut crate::render::MindStyle, p: &MindNodePreset) {
    style.fill = Some(color_of(p.fill));
    style.border = p.border.map(color_of);
    style.border_width = p.border_width;
    style.text_color = p.text.map(color_of);
    style.dashed = p.dashed;
}

/// 「节点样式」网格：4 列 × 3 行胶囊预览。
fn mind_node_preset_grid(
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
fn paint_mind_theme_card(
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
const SKELETON_GROUPS: [(&str, &[(MindSkeleton, MindDir, &str)]); 7] = [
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
fn skeleton_family(s: MindSkeleton) -> &'static str {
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
fn paint_mind_skeleton_card(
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
fn paint_mind_skeleton_glyph(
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
fn mind_tool_toggle(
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

impl MarkdApp {
    pub(super) fn windows(&mut self, ctx: &egui::Context) {
        // 只有快速打开面板真的打开时才扫盘。之前每帧都算一次，
        // 工作区在桌面上时要遍历整个目录，CPU 直接被这一个调用吃满。
        let files = if self.palette.open {
            self.quick_open_files()
        } else {
            Vec::new()
        };
        if let Some(cmd) = self.palette.show(ctx, &files) {
            self.execute(cmd, ctx);
        }
        if let Some((path, line)) = self.search.show(ctx, self.root.as_deref()) {
            self.open_file(path);
            self.editor.active = line.min(self.doc.blocks.len().saturating_sub(1));
        }
        if let Some(name) = self.graph.show(ctx, &self.link_docs, &self.theme) {
            if let Some(p) = self.files().into_iter().find(|p| {
                p.file_stem()
                    .map(|s| s.to_string_lossy() == name)
                    .unwrap_or(false)
            }) {
                self.open_file(p);
            }
        }
        if let Some(content) = self.snapshots.show(ctx) {
            self.doc.record();
            self.doc.set_source(&content);
            self.on_changed();
            self.status = "已恢复到所选版本".to_string();
        }
        self.stats.show(ctx, &self.stats_cache, &self.theme);

        if let Some(kind) = self.menu {
            let title = match kind {
                MenuKind::File => "文件",
                MenuKind::Edit => "编辑",
                MenuKind::Paragraph => "段落",
                MenuKind::Format => "格式",
                MenuKind::View => "视图",
                MenuKind::Theme => "主题",
                MenuKind::Window => "窗口",
                MenuKind::Help => "帮助",
            };
            let guard = self.menu_guard;
            self.menu_guard = false;
            let mut chosen: Option<Command> = None;
            let mut dismiss = false;
            let mut open = true;
            let window_resp = egui::Window::new(title)
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .default_pos(egui::pos2(16.0, 64.0))
                .show(ctx, |ui| {
                    if matches!(kind, MenuKind::File | MenuKind::Paragraph) {
                        // 文件 / 段落条目较多，超出高度时内部滚动。
                        egui::ScrollArea::vertical()
                            .max_height(480.0)
                            .show(ui, |ui| {
                                for c in menu_commands(kind) {
                                    if ui.button(c.label()).clicked() {
                                        chosen = Some(c);
                                    }
                                }
                            });
                    } else {
                        for c in menu_commands(kind) {
                            if ui.button(c.label()).clicked() {
                                chosen = Some(c);
                            }
                        }
                    }
                    if kind == MenuKind::Theme {
                        ui.separator();
                        for t in ThemeKind::ALL {
                            if ui.button(t.name()).clicked() {
                                self.config.set_theme(t);
                                self.rebuild_theme();
                                self.config.save();
                                dismiss = true;
                            }
                        }
                    }
                });
            if !open {
                dismiss = true;
            }
            // 打开或切换菜单的那一帧跳过，避免标题按钮的点击被当成「点击外部」。
            if !guard {
                if let Some(inner) = window_resp {
                    if inner.response.clicked_elsewhere() {
                        dismiss = true;
                    }
                }
            }
            if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                dismiss = true;
            }
            if let Some(c) = chosen {
                self.execute(c, ctx);
                dismiss = true;
            }
            if dismiss {
                self.menu = None;
            }
        }

        if self.about {
            egui::Window::new("关于 Markd")
                .open(&mut self.about)
                .collapsible(false)
                .show(ctx, |ui| {
                    ui.label(RichText::new("Markd").heading());
                    ui.label("纯 Rust + egui 从零构建的 Markdown 编辑器");
                    ui.label("自研 AST 解析、块级实时渲染、代码高亮与流程图绘制");
                    ui.separator();
                    ui.label("特色：版本快照、命令面板、全文搜索、双向链接、写作统计");
                    ui.label(RichText::new("本作品为从零实现的独立 Markdown 编辑器").small());
                });
        }

        let (settings_changed, settings_reset) =
            self.settings.show(ctx, &self.theme, &mut self.config);
        if settings_reset {
            self.config = Config::default();
            self.apply_config(ctx);
            self.config.save();
        } else if settings_changed {
            self.apply_config(ctx);
            self.config.save();
        }

        // ---------------- 文件树右键菜单 ----------------
        if let Some((target, pos)) = self.ctx_menu.clone() {
            #[derive(PartialEq)]
            enum FileMenuAction {
                Open,
                CopyPath,
                CopyRelative,
                CopyFile,
                CutFile,
                Paste,
                Rename,
                Delete,
                Reveal,
                NewFile,
                NewDir,
            }
            let mut chosen: Option<FileMenuAction> = None;
            let is_dir = target.is_dir();
            let reveal_label = if cfg!(target_os = "macos") {
                "在 Finder 中显示"
            } else {
                "在文件管理器中显示"
            };
            let area = egui::Area::new(egui::Id::unique("file_ctx_menu"))
                .fixed_pos(pos)
                .order(egui::Order::Foreground)
                .show(ctx, |ui| {
                    egui::Frame::new()
                        .fill(self.theme.panel)
                        .stroke(egui::Stroke::new(1.0, self.theme.border))
                        .corner_radius(6.0)
                        .inner_margin(6.0)
                        .show(ui, |ui| {
                            ui.set_min_width(170.0);
                            ui.style_mut().interaction.selectable_labels = false;
                            ui.style_mut().spacing.item_spacing.y = 2.0;
                            if !is_dir
                                && ui
                                    .add(
                                        egui::Button::new("打开")
                                            .frame(false)
                                            .min_size(egui::vec2(158.0, 20.0)),
                                    )
                                    .clicked()
                            {
                                chosen = Some(FileMenuAction::Open);
                            }
                            if ui
                                .add(
                                    egui::Button::new("复制路径")
                                        .frame(false)
                                        .min_size(egui::vec2(158.0, 20.0)),
                                )
                                .clicked()
                            {
                                chosen = Some(FileMenuAction::CopyPath);
                            }
                            if ui
                                .add(
                                    egui::Button::new("复制相对路径")
                                        .frame(false)
                                        .min_size(egui::vec2(158.0, 20.0)),
                                )
                                .clicked()
                            {
                                chosen = Some(FileMenuAction::CopyRelative);
                            }
                            ui.separator();
                            if ui
                                .add(
                                    egui::Button::new("复制")
                                        .frame(false)
                                        .min_size(egui::vec2(158.0, 20.0)),
                                )
                                .clicked()
                            {
                                chosen = Some(FileMenuAction::CopyFile);
                            }
                            if ui
                                .add(
                                    egui::Button::new("剪切")
                                        .frame(false)
                                        .min_size(egui::vec2(158.0, 20.0)),
                                )
                                .clicked()
                            {
                                chosen = Some(FileMenuAction::CutFile);
                            }
                            let paste_enabled = self.file_clipboard.is_some();
                            if ui
                                .add_enabled(
                                    paste_enabled,
                                    egui::Button::new("粘贴")
                                        .frame(false)
                                        .min_size(egui::vec2(158.0, 20.0)),
                                )
                                .clicked()
                            {
                                chosen = Some(FileMenuAction::Paste);
                            }
                            ui.separator();
                            if ui
                                .add(
                                    egui::Button::new("重命名")
                                        .frame(false)
                                        .min_size(egui::vec2(158.0, 20.0)),
                                )
                                .clicked()
                            {
                                chosen = Some(FileMenuAction::Rename);
                            }
                            if ui
                                .add(
                                    egui::Button::new("删除")
                                        .frame(false)
                                        .min_size(egui::vec2(158.0, 20.0)),
                                )
                                .clicked()
                            {
                                chosen = Some(FileMenuAction::Delete);
                            }
                            ui.separator();
                            if ui
                                .add(
                                    egui::Button::new("新建文件")
                                        .frame(false)
                                        .min_size(egui::vec2(158.0, 20.0)),
                                )
                                .clicked()
                            {
                                chosen = Some(FileMenuAction::NewFile);
                            }
                            if ui
                                .add(
                                    egui::Button::new("新建文件夹")
                                        .frame(false)
                                        .min_size(egui::vec2(158.0, 20.0)),
                                )
                                .clicked()
                            {
                                chosen = Some(FileMenuAction::NewDir);
                            }
                            ui.separator();
                            if ui
                                .add(
                                    egui::Button::new(reveal_label)
                                        .frame(false)
                                        .min_size(egui::vec2(158.0, 20.0)),
                                )
                                .clicked()
                            {
                                chosen = Some(FileMenuAction::Reveal);
                            }
                        });
                });
            // 点在菜单外面：收起菜单。
            let clicked_outside = ctx.input(|i| i.pointer.primary_clicked())
                && !area
                    .response
                    .rect
                    .contains(ctx.input(|i| i.pointer.interact_pos().unwrap_or(egui::Pos2::ZERO)));
            if chosen.is_some() || clicked_outside {
                self.ctx_menu = None;
            }
            if let Some(act) = chosen {
                match act {
                    FileMenuAction::Open => {
                        if target.is_file() {
                            self.open_file(target.clone());
                        }
                    }
                    FileMenuAction::CopyPath => self.copy_file_path(&target, false, ctx),
                    FileMenuAction::CopyRelative => self.copy_file_path(&target, true, ctx),
                    FileMenuAction::CopyFile => {
                        self.file_clipboard = Some((target.clone(), false));
                        self.status = "已复制文件".to_string();
                    }
                    FileMenuAction::CutFile => {
                        self.file_clipboard = Some((target.clone(), true));
                        self.status = "已剪切文件".to_string();
                    }
                    FileMenuAction::Paste => {
                        let dest = if is_dir {
                            target.clone()
                        } else {
                            target
                                .parent()
                                .map(|p| p.to_path_buf())
                                .unwrap_or_else(|| target.clone())
                        };
                        self.fs_paste(&dest);
                    }
                    FileMenuAction::Rename => {
                        let name = target
                            .file_name()
                            .map(|n| n.to_string_lossy().to_string())
                            .unwrap_or_default();
                        self.rename_dialog = Some((target.clone(), name));
                    }
                    FileMenuAction::Delete => {
                        self.delete_confirm = Some(target.clone());
                    }
                    FileMenuAction::Reveal => self.reveal_in_system(&target),
                    FileMenuAction::NewFile => {
                        let dir = if is_dir {
                            target.clone()
                        } else {
                            target
                                .parent()
                                .map(|p| p.to_path_buf())
                                .unwrap_or_else(|| target.clone())
                        };
                        self.new_dialog = Some((dir, false, String::new()));
                    }
                    FileMenuAction::NewDir => {
                        let dir = if is_dir {
                            target.clone()
                        } else {
                            target
                                .parent()
                                .map(|p| p.to_path_buf())
                                .unwrap_or_else(|| target.clone())
                        };
                        self.new_dialog = Some((dir, true, String::new()));
                    }
                }
            }
        }

        // ---------------- 重命名 / 删除确认 / 新建 对话框 ----------------
        if let Some((target, _)) = self.rename_dialog.clone() {
            let mut open = true;
            let mut confirm = false;
            let mut cancel = false;
            let mut input = std::mem::take(&mut self.rename_dialog)
                .map(|(_, b)| b)
                .unwrap_or_default();
            egui::Window::new("重命名")
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.label(format!("原路径：{}", target.display()));
                    ui.text_edit_singleline(&mut input);
                    ui.horizontal(|ui| {
                        if ui.button("确定").clicked() {
                            confirm = true;
                        }
                        if ui.button("取消").clicked() {
                            cancel = true;
                        }
                    });
                });
            if cancel {
                open = false;
            }
            if confirm {
                self.fs_rename(&target, &input);
                self.rename_dialog = None;
            } else if open {
                self.rename_dialog = Some((target, input));
            } else {
                self.rename_dialog = None;
            }
        }

        if let Some(target) = self.delete_confirm.clone() {
            let mut open = true;
            let mut confirm = false;
            let mut cancel = false;
            egui::Window::new("删除")
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.label(format!("确定要删除 {} 吗？", target.display()));
                    ui.label(
                        RichText::new("此操作不可撤销。")
                            .small()
                            .color(self.theme.dim),
                    );
                    ui.horizontal(|ui| {
                        if ui.button("删除").clicked() {
                            confirm = true;
                        }
                        if ui.button("取消").clicked() {
                            cancel = true;
                        }
                    });
                });
            if cancel {
                open = false;
            }
            if confirm {
                self.fs_delete(&target);
                self.delete_confirm = None;
            } else if !open {
                self.delete_confirm = None;
            }
        }

        if let Some((dir, is_dir, _)) = self.new_dialog.clone() {
            let mut open = true;
            let mut confirm = false;
            let mut cancel = false;
            let mut input = std::mem::take(&mut self.new_dialog)
                .map(|(_, _, b)| b)
                .unwrap_or_default();
            let win_title = if is_dir {
                "新建文件夹"
            } else {
                "新建文件"
            };
            egui::Window::new(win_title)
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.label(format!("位置：{}", dir.display()));
                    ui.text_edit_singleline(&mut input);
                    ui.horizontal(|ui| {
                        if ui.button("确定").clicked() {
                            confirm = true;
                        }
                        if ui.button("取消").clicked() {
                            cancel = true;
                        }
                    });
                });
            if cancel {
                open = false;
            }
            if confirm {
                self.fs_new(&dir, is_dir, &input);
                self.new_dialog = None;
            } else if open {
                self.new_dialog = Some((dir, is_dir, input));
            } else {
                self.new_dialog = None;
            }
        }

        if self.workspace_dialog {
            let mut input = std::mem::take(&mut self.workspace_input);
            let mut open = self.workspace_dialog;
            let mut cancel = false;
            let mut confirm = false;
            let mut pick = false;
            egui::Window::new("打开工作区")
                .open(&mut open)
                .collapsible(false)
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.label("工作区文件夹路径：");
                    ui.horizontal(|ui| {
                        ui.text_edit_singleline(&mut input);
                        if ui
                            .button("选择…")
                            .on_hover_cursor(egui::CursorIcon::Default)
                            .clicked()
                        {
                            pick = true;
                        }
                    });
                    ui.horizontal(|ui| {
                        if ui.button("打开").clicked() {
                            confirm = true;
                        }
                        if ui.button("取消").clicked() {
                            cancel = true;
                        }
                    });
                });
            // 原生对话框在 UI 闭包结束后调用，避免阻塞 egui 的构建过程。
            if pick {
                if let Some(p) = rfd::FileDialog::new()
                    .set_title("选择工作区文件夹")
                    .pick_folder()
                {
                    input = p.to_string_lossy().to_string();
                }
            }
            if cancel {
                open = false;
            }
            self.workspace_input = input.clone();
            self.workspace_dialog = open;
            if confirm {
                self.set_workspace(PathBuf::from(input.trim()));
                self.workspace_dialog = false;
            }
        }

        // 文档内查找/替换：命中的块滚到视野里，并把命中的文字选中（像 Typora 那样）。
        let fr = self.find.show(ctx, &mut self.doc, &self.theme);
        if let Some(h) = fr.jump {
            self.editor.active = h.block;
            self.editor.scroll_req = Some(h.block);
            self.editor.scroll_top = false;
            if let Some((a, b)) = self.find.hit_chars(&self.doc, h) {
                self.editor.select_req = Some((h.block, a, b));
            }
        }
        if fr.changed {
            self.on_changed();
        }

        if self.exit_dialog {
            self.exit_confirm(ctx);
        }

        if self.link_dialog.open {
            let mut open = true;
            let mut insert = false;
            let mut cancel = false;
            egui::Window::new("插入链接")
                .collapsible(false)
                .resizable(false)
                .open(&mut open)
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.label("链接地址");
                    let url_resp = ui.add(
                        egui::TextEdit::singleline(&mut self.link_dialog.url)
                            .hint_text("粘贴链接，如 https://example.com")
                            .desired_width(380.0),
                    );
                    if self.link_dialog.focus_url {
                        url_resp.request_focus();
                        self.link_dialog.focus_url = false;
                    }
                    if url_resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        insert = true;
                    }
                    ui.add_space(6.0);
                    ui.label("显示文字（留空则直接显示链接地址）");
                    let text_resp = ui.add(
                        egui::TextEdit::singleline(&mut self.link_dialog.text)
                            .hint_text("默认使用选中的文字")
                            .desired_width(380.0),
                    );
                    if text_resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        insert = true;
                    }
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui.button("插入").clicked() {
                            insert = true;
                        }
                        if ui.button("取消").clicked() {
                            cancel = true;
                        }
                    });
                });
            if insert {
                self.confirm_link_dialog();
            }
            if cancel || !open {
                self.link_dialog.open = false;
            }
        }

        if self.anchor_dialog.open {
            // 列表按需加载：打开弹窗、切目标文件时重算一次（弹窗一开就不再编辑正文）。
            if !self.anchor_dialog.loaded
                || self.anchor_dialog.loaded_file != self.anchor_dialog.file
            {
                self.load_anchor_targets();
            }
            let mut open = true;
            let mut insert = false;
            let mut cancel = false;
            let mut pick: Option<usize> = None;
            // 先把要画的行拷出来：画的时候要改 picked，不能一直借着 anchors。
            let rows: Vec<(usize, u8, String)> = self
                .anchor_dialog
                .anchors
                .iter()
                .enumerate()
                .map(|(i, a)| (i, a.level, a.label()))
                .collect();
            let current_file = self.anchor_dialog.file.clone();
            let base = self
                .doc
                .path
                .as_deref()
                .and_then(|p| p.parent())
                .map(|p| p.to_path_buf());
            // 文件列表在 `load_anchor_targets` 里扫过一次，这里直接用（别每帧扫盘）。
            let files = self.anchor_dialog.files.clone();
            egui::Window::new("插入锚点")
                .collapsible(false)
                .resizable(false)
                .open(&mut open)
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.set_max_width(460.0);
                    ui.label(
                        "跳到哪个位置：选一个标题，或自己起一个锚点名。生成的是通用的 Markdown 链接，\
                         GitHub / Typora / VS Code 都能跳。",
                    );
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.label("目标");
                        let cur = match &current_file {
                            None => "本文档".to_string(),
                            Some(p) => {
                                let name = match &base {
                                    Some(dir) => crate::image_insert::relative_to(dir, p),
                                    None => p.to_string_lossy().to_string(),
                                };
                                format!("其它文件：{name}")
                            }
                        };
                        egui::ComboBox::from_id_salt("anchor_target_file")
                            .selected_text(cur)
                            .width(300.0)
                            .show_ui(ui, |ui| {
                                if ui
                                    .selectable_label(current_file.is_none(), "本文档")
                                    .clicked()
                                {
                                    self.anchor_dialog.file = None;
                                }
                                for (p, name) in &files {
                                    let on = current_file.as_deref() == Some(p.as_path());
                                    if ui.selectable_label(on, name).clicked() {
                                        self.anchor_dialog.file = Some(p.clone());
                                    }
                                }
                                if files.is_empty() {
                                    ui.label(
                                        egui::RichText::new("（工作区里没有其它 Markdown 文件）")
                                            .weak(),
                                    );
                                }
                            });
                    });
                    ui.add_space(6.0);
                    ui.label("目标标题");
                    let picked = self.anchor_dialog.picked;
                    egui::Frame::new()
                        .fill(ui.visuals().extreme_bg_color)
                        .stroke(ui.visuals().widgets.noninteractive.bg_stroke)
                        .corner_radius(4.0)
                        .inner_margin(4.0)
                        .show(ui, |ui| {
                            egui::ScrollArea::vertical()
                                .max_height(190.0)
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    if rows.is_empty() {
                                        ui.label(
                                            egui::RichText::new(
                                                "这一份里没有标题，也没有 <a id> 锚点；\
                                                 可以直接用下面的自定义锚点名",
                                            )
                                            .weak(),
                                        );
                                    }
                                    for (i, level, label) in &rows {
                                        ui.horizontal(|ui| {
                                            ui.add_space((*level).saturating_sub(1) as f32 * 12.0);
                                            if ui.selectable_label(picked == Some(*i), label).clicked()
                                            {
                                                pick = Some(*i);
                                            }
                                        });
                                    }
                                });
                        });
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        ui.label("自定义锚点");
                        let resp = ui.add(
                            egui::TextEdit::singleline(&mut self.anchor_dialog.custom)
                                .hint_text("留空则用上面选中的标题；填了优先用它")
                                .desired_width(240.0),
                        );
                        if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                            insert = true;
                        }
                    });
                    ui.horizontal(|ui| {
                        let can_node = current_file.is_none();
                        ui.add_enabled_ui(can_node, |ui| {
                            ui.checkbox(
                                &mut self.anchor_dialog.insert_node,
                                "同时在光标处写 <a id=\"…\"></a> 节点",
                            )
                            .on_hover_text(
                                "勾上会在这篇文档光标处写一个锚点节点，别处链接就能用这个名字跳过来",
                            );
                        });
                    });
                    ui.add_space(4.0);
                    ui.label("显示文字（留空用标题原文）");
                    let text_resp = ui.add(
                        egui::TextEdit::singleline(&mut self.anchor_dialog.text)
                            .hint_text("例如：见第三章")
                            .desired_width(380.0),
                    );
                    if self.anchor_dialog.focus_text {
                        text_resp.request_focus();
                        self.anchor_dialog.focus_text = false;
                    }
                    if text_resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        insert = true;
                    }
                    ui.add_space(4.0);
                    // 预览将要写进文档的链接地址，用户一眼能看出是本文还是跨文件。
                    let preview = {
                        let custom = crate::anchor::normalize_id(&self.anchor_dialog.custom);
                        let slug = if !custom.is_empty() {
                            custom
                        } else {
                            picked
                                .and_then(|i| self.anchor_dialog.anchors.get(i))
                                .map(|a| a.slug.clone())
                                .unwrap_or_else(|| "（未选）".to_string())
                        };
                        match &current_file {
                            None => format!("#{slug}"),
                            Some(p) => format!(
                                "{}#{slug}",
                                p.file_name().unwrap_or_default().to_string_lossy()
                            ),
                        }
                    };
                    ui.label(egui::RichText::new(format!("将写入：{preview}")).weak());
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui.button("插入").clicked() {
                            insert = true;
                        }
                        if ui.button("取消").clicked() {
                            cancel = true;
                        }
                    });
                });
            if let Some(i) = pick {
                self.anchor_dialog.picked = Some(i);
                // 显示文字还空着就顺手填成标题，省得每次都手打。
                if self.anchor_dialog.text.trim().is_empty()
                    && let Some(a) = self.anchor_dialog.anchors.get(i)
                    && !a.title.is_empty()
                {
                    self.anchor_dialog.text = a.title.clone();
                }
            }
            if insert {
                self.confirm_anchor_dialog();
            }
            if cancel || !open {
                self.anchor_dialog.open = false;
            }
        }

        if self.video_dialog.open {
            let mut open = true;
            let mut insert = false;
            let mut cancel = false;
            egui::Window::new("插入视频")
                .collapsible(false)
                .resizable(false)
                .open(&mut open)
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.label("B 站视频链接");
                    let url_resp = ui.add(
                        egui::TextEdit::singleline(&mut self.video_dialog.url)
                            .hint_text("https://www.bilibili.com/bangumi/play/ep406221")
                            .desired_width(420.0),
                    );
                    if self.video_dialog.focus_url {
                        url_resp.request_focus();
                        self.video_dialog.focus_url = false;
                    }
                    if url_resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        insert = true;
                    }
                    ui.add_space(6.0);
                    ui.label(
                        egui::RichText::new(
                            "支持投稿视频（BV/av）、番剧（ep/ss）、播放器地址，也支持只粘贴 BV 号",
                        )
                        .size(12.0)
                        .color(self.theme.dim),
                    );
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui.button("插入").clicked() {
                            insert = true;
                        }
                        if ui.button("取消").clicked() {
                            cancel = true;
                        }
                    });
                });
            if insert {
                self.confirm_video_dialog();
            }
            if cancel || !open {
                self.video_dialog.open = false;
            }
        }

        if self.attachment_dialog.open {
            let mut open = true;
            let mut insert = false;
            let mut cancel = false;
            let mut pick = false;
            egui::Window::new("插入文件")
                .collapsible(false)
                .resizable(false)
                .open(&mut open)
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.label("文件链接或本地路径");
                    ui.horizontal(|ui| {
                        let url_resp = ui.add(
                            egui::TextEdit::singleline(&mut self.attachment_dialog.url)
                                .hint_text("https://example.com/report.pdf，或 /Users/me/报告.docx")
                                .desired_width(360.0),
                        );
                        if ui.button("选择本地文件…").clicked() {
                            pick = true;
                        }
                        if self.attachment_dialog.focus_url {
                            url_resp.request_focus();
                            self.attachment_dialog.focus_url = false;
                        }
                        if url_resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                            insert = true;
                        }
                    });
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        ui.label("显示名");
                        ui.add(
                            egui::TextEdit::singleline(&mut self.attachment_dialog.name)
                                .hint_text("留空则用文件名")
                                .desired_width(300.0),
                        );
                    });
                    ui.add_space(6.0);
                    ui.label(
                        egui::RichText::new(
                            "支持 PDF、Word、Excel、PPT、电子书、压缩包等常见文件；\
                             本地文件只写引用，不复制进文档目录，移动文档时请一并带走文件。",
                        )
                        .size(12.0)
                        .color(self.theme.dim),
                    );
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui.button("插入").clicked() {
                            insert = true;
                        }
                        if ui.button("取消").clicked() {
                            cancel = true;
                        }
                    });
                });
            if pick {
                self.pick_attachment_file();
            }
            if insert {
                self.confirm_attachment_dialog();
            }
            if cancel || !open {
                self.attachment_dialog.open = false;
            }
        }

        // 字体颜色：色板 + 自定义颜色。点「应用」才写回文档，
        // 这样先点工具条丢掉编辑框焦点也不会丢掉选区（editor::wrap 读 last_sel）。
        if self.font_color_dialog.open {
            let mut open = true;
            let mut apply = false;
            let mut cancel = false;
            let chosen = self.font_color_dialog.rgb;
            egui::Window::new("字体颜色")
                .collapsible(false)
                .resizable(false)
                .open(&mut open)
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.label(
                        RichText::new("给选中文字上色；没有选区时给整行上色")
                            .size(12.0)
                            .color(self.theme.dim),
                    );
                    ui.add_space(4.0);
                    for row in FONT_COLORS.chunks(6) {
                        ui.horizontal(|ui| {
                            for &(rgb, label) in row {
                                let fill = Color32::from_rgb(rgb[0], rgb[1], rgb[2]);
                                let resp = ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new(label)
                                                .color(font_color_text(rgb))
                                                .strong(),
                                        )
                                        .fill(fill)
                                        .min_size(egui::vec2(46.0, 22.0)),
                                    )
                                    .on_hover_text(format!(
                                        "#{:02X}{:02X}{:02X}",
                                        rgb[0], rgb[1], rgb[2]
                                    ));
                                if resp.clicked() {
                                    self.font_color_dialog.rgb = rgb;
                                }
                                if rgb == chosen {
                                    ui.painter().rect_stroke(
                                        resp.rect.expand(1.0),
                                        4,
                                        egui::Stroke::new(2.0, self.theme.accent),
                                        egui::StrokeKind::Outside,
                                    );
                                }
                            }
                        });
                    }
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        ui.label("自定义");
                        ui.color_edit_button_srgb(&mut self.font_color_dialog.rgb);
                        let [r, g, b] = self.font_color_dialog.rgb;
                        ui.label(format!("#{r:02X}{g:02X}{b:02X}"));
                    });
                    ui.add_space(6.0);
                    let [r, g, b] = self.font_color_dialog.rgb;
                    ui.horizontal(|ui| {
                        ui.label("预览");
                        ui.label(
                            RichText::new("Aa 文字颜色")
                                .size(18.0)
                                .strong()
                                .color(Color32::from_rgb(r, g, b)),
                        );
                    });
                    ui.add_space(8.0);
                    let submit =
                        ui.input(|i| i.modifiers.command && i.key_pressed(egui::Key::Enter));
                    ui.horizontal(|ui| {
                        if ui.button("应用").clicked() {
                            apply = true;
                        }
                        if ui.button("取消").clicked() {
                            cancel = true;
                        }
                    });
                    if submit {
                        apply = true;
                    }
                });
            if apply {
                self.confirm_font_color_dialog();
            }
            if cancel || !open {
                self.font_color_dialog.open = false;
            }
        }

        // 批注：标签（气泡顶部小字）+ 正文，写 <span data-note=… data-tag=…>。
        if self.comment_dialog.open {
            let mut open = true;
            let mut insert = false;
            let mut cancel = false;
            egui::Window::new("插入批注")
                .collapsible(false)
                .resizable(false)
                .open(&mut open)
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.label(
                        RichText::new("给选中文字加批注，预览时鼠标悬停即可展开")
                            .size(12.0)
                            .color(self.theme.dim),
                    );
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        ui.label("标签");
                        ui.add(
                            egui::TextEdit::singleline(&mut self.comment_dialog.tag)
                                .desired_width(200.0)
                                .hint_text("批注"),
                        );
                    });
                    ui.add_space(4.0);
                    let note_resp = ui.add(
                        egui::TextEdit::multiline(&mut self.comment_dialog.note)
                            .desired_rows(5)
                            .desired_width(420.0)
                            .hint_text("写下这条批注的内容…"),
                    );
                    if self.comment_dialog.focus_note {
                        note_resp.request_focus();
                        self.comment_dialog.focus_note = false;
                    }
                    ui.add_space(4.0);
                    let submit =
                        ui.input(|i| i.modifiers.command && i.key_pressed(egui::Key::Enter));
                    ui.horizontal(|ui| {
                        if ui.button("插入").clicked() {
                            insert = true;
                        }
                        if ui.button("取消").clicked() {
                            cancel = true;
                        }
                    });
                    if submit {
                        insert = true;
                    }
                });
            if insert {
                self.confirm_comment_dialog();
            }
            if cancel || !open {
                self.comment_dialog.open = false;
            }
        }

        if self.html_dialog.open {
            let mut open = true;
            let mut insert = false;
            let mut cancel = false;
            let mut preset: Option<usize> = None;
            egui::Window::new("插入 HTML 内嵌")
                .collapsible(false)
                .resizable(false)
                .open(&mut open)
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.label("点预设填模板，也可以直接在框里改");
                    ui.horizontal(|ui| {
                        for (i, (label, _)) in super::tabs::HTML_PRESETS.iter().enumerate() {
                            if ui.button(*label).clicked() {
                                preset = Some(i);
                            }
                        }
                    });
                    ui.add_space(4.0);
                    let text_resp = ui.add(
                        egui::TextEdit::multiline(&mut self.html_dialog.text)
                            .desired_rows(4)
                            .desired_width(460.0)
                            .hint_text("<span style=\"color:red; font-size:18px;\">文字</span>"),
                    );
                    if self.html_dialog.focus_text {
                        text_resp.request_focus();
                        self.html_dialog.focus_text = false;
                    }
                    // 多行框里回车是换行，所以「插入」另给一个 Cmd/Ctrl+Enter。
                    let submit =
                        ui.input(|i| i.modifiers.command && i.key_pressed(egui::Key::Enter));
                    ui.add_space(6.0);
                    ui.label(
                        egui::RichText::new(
                            "支持 <span> 文字颜色/字号、<div> 背景提示框、<br> 强制换行、\
                             <hr> 分割线（等价于 ---）；可写单行行内片段，也可写整块。\
                             文档里存的就是原生 HTML，其它 Markdown 渲染器照常识别。",
                        )
                        .size(12.0)
                        .color(self.theme.dim),
                    );
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui.button("插入").clicked() {
                            insert = true;
                        }
                        if ui.button("取消").clicked() {
                            cancel = true;
                        }
                    });
                    if submit {
                        insert = true;
                    }
                });
            if let Some(i) = preset {
                self.html_dialog.text = super::tabs::HTML_PRESETS[i].1.to_string();
            }
            if insert {
                self.confirm_html_dialog();
            }
            if cancel || !open {
                self.html_dialog.open = false;
            }
        }

        // 思维导图编辑器：画布上点选 / 双击改字，左侧大纲批量编辑，顶栏调结构、
        // 布局、配色与背景。画布与正文共用同一套 Painter + 子树缓存渲染器。
        if self.mindmap_dialog.open {
            let detached = self.mindmap_dialog.detached;
            let mut draw = |ctx: &egui::Context| {
                if detached && ctx.input(|i| i.viewport().close_requested()) {
                    self.mindmap_dialog.open = false;
                    self.mindmap_dialog.detached = false;
                    return;
                }
                let mut op: Option<&str> = None;
                let mut clicked: Option<(usize, egui::Rect)> = None;
                let mut double_clicked: Option<(usize, egui::Rect)> = None;
                let mut drag_start: Option<(usize, egui::Vec2, egui::Pos2, egui::Vec2)> = None;
                let mut pan_start: Option<egui::Pos2> = None;
                let mut pan_origin = egui::Vec2::ZERO;
                let mut scroll = self.mindmap_dialog.canvas_scroll;
                let mut nodes: Vec<(usize, egui::Rect)> = Vec::new();
                let mut content_size = egui::Vec2::ZERO;
                let mut canvas_origin = egui::Vec2::ZERO;
                let mut viewport_size = egui::Vec2::ZERO;
                let theme = self.theme.clone();
                let mut style = self.mindmap_dialog.style.clone();
                let mut tab = self.mindmap_dialog.ribbon_tab;
                let mut collapsed = self.mindmap_dialog.outline_collapsed;
                let mut settings_open = self.mindmap_dialog.settings_open;
                let mut settings_tab = self.mindmap_dialog.settings_tab;
                let mut skeleton_open = self.mindmap_dialog.skeleton_open;
                let mut zoom = self.mindmap_dialog.zoom.max(0.4);
                let mut find_open = self.mindmap_dialog.find_open;
                let find_was_open = find_open;
                let mut find = self.mindmap_dialog.find.clone();
                let mut replace = self.mindmap_dialog.replace.clone();
                let mut prompt = self.mindmap_dialog.prompt;
                let prompt_was = prompt;
                let mut prompt_text = self.mindmap_dialog.prompt_text.clone();
                let mut export_svg: Option<String> = None;
                let mut export_pdf = false;
                let mut ai_expand = false;
                let mut icon_pick: Option<String> = None;
                let mut pick_image = false;
                let mut canvas_rect = egui::Rect::NOTHING;
                // 本帧样式面板的展开进度（0..1），用来让快捷按钮跟随面板左移。
                let mut settings_anim_now = 0.0f32;
                let mut context_edit = false;
                let mut canvas_hovered = false;
                let mut pan_mode = self.mindmap_dialog.pan_mode;
                let mut recenter = false;
                let seq = self.mindmap_dialog.open_seq;
                let is_edit = self.mindmap_dialog.target_block.is_some();
                let title = if is_edit {
                    "编辑思维导图"
                } else {
                    "插入思维导图"
                };
                let editing = self.mindmap_dialog.editing_line.is_some();
                let before_edit = self.mindmap_dialog.text.clone();
                if ctx.input(|i| i.key_pressed(egui::Key::Escape))
                    && !editing
                    && prompt.is_none()
                    && !find_open
                {
                    op = Some("cancel");
                }
                // 固定初始尺寸，但允许用户手动拖拽窗口边缘调整大小。
                let screen = ctx.content_rect();
                // 弹窗必须完整落在主界面里：尺寸和位置都按可视区域收一口，
                // 否则在小窗口下边框会跑到界面外，缩放把手也够不到。
                let margin = 10.0;
                let max_w = (screen.width() - margin * 2.0).max(480.0);
                let max_h = (screen.height() - margin * 2.0).max(300.0);
                // 最小尺寸要盖住功能区（样式页 12 个按钮不换行）和画布行的自然高度，
                // 否则用户一拖小，内容就把窗口顶回去，看起来像“自动扩大”。
                let min_w = 820.0_f32.min(max_w);
                let min_h = 420.0_f32.min(max_h);
                // 独立窗口时内层严格铺满原生窗口，避免四周露出深色底色形成黑边。
                let win_size = if detached {
                    screen.size().max(egui::vec2(min_w, min_h))
                } else {
                    egui::vec2(980.0, 460.0)
                        .min(egui::vec2(max_w, max_h))
                        .max(egui::vec2(min_w, min_h))
                };
                // 自绘标题栏：内置标题栏只会重复显示标题和关闭按钮，白白占一行高度。
                // 关掉内置标题栏后自己记录位置，用顶部拖动手柄移动窗口。
                let default_pos = egui::pos2(
                    (screen.center().x - win_size.x * 0.5).clamp(
                        screen.left() + margin,
                        (screen.right() - margin - win_size.x).max(screen.left() + margin),
                    ),
                    (TITLEBAR_HEIGHT + 6.0).clamp(
                        screen.top() + margin,
                        (screen.bottom() - margin - win_size.y).max(screen.top() + margin),
                    ),
                );
                let win_pos = if detached {
                    screen.min
                } else {
                    // 位置交给 egui 的 constrain 按窗口真实尺寸收进可视区域；
                    // 这里只负责给出一个合理初始位置。
                    self.mindmap_dialog.pos.unwrap_or(default_pos)
                };
                let mut drag_delta = egui::Vec2::ZERO;
                let mut window = egui::Window::new(title)
                    .id(egui::Id::NULL.with("markd_mindmap_editor").with(seq))
                    .collapsible(false)
                    .title_bar(false)
                    .movable(false)
                    // 去掉出现时的淡入动画，点开就是最终大小。
                    .fade_in(false)
                    .current_pos(win_pos);
                window = if detached {
                    // 独立窗口：去掉圆角和外投影，内层与原生窗口完全重合，不留黑边。
                    let frame = egui::Frame::window(&ctx.style_of(ctx.theme()))
                        .corner_radius(0.0)
                        .shadow(egui::epaint::Shadow::NONE);
                    window.frame(frame).fixed_size(win_size).resizable(false)
                } else {
                    window
                        .resizable(true)
                        .default_size(win_size)
                        .min_width(min_w)
                        .min_height(min_h)
                        // 上限就是主界面可视区域，拖不出界面外。
                        .max_width(max_w)
                        .max_height(max_h)
                };
                let window_resp = window
                .show(ctx, |ui| {
                    // 标题行：整条空白区域都可以拖动窗口；页签和关闭按钮在它们自己的矩形里优先响应。
                    let (row, drag_bar) = ui.allocate_exact_size(
                        egui::vec2(ui.available_width(), 26.0),
                        egui::Sense::drag(),
                    );
                    if drag_bar.dragged() {
                        if detached {
                            // 独立窗口：交给系统拖动整个原生窗口。
                            ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
                        } else {
                            drag_delta += drag_bar.drag_delta();
                        }
                    }
                    drag_bar
                        .on_hover_cursor(egui::CursorIcon::Grab)
                        .on_hover_text("按住拖动窗口");
                    let mut left = ui.new_child(
                        egui::UiBuilder::new()
                            .max_rect(row)
                            .layout(egui::Layout::left_to_right(egui::Align::Center)),
                    );
                    left.add(egui::Label::new(egui::RichText::new(title).strong()));
                    // 页签直接画在窗口这一层：之前用独立 Area 会被窗口底色盖住导致看不见。
                    // 三个页签按自身宽度整体居中，点谁切到谁。
                    let tabs = ["开始", "样式", "插入"];
                    let font = egui::TextStyle::Button.resolve(ui.style());
                    let text_color = ui.visuals().text_color();
                    let pad = 10.0;
                    let gap = 8.0;
                    let widths: Vec<f32> = tabs
                        .iter()
                        .map(|label| {
                            ui.fonts_mut(|f| {
                                f.layout_no_wrap((*label).to_owned(), font.clone(), text_color)
                                    .size()
                                    .x
                            }) + pad * 2.0
                        })
                        .collect();
                    let total =
                        widths.iter().sum::<f32>() + gap * (tabs.len() - 1) as f32;
                    let mut x = row.center().x - total / 2.0;
                    for (i, label) in tabs.iter().enumerate() {
                        let tab_rect = egui::Rect::from_min_size(
                            egui::pos2(x, row.top()),
                            egui::vec2(widths[i], row.height()),
                        );
                        let resp = ui.interact(
                            tab_rect,
                            ui.scope_id().with(("markd_mindmap_tab", i)),
                            egui::Sense::click(),
                        );
                        if resp.hovered() {
                            ui.painter().rect_filled(
                                tab_rect,
                                4.0,
                                ui.visuals().widgets.hovered.bg_fill,
                            );
                        }
                        ui.painter().text(
                            tab_rect.center(),
                            egui::Align2::CENTER_CENTER,
                            *label,
                            font.clone(),
                            if tab == i { theme.accent } else { text_color },
                        );
                        if tab == i {
                            ui.painter().hline(
                                egui::Rangef::new(
                                    tab_rect.left() + 8.0,
                                    tab_rect.right() - 8.0,
                                ),
                                tab_rect.bottom() - 2.0,
                                egui::Stroke::new(2.0, theme.accent),
                            );
                        }
                        if resp.clicked() {
                            tab = i;
                        }
                        resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                        x += widths[i] + gap;
                    }
                    let mut right = ui.new_child(
                        egui::UiBuilder::new()
                            .max_rect(row)
                            .layout(egui::Layout::right_to_left(egui::Align::Center)),
                    );
                    if right
                        .add(
                            egui::Button::new(egui::RichText::new("✕").size(15.0)).frame(false),
                        )
                        .on_hover_text("关闭（Esc）")
                        .clicked()
                    {
                        op = Some("cancel");
                    }
                    ui.separator();
                    ui.horizontal_wrapped(|ui| {
                        // 三个页签的功能卡整体居中，和主编辑器工具条一致；
                        // 窗口窄到放不下时自然换行，不再强行留白。
                        let count = match tab {
                            0 => 11,
                            1 => 12,
                            _ => 10,
                        };
                        let spacing = ui.spacing().item_spacing.x;
                        let total = count as f32 * super::TOOLBOX_WIDTH
                            + (count as f32 - 1.0) * spacing;
                        ui.add_space(((ui.available_width() - total) * 0.5).max(0.0));
                        match tab {
                        0 => {
                            let r = mind_tool_toggle(
                                ui,
                                "search",
                                "查找替换",
                                find_open,
                                true,
                                "在大纲里查找 / 替换文字",
                                &theme,
                            );
                            if r.clicked() {
                                find_open = !find_open;
                            }
                            let r = mind_tool_toggle(
                                ui,
                                "undo",
                                "撤销",
                                false,
                                !self.mindmap_dialog.undo.is_empty(),
                                "撤销大纲编辑",
                                &theme,
                            );
                            if r.clicked() {
                                op = Some("undo");
                            }
                            let r = mind_tool_toggle(
                                ui,
                                "redo",
                                "重做",
                                false,
                                !self.mindmap_dialog.redo.is_empty(),
                                "重做大纲编辑",
                                &theme,
                            );
                            if r.clicked() {
                                op = Some("redo");
                            }
                            let r = super::paint::toolbar_dropdown_box(
                                ui,
                                "topic",
                                "主题",
                                "新增子主题 / 同级主题 / 父主题",
                            );
                            let selected = self.mindmap_dialog.selected_line.unwrap_or(0);
                            egui::Popup::menu(&r).show(|ui| {
                                ui.set_min_width(160.0);
                                let mut picked = false;
                                if ui.button("＋  子主题").clicked() {
                                    op = Some("child");
                                    picked = true;
                                }
                                let can_sibling = selected != 0;
                                if ui
                                    .add_enabled(can_sibling, egui::Button::new("↔  同级主题"))
                                    .on_disabled_hover_text("中心主题没有同级主题")
                                    .clicked()
                                {
                                    op = Some("sibling");
                                    picked = true;
                                }
                                if ui
                                    .add_enabled(can_sibling, egui::Button::new("↕  父主题"))
                                    .on_disabled_hover_text("中心主题不能再加父主题")
                                    .clicked()
                                {
                                    op = Some("parent");
                                    picked = true;
                                }
                                if picked {
                                    ui.close();
                                }
                            });
                            let r = super::paint::toolbar_dropdown_box(
                                ui,
                                "paragraph",
                                "字体",
                                "选择节点字体",
                            );
                            egui::Popup::menu(&r).show(|ui| {
                                ui.set_min_width(190.0);
                                let mut picked = false;
                                egui::ScrollArea::vertical().max_height(380.0).show(ui, |ui| {
                                    if ui
                                        .selectable_label(
                                            !style.mono
                                                && style.font_family == crate::render::MindFont::System,
                                            "系统默认",
                                        )
                                        .clicked()
                                    {
                                        style.font_family = crate::render::MindFont::System;
                                        style.mono = false;
                                        picked = true;
                                    }
                                    if ui.selectable_label(style.mono, "等宽字体").clicked() {
                                        style.mono = true;
                                        picked = true;
                                    }
                                    ui.separator();
                                    ui.label(
                                        egui::RichText::new("免费商用").small().color(theme.dim),
                                    );
                                    for font in [
                                        crate::render::MindFont::SourceHanSans,
                                        crate::render::MindFont::SourceHanSerif,
                                        crate::render::MindFont::PuhuiTi,
                                        crate::render::MindFont::CangErYuMo,
                                        crate::render::MindFont::Beau,
                                        crate::render::MindFont::Bertha,
                                        crate::render::MindFont::Brela,
                                    ] {
                                        if ui
                                            .selectable_label(
                                                !style.mono && style.font_family == font,
                                                font.label(),
                                            )
                                            .clicked()
                                        {
                                            style.font_family = font;
                                            style.mono = false;
                                            picked = true;
                                        }
                                    }
                                    ui.add_space(4.0);
                                    ui.label(
                                        egui::RichText::new("更多免费字体")
                                            .small()
                                            .color(theme.dim),
                                    );
                                    for font in [
                                        crate::render::MindFont::SmileySans,
                                        crate::render::MindFont::LxgwWenKai,
                                        crate::render::MindFont::GlowSans,
                                        crate::render::MindFont::ChillRound,
                                        crate::render::MindFont::ZcoolKuaiLe,
                                    ] {
                                        if ui
                                            .selectable_label(
                                                !style.mono && style.font_family == font,
                                                font.label(),
                                            )
                                            .clicked()
                                        {
                                            style.font_family = font;
                                            style.mono = false;
                                            picked = true;
                                        }
                                    }
                                });
                                ui.separator();
                                ui.label(
                                    egui::RichText::new("未安装的字体会自动回退到系统默认")
                                        .small()
                                        .color(theme.dim),
                                );
                                if picked {
                                    ui.close();
                                }
                            });
                            let r = super::paint::toolbar_dropdown_box(
                                ui,
                                "h1",
                                "字号",
                                "选择节点字号",
                            );
                            egui::Popup::menu(&r).show(|ui| {
                                for s in [12_u16, 14, 16, 18, 20, 24, 28, 32] {
                                    if ui
                                        .selectable_value(
                                            &mut style.font_size,
                                            s,
                                            format!("{s}pt"),
                                        )
                                        .clicked()
                                    {
                                        ui.close();
                                    }
                                }
                            });
                            let r = mind_tool_toggle(
                                ui,
                                "bold",
                                "加粗",
                                style.bold,
                                true,
                                "加粗节点文字",
                                &theme,
                            );
                            if r.clicked() {
                                style.bold = !style.bold;
                            }
                            let align_label = match style.dir {
                                crate::render::MindDir::Both => "居中",
                                crate::render::MindDir::Right => "左对齐",
                                crate::render::MindDir::Left => "右对齐",
                            };
                            let hover = format!("当前：{align_label}，点击切换");
                            let r = mind_tool_toggle(
                                ui,
                                "align",
                                "对齐",
                                false,
                                true,
                                &hover,
                                &theme,
                            );
                            if r.clicked() {
                                style.dir = match style.dir {
                                    crate::render::MindDir::Both => crate::render::MindDir::Right,
                                    crate::render::MindDir::Right => crate::render::MindDir::Left,
                                    crate::render::MindDir::Left => crate::render::MindDir::Both,
                                };
                                // 方向变了，旧的拖动坐标不再适用。
                                style.clear_positions();
                            }
                            let r = super::paint::toolbar_box(
                                ui,
                                "summary",
                                "摘要",
                                "给选中主题添加一个摘要气泡",
                            );
                            if r.clicked() {
                                prompt = Some(super::MindPrompt::Summary);
                                // 已有摘要时预填原文，没有就默认「概要」。
                                prompt_text = style
                                    .summary_of(self.mindmap_selected_index())
                                    .unwrap_or("概要")
                                    .to_string();
                            }
                            let idx = self.mindmap_selected_index();
                            let hover = if style.has_frame(idx) {
                                "当前：已加外框，点击取消"
                            } else {
                                "给选中主题添加虚线外框"
                            };
                            let r = super::paint::toolbar_box(ui, "frame", "外框", hover);
                            if r.clicked() {
                                prompt = Some(super::MindPrompt::Frame);
                            }
                            let hover = if style.annotation_of(idx).is_some() {
                                "当前：已有标注，点击修改"
                            } else {
                                "给选中主题添加标注气泡"
                            };
                            let r = super::paint::toolbar_box(ui, "annotation", "标注", hover);
                            if r.clicked() {
                                prompt = Some(super::MindPrompt::Note);
                                prompt_text = style
                                    .annotation_of(idx)
                                    .unwrap_or("标注")
                                    .to_string();
                            }
                        }
                        1 => {
                            use crate::render::{MindDir, MindThemeKind};
                            let dirs = [MindDir::Right, MindDir::Left, MindDir::Both];
                            let bgs: [(&str, Option<egui::Color32>); 5] = [
                                ("默认", None),
                                ("白", Some(egui::Color32::WHITE)),
                                ("浅灰", Some(egui::Color32::from_rgb(242, 244, 247))),
                                ("米黄", Some(egui::Color32::from_rgb(255, 247, 230))),
                                ("深蓝", Some(egui::Color32::from_rgb(31, 42, 68))),
                            ];
                            let line_choices: [(&str, Option<egui::Color32>); 5] = [
                                ("默认灰", None),
                                ("深灰", Some(egui::Color32::from_rgb(120, 126, 136))),
                                ("主题色", Some(theme.accent)),
                                ("墨黑", Some(egui::Color32::from_rgb(31, 42, 68))),
                                ("浅灰", Some(egui::Color32::from_rgb(196, 200, 208))),
                            ];
                            let border_choices: [(&str, Option<egui::Color32>); 5] = [
                                ("默认", None),
                                ("蓝", Some(egui::Color32::from_rgb(58, 126, 201))),
                                ("红", Some(egui::Color32::from_rgb(214, 92, 74))),
                                ("绿", Some(egui::Color32::from_rgb(51, 132, 84))),
                                ("墨", Some(egui::Color32::from_rgb(31, 42, 68))),
                            ];

                            // 配色
                            let r = super::paint::toolbar_dropdown_box(
                                ui,
                                "palette",
                                "配色",
                                &format!("当前：{}", style.theme.label()),
                            );
                            egui::Popup::menu(&r).show(|ui| {
                                ui.set_min_width(250.0);
                                for kind in MindThemeKind::ALL {
                                    let selected = style.theme == kind;
                                    if mind_palette_row(ui, kind, selected, &theme).clicked() {
                                        style.theme = kind;
                                        style.bg = kind.canvas_bg();
                                        style.clear_positions();
                                        ui.close();
                                    }
                                }
                            });
                            // 形状
                            let hover = format!("当前：{}", style.shape.label());
                            let r = super::paint::toolbar_dropdown_box(
                                ui, "shape", "形状", &hover,
                            );
                            egui::Popup::menu(&r)
                                .show(|ui| mind_shape_grid(ui, &mut style, &theme));
                            // 画布背景
                            let r = super::paint::toolbar_dropdown_box(
                                ui,
                                "canvas",
                                "画布",
                                "选择画布背景色",
                            );
                            egui::Popup::menu(&r).show(|ui| {
                                for (label, bg) in bgs {
                                    if ui
                                        .selectable_value(&mut style.bg, bg, label)
                                        .clicked()
                                    {
                                        ui.close();
                                    }
                                }
                            });
                            // 节点样式：预置主题风格 + 自定义颜色
                            let r = super::paint::toolbar_dropdown_box(
                                ui,
                                "fill",
                                "节点样式",
                                "选择节点填充与边框组合",
                            );
                            let recent = &mut self.mindmap_dialog.recent_colors;
                            let hex = &mut self.mindmap_dialog.fill_hex;
                            let more = &mut self.mindmap_dialog.picker_more;
                            let ty = &mut self.mindmap_dialog.picker_type;
                            egui::Popup::menu(&r).show(|ui| {
                                mind_node_preset_grid(ui, &mut style, hex, &theme);
                                ui.separator();
                                ui.menu_button("自定义颜色…", |ui| {
                                    mind_color_picker(
                                        ui,
                                        &mut style,
                                        recent,
                                        hex,
                                        more,
                                        ty,
                                        &theme,
                                    );
                                });
                            });
                            // 连线类型
                            let r = super::paint::toolbar_dropdown_box(
                                ui,
                                "connector",
                                "连线",
                                &format!("当前：{}", style.dir.label()),
                            );
                            egui::Popup::menu(&r).show(|ui| {
                                for dir in dirs {
                                    if ui
                                        .selectable_value(&mut style.dir, dir, dir.label())
                                        .clicked()
                                    {
                                        style.clear_positions();
                                        ui.close();
                                    }
                                }
                            });
                            // 连线颜色
                            let r = super::paint::toolbar_dropdown_box(
                                ui,
                                "palette",
                                "线色",
                                "选择连线颜色",
                            );
                            egui::Popup::menu(&r).show(|ui| {
                                for (label, color) in line_choices {
                                    if ui
                                        .selectable_value(&mut style.line, color, label)
                                        .clicked()
                                    {
                                        ui.close();
                                    }
                                }
                            });
                            // 大字体
                            let big = style.font_size >= 18;
                            let r = mind_tool_toggle(
                                ui,
                                "h1",
                                "大字体",
                                big,
                                true,
                                "在 14pt / 20pt 之间切换",
                                &theme,
                            );
                            if r.clicked() {
                                style.font_size = if big { 14 } else { 20 };
                            }
                            // 线宽
                            let r = super::paint::toolbar_dropdown_box(
                                ui,
                                "width",
                                "线宽",
                                &format!("当前：{:.1}", style.line_width),
                            );
                            egui::Popup::menu(&r).show(|ui| {
                                for w in [1.0_f32, 1.4, 2.0, 3.0, 4.0, 6.0] {
                                    if ui
                                        .selectable_value(
                                            &mut style.line_width,
                                            w,
                                            format!("{w:.1}"),
                                        )
                                        .clicked()
                                    {
                                        ui.close();
                                    }
                                }
                            });
                            // 边框粗细
                            let r = super::paint::toolbar_dropdown_box(
                                ui,
                                "border",
                                "边框",
                                &format!("当前：{:.1}", style.border_width),
                            );
                            egui::Popup::menu(&r).show(|ui| {
                                for w in [0.0_f32, 1.0, 1.2, 2.0, 3.0] {
                                    let label = if w == 0.0 {
                                        "无".to_string()
                                    } else {
                                        format!("{w:.1}")
                                    };
                                    if ui
                                        .selectable_value(&mut style.border_width, w, label)
                                        .clicked()
                                    {
                                        ui.close();
                                    }
                                }
                            });
                            // 边框颜色
                            let r = super::paint::toolbar_dropdown_box(
                                ui,
                                "font_color",
                                "框色",
                                "选择边框颜色",
                            );
                            egui::Popup::menu(&r).show(|ui| {
                                for (label, color) in border_choices {
                                    if ui
                                        .selectable_value(&mut style.border, color, label)
                                        .clicked()
                                    {
                                        ui.close();
                                    }
                                }
                            });
                            // 线型
                            let r = super::paint::toolbar_dropdown_box(
                                ui,
                                "rule",
                                "线型",
                                if style.dashed { "当前：虚线" } else { "当前：实线" },
                            );
                            egui::Popup::menu(&r).show(|ui| {
                                if ui
                                    .selectable_value(&mut style.dashed, false, "实线")
                                    .clicked()
                                {
                                    ui.close();
                                }
                                if ui
                                    .selectable_value(&mut style.dashed, true, "虚线")
                                    .clicked()
                                {
                                    ui.close();
                                }
                            });
                            // 清除样式
                            let r = super::paint::toolbar_box(
                                ui,
                                "trash",
                                "清除样式",
                                "恢复默认布局、配色与文字样式",
                            );
                            if r.clicked() {
                                style = crate::render::MindStyle::default();
                            }
                        }
                        _ => {
                            const ICONS: [(&str, &str); 9] = [
                                ("无", ""),
                                ("📌 标记", "📌"),
                                ("✅ 完成", "✅"),
                                ("⚠️ 注意", "⚠️"),
                                ("💡 想法", "💡"),
                                ("🚀 目标", "🚀"),
                                ("❤️ 重点", "❤️"),
                                ("⭐ 收藏", "⭐"),
                                ("🖼 图片", "🖼"),
                            ];
                            let r = super::paint::toolbar_dropdown_box(
                                ui,
                                "important",
                                "图标",
                                "给选中节点加一个标记",
                            );
                            egui::Popup::menu(&r).show(|ui| {
                                for (label, icon) in ICONS {
                                    if ui.selectable_label(false, label).clicked() {
                                        icon_pick = Some(icon.to_string());
                                        ui.close();
                                    }
                                }
                            });
                            let r = mind_tool_toggle(
                                ui,
                                "border",
                                "外框",
                                style.border.is_some(),
                                true,
                                "显示 / 隐藏所有节点外框",
                                &theme,
                            );
                            if r.clicked() {
                                style.border = if style.border.is_some() {
                                    None
                                } else {
                                    Some(theme.border)
                                };
                            }
                            let r = super::paint::toolbar_box(
                                ui,
                                "annotation",
                                "标注",
                                "给选中主题添加标注气泡",
                            );
                            if r.clicked() {
                                prompt = Some(super::MindPrompt::Note);
                                prompt_text = style
                                    .annotation_of(self.mindmap_selected_index())
                                    .unwrap_or("标注")
                                    .to_string();
                            }
                            let r = super::paint::toolbar_box(
                                ui,
                                "link",
                                "超链接",
                                "给选中节点插入一个链接子节点",
                            );
                            if r.clicked() {
                                prompt = Some(super::MindPrompt::Link);
                                prompt_text.clear();
                            }
                            let r = super::paint::toolbar_box(
                                ui,
                                "watermark",
                                "水印",
                                "设置画布水印文字，留空清除",
                            );
                            if r.clicked() {
                                prompt = Some(super::MindPrompt::Watermark);
                                prompt_text = style.watermark.clone();
                            }
                            let r = super::paint::toolbar_box(
                                ui,
                                "summary",
                                "摘要",
                                "给选中主题添加一个摘要气泡",
                            );
                            if r.clicked() {
                                prompt = Some(super::MindPrompt::Summary);
                                prompt_text = style
                                    .summary_of(self.mindmap_selected_index())
                                    .unwrap_or("概要")
                                    .to_string();
                            }
                            let r = super::paint::toolbar_box(
                                ui,
                                "image",
                                "图片",
                                "选择本地图片，插入一个图片子节点",
                            );
                            if r.clicked() {
                                pick_image = true;
                            }
                            let r = super::paint::toolbar_box(
                                ui,
                                "diagram",
                                "导出图片",
                                "把当前画布导出为 SVG 矢量图",
                            );
                            if r.clicked() {
                                export_svg = Some(crate::render::mindmap_svg(
                                    ui,
                                    &self.mindmap_dialog.text,
                                    &theme,
                                    &style,
                                    zoom,
                                ));
                            }
                            let r = super::paint::toolbar_box(
                                ui,
                                "pdf",
                                "导出 PDF",
                                "先写入文档，再导出整篇 PDF",
                            );
                            if r.clicked() {
                                export_pdf = true;
                            }
                            let r = super::paint::toolbar_box(
                                ui,
                                "ai",
                                "AI 伴写",
                                "离线补全三个通用子主题",
                            );
                            if r.clicked() {
                                ai_expand = true;
                            }
                        }
                    }
                    });
                    if find_open {
                        // 查找 / 替换做成独立浮窗，不再挤在功能区里撑高弹窗。
                        let mut close = false;
                        let mut open = find_open;
                        egui::Window::new("查找 / 替换")
                            .id(egui::Id::NULL.with("markd_mindmap_find"))
                            .open(&mut open)
                            .anchor(egui::Align2::CENTER_TOP, egui::vec2(0.0, 90.0))
                            .collapsible(false)
                            .resizable(false)
                            .fade_in(false)
                            .show(ctx, |ui| {
                                ui.horizontal(|ui| {
                                    ui.label("查找");
                                    let resp = ui.add(
                                        egui::TextEdit::singleline(&mut find)
                                            .desired_width(190.0)
                                            .hint_text("要查找的文字"),
                                    );
                                    if !find_was_open {
                                        resp.request_focus();
                                    }
                                    if resp.lost_focus()
                                        && ui.input(|i| i.key_pressed(egui::Key::Enter))
                                    {
                                        op = Some("find_next");
                                    }
                                });
                                ui.horizontal(|ui| {
                                    ui.label("替换");
                                    let resp = ui.add(
                                        egui::TextEdit::singleline(&mut replace)
                                            .desired_width(190.0)
                                            .hint_text("替换为"),
                                    );
                                    if resp.lost_focus()
                                        && ui.input(|i| i.key_pressed(egui::Key::Enter))
                                    {
                                        op = Some("replace_one");
                                    }
                                });
                                ui.add_space(4.0);
                                ui.horizontal(|ui| {
                                    if ui.button("下一个").clicked() {
                                        op = Some("find_next");
                                    }
                                    if ui.button("替换").clicked() {
                                        op = Some("replace_one");
                                    }
                                    if ui.button("全部替换").clicked() {
                                        op = Some("replace_all");
                                    }
                                    if ui.button("关闭").clicked() {
                                        close = true;
                                    }
                                });
                                if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                                    close = true;
                                }
                            });
                        if !open || close {
                            find_open = false;
                        }
                    }
                    if let Some(kind) = prompt {
                        match kind {
                            super::MindPrompt::Note
                            | super::MindPrompt::Summary
                            | super::MindPrompt::Frame => {
                                // 摘要 / 标注 / 外框都走确认浮窗，避免在功能区里直接改内容。
                                let frame_on = kind == super::MindPrompt::Frame
                                    && style.has_frame(self.mindmap_selected_index());
                                let title = match kind {
                                    super::MindPrompt::Note => "添加标注",
                                    super::MindPrompt::Summary => "添加摘要",
                                    _ if frame_on => "移除外框",
                                    _ => "添加外框",
                                };
                                let mut close = false;
                                egui::Window::new(title)
                                    .id(egui::Id::NULL.with("markd_mindmap_prompt"))
                                    .collapsible(false)
                                    .resizable(false)
                                    .fade_in(false)
                                    .anchor(egui::Align2::CENTER_TOP, egui::vec2(0.0, 120.0))
                                    .show(ctx, |ui| {
                                        if kind == super::MindPrompt::Frame {
                                            ui.label(if frame_on {
                                                "移除选中主题的虚线外框？"
                                            } else {
                                                "给选中主题添加虚线外框？"
                                            });
                                        } else {
                                            let resp = ui.add(
                                                egui::TextEdit::singleline(&mut prompt_text)
                                                    .desired_width(280.0)
                                                    .hint_text(match kind {
                                                        super::MindPrompt::Summary => {
                                                            "摘要文字（留空删除）"
                                                        }
                                                        _ => "标注文字（留空删除）",
                                                    }),
                                            );
                                            if prompt_was.is_none() {
                                                resp.request_focus();
                                            }
                                            if resp.lost_focus()
                                                && ui.input(|i| {
                                                    i.key_pressed(egui::Key::Enter)
                                                })
                                            {
                                                close = true;
                                                op = Some(match kind {
                                                    super::MindPrompt::Summary => "summary",
                                                    _ => "note",
                                                });
                                            }
                                        }
                                        ui.add_space(4.0);
                                        ui.horizontal(|ui| {
                                            if ui.button("确定").clicked() {
                                                close = true;
                                                op = Some(match kind {
                                                    super::MindPrompt::Note => "note",
                                                    super::MindPrompt::Summary => "summary",
                                                    _ => "frame",
                                                });
                                            }
                                            if ui.button("取消").clicked() {
                                                close = true;
                                            }
                                        });
                                        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                                            close = true;
                                        }
                                    });
                                if close {
                                    prompt = None;
                                }
                            }
                            _ => {
                                // 链接 / 水印继续用顶部行内输入条。
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(kind.title());
                                    ui.add(
                                        egui::TextEdit::singleline(&mut prompt_text)
                                            .desired_width(240.0)
                                            .hint_text(match kind {
                                                super::MindPrompt::Link => "https://…",
                                                _ => "留空则清除水印",
                                            }),
                                    );
                                    if ui.button("确定").clicked() {
                                        op = Some(match kind {
                                            super::MindPrompt::Link => "link",
                                            _ => "watermark",
                                        });
                                    }
                                    if ui.button("取消").clicked() {
                                        prompt = None;
                                    }
                                });
                            }
                        }
                    }
                    ui.separator();
                    // 画布/大纲跟着窗口高度走：窗口拉高就一起变高，拉矮则保留 180 的下限。
                    // 之前这里把高度钳在 330，拖窗口时内容不再增长，窗口会被自动缩回去。
                    // 底部为「取消 / 插入」页脚预留 40px，避免画布压住主按钮。
                    let panel_h = (ui.available_height() - 80.0).max(180.0);
                    let canvas_h = (panel_h - 28.0).max(120.0);
                    // 横向排布里的 ui.separator() 会伸展到整个可用高度，
                    // 在自动定尺寸的窗口里会把画布行撑到屏幕底部；改用定高竖线。
                    ui.horizontal_top(|ui| {
                        if !collapsed {
                            ui.allocate_ui_with_layout(
                                egui::vec2(220.0, panel_h),
                                egui::Layout::top_down(egui::Align::LEFT),
                                |ui| {
                                    ui.horizontal(|ui| {
                                        if ui.button("收起大纲").clicked() {
                                            collapsed = true;
                                        }
                                        ui.label(
                                            egui::RichText::new("大纲（4 空格 = 一级）")
                                                .small()
                                                .color(theme.dim),
                                        )
                                        .on_hover_text(
                                            "双击画布节点可直接改文字；单击选中后可加子节点 / 同级。",
                                        );
                                    });
                                    let resp = ui.add_sized(
                                        [210.0, (panel_h - 90.0).max(100.0)],
                                        egui::TextEdit::multiline(
                                            &mut self.mindmap_dialog.text,
                                        )
                                        .desired_width(210.0)
                                        // 快捷样式面板展开时，大纲只读，避免误改内容。
                                        .interactive(!settings_open)
                                        .hint_text("中心主题\n    子节点"),
                                    );
                                    if self.mindmap_dialog.focus_text {
                                        resp.request_focus();
                                        self.mindmap_dialog.focus_text = false;
                                    }
                                    ui.add_space(4.0);
                                    // 快捷样式面板展开时，大纲动作也一并禁用。
                                    ui.add_enabled_ui(!settings_open, |ui| {
                                        ui.horizontal_wrapped(|ui| {
                                            if ui.button("＋子节点").clicked() {
                                                op = Some("child");
                                            }
                                            if ui.button("＋同级").clicked() {
                                                op = Some("sibling");
                                            }
                                            if ui.button("删除").clicked() {
                                                op = Some("remove");
                                            }
                                            if ui.button("降级").clicked() {
                                                op = Some("indent");
                                            }
                                            if ui.button("升级").clicked() {
                                                op = Some("outdent");
                                            }
                                        });
                                        ui.horizontal(|ui| {
                                            if ui.button("恢复示例").clicked() {
                                                op = Some("reset");
                                            }
                                            if ui
                                                .button("自动对齐")
                                                .on_hover_text("清除手动拖动，整棵树回到等距自动版式")
                                                .clicked()
                                            {
                                                op = Some("reset_pos");
                                            }
                                        });
                                    });
                                },
                            );
                        }
                        // 竖线固定为内容区高度，避免把整行撑高；大纲收起时整条画布不再留分隔线。
                        if !collapsed {
                            let (sep, _) = ui
                                .allocate_exact_size(egui::vec2(7.0, panel_h), egui::Sense::hover());
                            ui.painter().vline(
                                sep.center().x,
                                sep.y_range(),
                                egui::Stroke::new(1.0, theme.border),
                            );
                        }
                        ui.vertical(|ui| {
                            ui.horizontal(|ui| {
                                ui.label(egui::RichText::new("画布").color(theme.dim))
                                    .on_hover_text(
                                        "拖动节点可移动并自动吸附；空白处拖动平移；Tab 子主题 / Enter 同级 / F2 编辑 / 右键更多。",
                                    );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if ui
                                            .button("自动对齐")
                                            .on_hover_text("清除手动拖动，整棵树回到等距自动版式")
                                            .clicked()
                                        {
                                            op = Some("reset_pos");
                                        }
                                    },
                                );
                            });
                            let zoom_mod = ctx.input(|i| i.modifiers.command || i.modifiers.ctrl);
                            let scroll_out = egui::ScrollArea::both()
                                .auto_shrink([false, false])
                                // 拖动交给画布里的节点 / 空白平移逻辑；Ctrl/⌘+滚轮留给缩放。
                                .scroll_source(egui::scroll_area::ScrollSource {
                                    drag: egui::scroll_area::DragScroll::Never,
                                    // 样式面板展开时滚轮归面板，画布不再滚动 / 缩放。
                                    mouse_wheel: !zoom_mod && !settings_open,
                                    ..Default::default()
                                })
                                .max_height(canvas_h)
                                .scroll_offset(scroll)
                                .show(ui, |ui| {
                                    if zoom_mod && !settings_open {
                                        let wheel = ui.input(|i| i.smooth_scroll_delta.y);
                                        if wheel != 0.0 && ui.rect_contains_pointer(ui.clip_rect()) {
                                            zoom = (zoom * (1.0 + wheel * 0.0012)).clamp(0.4, 2.5);
                                        }
                                    }
                                    let out = crate::render::mindmap_canvas(
                                        ui,
                                        &self.mindmap_dialog.text,
                                        &theme,
                                        &style,
                                        self.mindmap_dialog.selected_line,
                                        zoom,
                                        Some(canvas_h),
                                    );
                                    canvas_hovered = out.response.hovered() && !settings_open;
                                    if !settings_open && let Some(hit) = out.secondary_clicked {
                                        self.mindmap_dialog.selected_line = Some(hit.line);
                                    }
                                    let menu_on_root =
                                        self.mindmap_dialog.selected_line == Some(0);
                                    if !settings_open
                                        && (out.secondary_clicked.is_some()
                                            || out.response.context_menu_opened())
                                    {
                                        out.response.context_menu(|ui| {
                                            if ui.button("✎ 编辑主题").clicked() {
                                                context_edit = true;
                                                ui.close();
                                            }
                                            if ui.button("＋ 新增子主题").clicked() {
                                                op = Some("child");
                                                ui.close();
                                            }
                                            if !menu_on_root
                                                && ui.button("↔ 新增同级主题").clicked()
                                            {
                                                op = Some("sibling");
                                                ui.close();
                                            }
                                            if !menu_on_root
                                                && ui.button("🗑 删除主题").clicked()
                                            {
                                                op = Some("remove");
                                                ui.close();
                                            }
                                        });
                                    }
                                    clicked = if settings_open {
                                        None
                                    } else {
                                        out.clicked.map(|h| (h.line, h.rect))
                                    };
                                    double_clicked = if settings_open {
                                        None
                                    } else {
                                        out.double_clicked.map(|h| (h.line, h.rect))
                                    };
                                    nodes = out.nodes.iter().map(|h| (h.line, h.rect)).collect();
                                    content_size = out.content_size;
                                    canvas_origin = out.rect.min.to_vec2();
                                    if settings_open {
                                        // 只读：样式面板展开时画布只做展示。
                                    } else if pan_mode {
                                        ui.ctx().set_cursor_icon(if out.response.dragged() {
                                            egui::CursorIcon::Grabbing
                                        } else {
                                            egui::CursorIcon::Grab
                                        });
                                    } else if out.hovered.is_some() {
                                        ui.ctx().set_cursor_icon(if out.response.dragged() {
                                            egui::CursorIcon::Grabbing
                                        } else {
                                            egui::CursorIcon::Grab
                                        });
                                    }
                                    if !settings_open
                                        && !pan_mode
                                        && let Some(hit) = out.drag_started
                                    {
                                        let origin =
                                            (hit.rect.center() - out.rect.min.to_vec2()).to_vec2();
                                        let pointer = ui
                                            .input(|i| i.pointer.press_origin())
                                            .unwrap_or_default();
                                        if hit.line == 0 {
                                            self.mindmap_dialog.drag_scroll0 = scroll;
                                        }
                                        drag_start = Some((
                                            hit.line,
                                            origin,
                                            pointer,
                                            hit.rect.size() / 2.0,
                                        ));
                                    } else if !settings_open && out.response.drag_started() {
                                        // 没命中节点时按在空白画布上拖动 = 平移整个画布。
                                        pan_start = ui.input(|i| i.pointer.press_origin());
                                        pan_origin = scroll;
                                    }
                                });
                            scroll = scroll_out.state.clamped_offset();
                            viewport_size = scroll_out.inner_rect.size();
                            canvas_rect = scroll_out.inner_rect;
                            // 打开后的第一帧按真实内容尺寸居中，之后把滚动权完全交给用户。
                            if !self.mindmap_dialog.canvas_centered && content_size.x > 0.0 {
                                let view = viewport_size;
                                scroll =
                                    (content_size - view).max(egui::Vec2::ZERO) * 0.5;
                                self.mindmap_dialog.canvas_scroll = scroll;
                                self.mindmap_dialog.canvas_centered = true;
                            }
                        });
                        let settings_anim = ui.ctx().animate_bool_with_time(
                            egui::Id::unique(("markd_mindmap_settings", seq)),
                            settings_open,
                            0.18,
                        );
                        // 记录本帧展开进度：窗口外的快捷按钮据此同步左移。
                        settings_anim_now = settings_anim;
                        if settings_anim > 0.001 && canvas_rect.width() > 80.0 {
                            // 样式面板浮在画布上方，从快捷按钮左侧向左展开：
                            // 不占布局宽度，窗口不会被撑大，也不会跑到窗口外被挡住。
                            const PANEL_W: f32 = 300.0;
                            let visible_w = PANEL_W * settings_anim;
                            // 面板右边缘固定，展开时向左生长；快捷按钮吸附在它左边一起移动。
                            let right = canvas_rect.right() - 8.0;
                            let top = canvas_rect.top() + 8.0;
                            let height = (canvas_rect.height() - 16.0).max(140.0);
                            let slot = egui::Rect::from_min_max(
                                egui::pos2(right - visible_w, top),
                                egui::pos2(right, top + height),
                            );
                            let content_rect = egui::Rect::from_min_size(
                                egui::pos2(slot.right() - PANEL_W, slot.top()),
                                egui::vec2(PANEL_W, height),
                            )
                            // 参考图里的观感：四周留白更宽，别贴边。
                            .shrink2(egui::vec2(16.0, 14.0));
                            let mut panel = ui.new_child(
                                egui::UiBuilder::new()
                                    .max_rect(content_rect)
                                    .layout(egui::Layout::top_down(egui::Align::LEFT)),
                            );
                            let ui = &mut panel;
                            ui.set_clip_rect(slot.intersect(ui.clip_rect()));
                            ui.set_opacity(settings_anim);
                            // 统一把行距、按钮内边距放大，避免之前那种挤在一起的观感。
                            ui.spacing_mut().item_spacing = egui::vec2(10.0, 10.0);
                            ui.spacing_mut().button_padding = egui::vec2(12.0, 6.0);
                            ui.spacing_mut().interact_size.y = 30.0;
                            ui.painter().rect_filled(
                                slot,
                                egui::CornerRadius::same(6),
                                theme.panel,
                            );
                            ui.painter().rect_stroke(
                                slot,
                                egui::CornerRadius::same(6),
                                egui::Stroke::new(1.0, theme.border),
                                egui::StrokeKind::Inside,
                            );
                                    ui.horizontal(|ui| {
                                        for (i, label) in
                                            ["画布样式", "主题样式"].into_iter().enumerate()
                                        {
                                            let active = settings_tab as usize == i;
                                            let resp = ui.add(
                                                egui::Button::new(
                                                    egui::RichText::new(label)
                                                        .size(15.0)
                                                        .color(if active {
                                                            theme.accent
                                                        } else {
                                                            theme.text
                                                        })
                                                        .strong(),
                                                )
                                                .frame(false),
                                            );
                                            if active {
                                                ui.painter().line_segment(
                                                    [
                                                        egui::pos2(
                                                            resp.rect.left(),
                                                            resp.rect.bottom() + 4.0,
                                                        ),
                                                        egui::pos2(
                                                            resp.rect.right(),
                                                            resp.rect.bottom() + 4.0,
                                                        ),
                                                    ],
                                                    egui::Stroke::new(2.0, theme.accent),
                                                );
                                            }
                                            if resp.clicked() {
                                                settings_tab = i as u8;
                                            }
                                            ui.add_space(14.0);
                                        }
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                if ui
                                                    .add(
                                                        egui::Button::new(
                                                            egui::RichText::new("×").size(18.0),
                                                        )
                                                        .frame(false),
                                                    )
                                                    .clicked()
                                                {
                                                    settings_open = false;
                                                }
                                            },
                                        );
                                    });
                                    ui.separator();
                                    egui::ScrollArea::vertical()
                                        .id_salt(("mindmap_settings_scroll", settings_tab))
                                        .auto_shrink([false, false])
                                        .show(ui, |ui| {
                                    if settings_tab == 0 {
                                        ui.add_space(2.0);
                                        ui.label(egui::RichText::new("骨架").size(15.0).strong());
                                        ui.add_space(10.0);
                                        // 当前骨架：名称 + 带缩略图的下拉，点开后再展开分组卡片。
                                        ui.horizontal(|ui| {
                                            ui.label(
                                                egui::RichText::new(
                                                    skeleton_family(style.skeleton),
                                                )
                                                .size(14.0),
                                            );
                                            ui.with_layout(
                                                egui::Layout::right_to_left(
                                                    egui::Align::Center,
                                                ),
                                                |ui| {
                                                    let (rect, resp) = ui.allocate_exact_size(
                                                        egui::vec2(150.0, 46.0),
                                                        egui::Sense::click(),
                                                    );
                                                    ui.painter().rect_filled(
                                                        rect,
                                                        8.0,
                                                        ui.visuals().extreme_bg_color,
                                                    );
                                                    ui.painter().rect_stroke(
                                                        rect,
                                                        8.0,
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
                                                    paint_mind_skeleton_glyph(
                                                        ui.painter(),
                                                        egui::Rect::from_min_max(
                                                            rect.min + egui::vec2(12.0, 8.0),
                                                            egui::pos2(
                                                                rect.right() - 30.0,
                                                                rect.bottom() - 8.0,
                                                            ),
                                                        ),
                                                        style.skeleton,
                                                        style.dir,
                                                        &theme,
                                                    );
                                                    ui.painter().text(
                                                        egui::pos2(
                                                            rect.right() - 16.0,
                                                            rect.center().y,
                                                        ),
                                                        egui::Align2::CENTER_CENTER,
                                                        "⌄",
                                                        egui::FontId::proportional(15.0),
                                                        theme.dim,
                                                    );
                                                    if resp.clicked() {
                                                        skeleton_open = !skeleton_open;
                                                    }
                                                    resp.on_hover_cursor(
                                                        egui::CursorIcon::PointingHand,
                                                    );
                                                },
                                            );
                                        });
                                        ui.add_space(16.0);
                                        ui.horizontal(|ui| {
                                            ui.label(egui::RichText::new("方向").size(14.0));
                                            ui.with_layout(
                                                egui::Layout::right_to_left(
                                                    egui::Align::Center,
                                                ),
                                                |ui| {
                                                    let dir_before = style.dir;
                                                    egui::ComboBox::from_id_salt(
                                                        "mindmap_dir",
                                                    )
                                                    .width(150.0)
                                                    .selected_text(style.dir.label())
                                                    .show_ui(ui, |ui| {
                                                        for dir in [
                                                            MindDir::Right,
                                                            MindDir::Left,
                                                            MindDir::Both,
                                                        ] {
                                                            ui.selectable_value(
                                                                &mut style.dir,
                                                                dir,
                                                                dir.label(),
                                                            );
                                                        }
                                                    });
                                                    if style.dir != dir_before {
                                                        // 换方向后旧的手动坐标不再适用。
                                                        style.clear_positions();
                                                    }
                                                },
                                            );
                                        });
                                        ui.add_space(16.0);
                                        ui.label(egui::RichText::new("配色").size(15.0).strong());
                                        ui.add_space(8.0);
                                        let (picker, picker_resp) = ui.allocate_exact_size(
                                            egui::vec2(ui.available_width(), 30.0),
                                            egui::Sense::click(),
                                        );
                                        let visuals = if picker_resp.hovered() {
                                            ui.visuals().widgets.hovered
                                        } else {
                                            ui.visuals().widgets.inactive
                                        };
                                        ui.painter().rect(
                                            picker,
                                            6.0,
                                            visuals.weak_bg_fill,
                                            visuals.bg_stroke,
                                            egui::StrokeKind::Inside,
                                        );
                                        let strip = egui::Rect::from_min_size(
                                            egui::pos2(picker.left() + 8.0, picker.center().y - 7.0),
                                            egui::vec2(112.0, 14.0),
                                        );
                                        paint_mind_palette(
                                            ui.painter(),
                                            strip,
                                            style.theme,
                                        );
                                        ui.painter().text(
                                            egui::pos2(picker.left() + 130.0, picker.center().y),
                                            egui::Align2::LEFT_CENTER,
                                            style.theme.label(),
                                            egui::FontId::proportional(13.0),
                                            ui.visuals().text_color(),
                                        );
                                        ui.painter().text(
                                            egui::pos2(picker.right() - 12.0, picker.center().y),
                                            egui::Align2::CENTER_CENTER,
                                            "⌄",
                                            egui::FontId::proportional(15.0),
                                            theme.dim,
                                        );
                                        let picker_resp =
                                            picker_resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                                        egui::Popup::menu(&picker_resp).show(|ui| {
                                            ui.set_min_width(250.0);
                                            for kind in MindThemeKind::ALL {
                                                let selected = style.theme == kind;
                                                if mind_palette_row(
                                                    ui, kind, selected, &theme,
                                                )
                                                .clicked()
                                                {
                                                    style.theme = kind;
                                                    style.bg = kind.canvas_bg();
                                                    style.clear_positions();
                                                    ui.close();
                                                }
                                            }
                                        });
                                        ui.add_space(16.0);
                                        ui.label(
                                            egui::RichText::new("画布背景").size(15.0).strong(),
                                        );
                                        ui.add_space(8.0);
                                        let bgs: [(&str, egui::Color32); 4] = [
                                            ("白", egui::Color32::WHITE),
                                            ("浅灰", egui::Color32::from_rgb(242, 244, 247)),
                                            ("米黄", egui::Color32::from_rgb(255, 247, 230)),
                                            ("深蓝", egui::Color32::from_rgb(31, 42, 68)),
                                        ];
                                        let current_bg = style.bg.unwrap_or(egui::Color32::WHITE);
                                        ui.horizontal_wrapped(|ui| {
                                            for (label, bg) in bgs {
                                                if ui
                                                    .selectable_label(current_bg == bg, label)
                                                    .clicked()
                                                {
                                                    style.bg = Some(bg);
                                                }
                                            }
                                        });
                                        ui.add_space(16.0);
                                        // 主题画廊：两列迷你思维导图预览，点卡片直接换配色。
                                        let card_w = (ui.available_width() - 10.0) * 0.5;
                                        for chunk in MindThemeKind::ALL.chunks(2) {
                                            ui.horizontal(|ui| {
                                                for &kind in chunk {
                                                    let (rect, resp) = ui.allocate_exact_size(
                                                        egui::vec2(card_w, 74.0),
                                                        egui::Sense::click(),
                                                    );
                                                    paint_mind_theme_card(
                                                        ui.painter(),
                                                        rect,
                                                        kind,
                                                        style.theme == kind,
                                                        &theme,
                                                    );
                                                    if resp.clicked() {
                                                        style.theme = kind;
                                                        style.bg = kind.canvas_bg();
                                                    }
                                                    resp.on_hover_text(kind.label());
                                                }
                                            });
                                            ui.add_space(10.0);
                                        }
                                        // 「创建风格」保存的会话内预设也显示成卡片。
                                        let customs = self.mindmap_dialog.custom_styles.clone();
                                        for (row_i, chunk) in customs.chunks(2).enumerate() {
                                            ui.horizontal(|ui| {
                                                for (col, preset) in chunk.iter().enumerate() {
                                                    let (rect, resp) = ui.allocate_exact_size(
                                                        egui::vec2(card_w, 74.0),
                                                        egui::Sense::click(),
                                                    );
                                                    paint_mind_theme_card(
                                                        ui.painter(),
                                                        rect,
                                                        preset.theme,
                                                        *preset == style,
                                                        &theme,
                                                    );
                                                    if resp.clicked() {
                                                        style = preset.clone();
                                                        style.clear_positions();
                                                    }
                                                    resp.on_hover_text(format!(
                                                        "自定义风格 {}",
                                                        row_i * 2 + col + 1
                                                    ));
                                                }
                                            });
                                            ui.add_space(10.0);
                                        }
                                        ui.add_space(6.0);
                                        ui.horizontal(|ui| {
                                            let gap = 10.0;
                                            let w = (ui.available_width() - gap) * 0.5;
                                            if ui
                                                .add_sized(
                                                    [w, 36.0],
                                                    egui::Button::new("创建风格"),
                                                )
                                                .clicked()
                                            {
                                                let mut preset = style.clone();
                                                preset.clear_positions();
                                                self.mindmap_dialog
                                                    .custom_styles
                                                    .push(preset);
                                            }
                                            if ui
                                                .add_sized(
                                                    [w, 36.0],
                                                    egui::Button::new("自定义风格"),
                                                )
                                                .clicked()
                                            {
                                                settings_tab = 1;
                                            }
                                        });
                                    } else {
                                        ui.label(egui::RichText::new("文本").strong());
                                        let mut size = style.font_size as i32;
                                        ui.horizontal(|ui| {
                                            ui.label("字号");
                                            if ui
                                                .add(
                                                    egui::DragValue::new(&mut size)
                                                        .range(10..=32)
                                                        .suffix(" pt"),
                                                )
                                                .changed()
                                            {
                                                style.font_size = size as u16;
                                            }
                                            if ui
                                                .selectable_label(style.bold, "B")
                                                .on_hover_text("加粗")
                                                .clicked()
                                            {
                                                style.bold = !style.bold;
                                            }
                                            if ui
                                                .selectable_label(style.italic, "I")
                                                .on_hover_text("斜体")
                                                .clicked()
                                            {
                                                style.italic = !style.italic;
                                            }
                                            if ui
                                                .selectable_label(style.underline, "U")
                                                .on_hover_text("下划线")
                                                .clicked()
                                            {
                                                style.underline = !style.underline;
                                            }
                                        });
                                        ui.horizontal(|ui| {
                                            ui.label("颜色");
                                            let text_colors: [(&str, Option<egui::Color32>); 6] = [
                                                ("默认", None),
                                                ("红", Some(egui::Color32::from_rgb(214, 92, 74))),
                                                ("橙", Some(egui::Color32::from_rgb(226, 142, 52))),
                                                ("绿", Some(egui::Color32::from_rgb(51, 132, 84))),
                                                ("蓝", Some(egui::Color32::from_rgb(58, 126, 201))),
                                                ("墨", Some(egui::Color32::from_rgb(31, 42, 68))),
                                            ];
                                            egui::ComboBox::from_id_salt("mindmap_text_color")
                                                .width(100.0)
                                                .selected_text(
                                                    text_colors
                                                        .iter()
                                                        .find(|(_, c)| *c == style.text_color)
                                                        .map(|(l, _)| *l)
                                                        .unwrap_or("默认"),
                                                )
                                                .show_ui(ui, |ui| {
                                                    for (label, color) in text_colors {
                                                        ui.selectable_value(
                                                            &mut style.text_color,
                                                            color,
                                                            label,
                                                        );
                                                    }
                                                });
                                        });
                                        ui.add_space(8.0);
                                        ui.separator();
                                        ui.label(egui::RichText::new("形状").strong());
                                        ui.add_space(2.0);
                                        let r = ui.add(egui::Button::new(format!(
                                            "{}  ▾",
                                            style.shape.label()
                                        )));
                                        egui::Popup::menu(&r).show(|ui| {
                                            mind_shape_grid(ui, &mut style, &theme);
                                        });
                                        let swatches = [
                                            egui::Color32::from_rgb(58, 126, 201),
                                            egui::Color32::from_rgb(214, 92, 74),
                                            egui::Color32::from_rgb(51, 132, 84),
                                            egui::Color32::from_rgb(31, 42, 68),
                                        ];
                                        ui.horizontal(|ui| {
                                            let label = match style.fill {
                                                Some(c) => format!("#{}", color_hex(c)),
                                                None => "跟随主题".to_string(),
                                            };
                                            if let Some(c) = style.fill {
                                                let (rect, _) = ui.allocate_exact_size(
                                                    egui::vec2(14.0, 14.0),
                                                    egui::Sense::hover(),
                                                );
                                                ui.painter().rect_filled(rect, 3.0, c);
                                            }
                                            let r = ui.add(egui::Button::new(format!(
                                                "节点背景  {label}  ▾"
                                            )));
                                            let recent = &mut self.mindmap_dialog.recent_colors;
                                            let hex = &mut self.mindmap_dialog.fill_hex;
                                            let more = &mut self.mindmap_dialog.picker_more;
                                            let ty = &mut self.mindmap_dialog.picker_type;
                                            egui::Popup::menu(&r).show(|ui| {
                                                mind_color_picker(
                                                    ui,
                                                    &mut style,
                                                    recent,
                                                    hex,
                                                    more,
                                                    ty,
                                                    &theme,
                                                );
                                            });
                                        });
                                        ui.add_space(4.0);
                                        let mut border_on = style.border.is_some();
                                        if ui.checkbox(&mut border_on, "边框").changed() {
                                            style.border = border_on.then(|| swatches[3]);
                                        }
                                        ui.horizontal(|ui| {
                                            ui.label("宽度");
                                            ui.add(
                                                egui::DragValue::new(&mut style.border_width)
                                                    .range(0.0..=8.0)
                                                    .speed(0.1),
                                            );
                                            for c in swatches {
                                                if ui
                                                    .add(
                                                        egui::Button::new(
                                                            egui::RichText::new("●")
                                                                .color(egui::Color32::WHITE),
                                                        )
                                                        .fill(c)
                                                        .min_size(egui::vec2(22.0, 16.0)),
                                                    )
                                                    .on_hover_text("边框颜色")
                                                    .clicked()
                                                {
                                                    style.border = Some(c);
                                                }
                                            }
                                        });
                                        ui.add_space(8.0);
                                        ui.separator();
                                        ui.label(egui::RichText::new("连线").strong());
                                        ui.add_space(2.0);
                                        ui.horizontal(|ui| {
                                            ui.label("宽度");
                                            ui.add(
                                                egui::DragValue::new(&mut style.line_width)
                                                    .range(0.0..=8.0)
                                                    .speed(0.1),
                                            );
                                            for c in swatches {
                                                if ui
                                                    .add(
                                                        egui::Button::new(
                                                            egui::RichText::new("●")
                                                                .color(egui::Color32::WHITE),
                                                        )
                                                        .fill(c)
                                                        .min_size(egui::vec2(22.0, 16.0)),
                                                    )
                                                    .on_hover_text("连线颜色")
                                                    .clicked()
                                                {
                                                    style.line = Some(c);
                                                }
                                            }
                                        });
                                    }
                                    });
                        }
                    });
                    // 骨架下拉：浮层向左侧展开，不挤占样式面板和画布。
                    if settings_open && skeleton_open {
                        let pop_w = 372.0;
                        let pop_h = (canvas_rect.height() - 8.0).clamp(180.0, 560.0);
                        let panel_left = canvas_rect.right() - 8.0 - 300.0;
                        // Frame 自带 12px 内边距，按外框宽度让开面板。
                        let x = (panel_left - pop_w - 24.0 - 12.0)
                            .max(canvas_rect.left() + 8.0);
                        let y = canvas_rect.top() + 8.0;
                        let area = egui::Area::new(
                            egui::Id::unique(("markd_mindmap_skeleton_menu", seq)),
                        )
                        .fixed_pos(egui::pos2(x, y))
                        .order(egui::Order::Foreground)
                        .show(ui.ctx(), |ui| {
                            egui::Frame::popup(ui.style())
                                .inner_margin(egui::Margin::same(12))
                                .corner_radius(8)
                                .show(ui, |ui| {
                                    ui.set_width(pop_w);
                                    egui::ScrollArea::vertical()
                                        .id_salt("mindmap_skeleton_menu_scroll")
                                        .max_height(pop_h)
                                        .auto_shrink([false, false])
                                        .show(ui, |ui| {
                                            let gap = 8.0;
                                            let card_w =
                                                (pop_w - gap * 2.0) / 3.0;
                                            for (group, cards) in SKELETON_GROUPS {
                                                ui.label(
                                                    egui::RichText::new(group)
                                                        .size(12.0)
                                                        .color(theme.dim),
                                                );
                                                ui.add_space(6.0);
                                                ui.horizontal_wrapped(|ui| {
                                                    for &(sk, dir, name) in cards {
                                                        let selected =
                                                            style.skeleton == sk
                                                                && (sk
                                                                    != MindSkeleton::Logic
                                                                    || style.dir == dir);
                                                        let (rect, resp) =
                                                            ui.allocate_exact_size(
                                                                egui::vec2(card_w, 62.0),
                                                                egui::Sense::click(),
                                                            );
                                                        paint_mind_skeleton_card(
                                                            ui.painter(),
                                                            rect,
                                                            sk,
                                                            dir,
                                                            name,
                                                            selected,
                                                            &theme,
                                                        );
                                                        if resp.clicked() {
                                                            style.skeleton = sk;
                                                            if sk
                                                                == MindSkeleton::Logic
                                                            {
                                                                style.dir = dir;
                                                            }
                                                            style.clear_positions();
                                                            skeleton_open = false;
                                                        }
                                                        resp.on_hover_text(name)
                                                            .on_hover_cursor(
                                                                egui::CursorIcon::PointingHand,
                                                            );
                                                    }
                                                });
                                                ui.add_space(12.0);
                                            }
                                        });
                                });
                        });
                        // 点画布空白处收起下拉；点选择器本身或面板其它控件不收起。
                        if ui.ctx().input(|i| i.pointer.any_click())
                            && let Some(pos) = ui.ctx().pointer_latest_pos()
                            && !area.response.rect.contains(pos)
                        {
                            let panel_rect = egui::Rect::from_min_max(
                                egui::pos2(panel_left, canvas_rect.top() + 8.0),
                                egui::pos2(canvas_rect.right() - 8.0, canvas_rect.bottom() - 8.0),
                            );
                            if !panel_rect.contains(pos) {
                                skeleton_open = false;
                            }
                        }
                    }
                    if !settings_open {
                        skeleton_open = false;
                    }
                    // 主操作放在底部状态栏上方：取消在左、插入/完成在右。
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        ui.with_layout(
                            egui::Layout::right_to_left(egui::Align::Center),
                            |ui| {
                                let primary = if is_edit { "完成" } else { "插入" };
                                let btn = egui::Button::new(
                                    egui::RichText::new(primary)
                                        .strong()
                                        .color(egui::Color32::WHITE),
                                )
                                .fill(theme.accent)
                                .min_size(egui::vec2(84.0, 30.0))
                                .corner_radius(6.0);
                                if ui
                                    .add(btn)
                                    .on_hover_text("确认并写入文档")
                                    .clicked()
                                {
                                    op = Some("insert");
                                }
                                ui.add_space(6.0);
                                if ui
                                    .add(
                                        egui::Button::new("取消")
                                            .min_size(egui::vec2(68.0, 30.0))
                                            .corner_radius(6.0),
                                    )
                                    .on_hover_text("放弃本次修改（Esc）")
                                    .clicked()
                                {
                                    op = Some("cancel");
                                }
                            },
                        );
                    });
                    // 底部状态栏：统计信息、视图工具和缩放统一放在窗口底部。
                    ui.add_space(2.0);
                    let bar_h = 26.0;
                    let (bar, _) = ui.allocate_exact_size(
                        egui::vec2(ui.available_width(), bar_h),
                        egui::Sense::hover(),
                    );
                    ui.painter().rect_filled(
                        bar,
                        egui::CornerRadius::same(4),
                        theme.panel,
                    );
                    ui.painter().hline(
                        bar.x_range(),
                        bar.top(),
                        egui::Stroke::new(1.0, theme.border),
                    );
                    let mut bar_ui = ui.new_child(
                        egui::UiBuilder::new()
                            .max_rect(bar.shrink2(egui::vec2(10.0, 2.0)))
                            .layout(egui::Layout::left_to_right(egui::Align::Center)),
                    );
                    let ui = &mut bar_ui;
                    let chars = self
                        .mindmap_dialog
                        .text
                        .chars()
                        .filter(|c| !c.is_whitespace())
                        .count();
                    let topics = self
                        .mindmap_dialog
                        .text
                        .lines()
                        .filter(|l| !l.trim().is_empty())
                        .count();
                    ui.label(egui::RichText::new(format!("字数：{chars}")).small());
                    ui.add_space(4.0);
                    ui.label(egui::RichText::new(format!("主题数：{topics}")).small());
                    if collapsed {
                        ui.add_space(4.0);
                        if ui
                            .button("展开大纲")
                            .on_hover_text("显示左侧大纲，画布会相应变窄")
                            .clicked()
                        {
                            collapsed = false;
                        }
                    }
                    ui.separator();
                    if ui
                        .selectable_label(pan_mode, egui::RichText::new("✋").size(13.0))
                        .on_hover_text("拖动模式：在画布任意位置拖动平移")
                        .clicked()
                    {
                        pan_mode = !pan_mode;
                    }
                    if ui
                        .button(egui::RichText::new("◎").size(13.0))
                        .on_hover_text("画布回到中心")
                        .clicked()
                    {
                        recenter = true;
                    }
                    if ui
                        .button(egui::RichText::new("⛶").size(13.0))
                        .on_hover_text("重置为 100% 并居中")
                        .clicked()
                    {
                        zoom = 1.0;
                        recenter = true;
                    }
                    ui.separator();
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            egui::RichText::new(format!("{:.0}%", zoom * 100.0)).small(),
                        );
                        if ui.button("＋").on_hover_text("放大画布").clicked() {
                            zoom = (zoom + 0.1).min(2.5);
                        }
                        ui.spacing_mut().slider_width = 150.0;
                        ui.add(
                            egui::Slider::new(&mut zoom, 0.4..=2.5)
                                .show_value(false)
                                .step_by(0.05),
                        );
                        if ui.button("－").on_hover_text("缩小画布").clicked() {
                            zoom = (zoom - 0.1).max(0.4);
                        }
                    });
                    });
                if let Some(inner) = window_resp
                    && !detached
                {
                    // 内置标题栏关掉后由这里记住位置：拖动增量与左上角缩放都算进去。
                    self.mindmap_dialog.pos = Some(inner.response.rect.min + drag_delta);
                }
                // 画布右上角的快捷样式按钮：白色圆角浮钮，点击展开右侧样式面板。
                // 按钮吸附在面板左边缘：面板向左展开时按钮跟着左移，收起时回到画布右上角。
                if canvas_rect.width() > 80.0 {
                    const PANEL_W: f32 = 300.0;
                    const BTN_GAP: f32 = 8.0;
                    let btn_size = 34.0;
                    let panel_left = canvas_rect.right() - 8.0 - PANEL_W * settings_anim_now;
                    let btn_pos =
                        egui::pos2(panel_left - BTN_GAP - btn_size, canvas_rect.top() + 8.0);
                    egui::Area::new(egui::Id::unique(("markd_mindmap_style_btn", seq)))
                        .fixed_pos(btn_pos)
                        .order(egui::Order::Foreground)
                        .show(ctx, |ui| {
                            let (rect, resp) = ui.allocate_exact_size(
                                egui::vec2(btn_size, btn_size),
                                egui::Sense::click(),
                            );
                            let painter = ui.painter();
                            painter.rect_filled(
                                rect.translate(egui::vec2(0.0, 1.5)).expand(1.0),
                                egui::CornerRadius::same(9),
                                egui::Color32::from_black_alpha(18),
                            );
                            painter.rect_filled(rect, egui::CornerRadius::same(8), theme.panel);
                            painter.rect_stroke(
                                rect,
                                egui::CornerRadius::same(8),
                                egui::Stroke::new(
                                    1.0,
                                    if settings_open {
                                        theme.accent
                                    } else {
                                        theme.border
                                    },
                                ),
                                egui::StrokeKind::Inside,
                            );
                            let c = rect.center();
                            for (i, dy) in [-5.5f32, 0.0, 5.5].into_iter().enumerate() {
                                let y = c.y + dy;
                                painter.line_segment(
                                    [egui::pos2(c.x - 8.0, y), egui::pos2(c.x + 8.0, y)],
                                    egui::Stroke::new(1.4, theme.text),
                                );
                                let knob = match i {
                                    0 => c.x + 4.5,
                                    1 => c.x - 3.5,
                                    _ => c.x + 1.0,
                                };
                                painter.circle_filled(egui::pos2(knob, y), 2.0, theme.accent);
                            }
                            if resp.clicked() {
                                settings_open = !settings_open;
                                if settings_open {
                                    // 进入只读预览：结束正在进行的节点编辑 / 拖动。
                                    self.mindmap_dialog.editing_line = None;
                                    self.mindmap_dialog.edit_rect = None;
                                    self.mindmap_dialog.drag = None;
                                }
                            }
                            resp.on_hover_text("样式 / 主题样式");
                        });
                }
                self.mindmap_dialog.style = style;
                self.mindmap_dialog.ribbon_tab = tab;
                self.mindmap_dialog.outline_collapsed = collapsed;
                self.mindmap_dialog.settings_open = settings_open;
                self.mindmap_dialog.settings_tab = settings_tab;
                self.mindmap_dialog.skeleton_open = skeleton_open;
                self.mindmap_dialog.zoom = zoom;
                self.mindmap_dialog.pan_mode = pan_mode;
                if recenter {
                    self.mindmap_dialog.canvas_scroll = egui::Vec2::ZERO;
                    self.mindmap_dialog.canvas_centered = false;
                }
                self.mindmap_dialog.find_open = find_open;
                self.mindmap_dialog.find = find.clone();
                self.mindmap_dialog.replace = replace.clone();
                self.mindmap_dialog.prompt = prompt;
                self.mindmap_dialog.prompt_text = prompt_text.clone();
                // 大纲输入框是直接改 text 的，这里按帧粒度补一份撤销快照。
                if self.mindmap_dialog.text != before_edit {
                    self.mindmap_record_undo(&before_edit);
                    // 增删节点会改变行号，旧的手动坐标可能落到别的节点上造成重叠。
                    self.mindmap_dialog.style.clear_positions();
                    // 摘要按节点文字重新锚定行号，结构变化后仍挂在原来的主题上。
                    self.mindmap_remap_summaries(&before_edit);
                    self.mindmap_remap_frames(&before_edit);
                    self.mindmap_remap_annotations(&before_edit);
                }
                if let Some((line, origin, pointer, half)) = drag_start {
                    self.mindmap_dialog.selected_line = Some(line);
                    self.mindmap_dialog.editing_line = None;
                    self.mindmap_dialog.drag = Some((line, origin, pointer, half));
                }
                if let Some((line, origin, pointer, half)) = self.mindmap_dialog.drag {
                    let released = ctx.input(|i| {
                        i.pointer.button_released(egui::PointerButton::Primary)
                            || !i.pointer.button_down(egui::PointerButton::Primary)
                    });
                    if released {
                        if line == 0 {
                            // 中心主题上下拖动只平移画布，不改变树的结构。
                            self.mindmap_dialog.drag = None;
                        } else if let Some(pos) = ctx.pointer_latest_pos() {
                            // 松手吸附：按落点重排兄弟，再回到自动布局的固定版式。
                            self.mindmap_drop_node(line, pos.y, &nodes);
                        } else {
                            self.mindmap_dialog.style.clear_positions();
                            self.mindmap_dialog.drag = None;
                        }
                    } else if let Some(pos) = ctx.pointer_latest_pos() {
                        if line == 0 {
                            // 按住中心主题拖动：整个画布上下左右平移，和桌面思维导图一致。
                            let target = self.mindmap_dialog.drag_scroll0 - (pos - pointer);
                            let max = (content_size - viewport_size).max(egui::Vec2::ZERO);
                            scroll =
                                egui::vec2(target.x.clamp(0.0, max.x), target.y.clamp(0.0, max.y));
                        } else {
                            // 拖动时实时吸附：接近同层节点就对齐列，接近兄弟就对齐行。
                            let free = origin + (pos - pointer);
                            let center =
                                self.mindmap_snap_node_center(line, free, &nodes, canvas_origin);
                            self.mindmap_move_node(line, center, half);
                        }
                    }
                }
                self.mindmap_dialog.canvas_scroll = scroll;
                if let Some(start) = pan_start {
                    let released = ctx.input(|i| {
                        i.pointer.button_released(egui::PointerButton::Primary)
                            || !i.pointer.button_down(egui::PointerButton::Primary)
                    });
                    if !released && let Some(pos) = ctx.pointer_latest_pos() {
                        // 往右/下拖内容时，滚动偏移反向减小。
                        self.mindmap_dialog.canvas_scroll = pan_origin - (pos - start);
                    }
                }
                // MindMaster 风格：选中节点上方浮出快捷操作条。
                if self.mindmap_dialog.drag.is_none()
                    && !settings_open
                    && self.mindmap_dialog.editing_line.is_none()
                    && self.mindmap_dialog.prompt.is_none()
                    && let Some(line) = self.mindmap_dialog.selected_line
                    && let Some((_, rect)) = nodes.iter().find(|(l, _)| *l == line)
                    && rect.intersects(canvas_rect)
                {
                    let x = (rect.center().x - 70.0).clamp(
                        canvas_rect.left() + 4.0,
                        (canvas_rect.right() - 160.0).max(canvas_rect.left() + 4.0),
                    );
                    let y = if rect.top() - 38.0 < canvas_rect.top() + 4.0 {
                        rect.bottom() + 6.0
                    } else {
                        rect.top() - 38.0
                    };
                    egui::Area::new(egui::Id::unique(("markd_mindmap_node_tools", seq)))
                        .fixed_pos(egui::pos2(x, y))
                        .order(egui::Order::Foreground)
                        .show(ctx, |ui| {
                            egui::Frame::popup(ui.style())
                                .inner_margin(egui::Margin::same(4))
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        if ui
                                            .small_button("＋")
                                            .on_hover_text("新增子主题")
                                            .clicked()
                                        {
                                            op = Some("child");
                                        }
                                        if line != 0
                                            && ui
                                                .small_button("↔")
                                                .on_hover_text("新增同级主题")
                                                .clicked()
                                        {
                                            op = Some("sibling");
                                        }
                                        if ui.small_button("✎").on_hover_text("编辑主题").clicked()
                                        {
                                            context_edit = true;
                                        }
                                        if line != 0
                                            && ui
                                                .small_button("🗑")
                                                .on_hover_text("删除主题")
                                                .clicked()
                                        {
                                            op = Some("remove");
                                        }
                                    });
                                });
                        });
                }
                if self.mindmap_dialog.drag.is_none()
                    && !settings_open
                    && let Some((line, _)) = clicked
                {
                    // Cmd/Ctrl + 单击「🔗 URL」节点：直接在系统浏览器打开。
                    if ctx.input(|i| i.modifiers.command) {
                        let label = self
                            .mindmap_dialog
                            .text
                            .lines()
                            .nth(line)
                            .unwrap_or("")
                            .trim()
                            .to_string();
                        if let Some(url) = label.trim().strip_prefix("🔗 ") {
                            let url = url.trim();
                            if !url.is_empty() {
                                ctx.open_url(egui::OpenUrl::new_tab(url));
                            }
                        }
                    }
                    self.mindmap_dialog.selected_line = Some(line);
                }
                if let Some((line, rect)) = double_clicked {
                    self.mindmap_begin_edit(line, rect);
                }
                if context_edit
                    && let Some(line) = self.mindmap_dialog.selected_line
                    && let Some((_, rect)) = nodes.iter().find(|(l, _)| *l == line)
                {
                    self.mindmap_begin_edit(line, *rect);
                }
                if let (Some(_), Some(rect)) = (
                    self.mindmap_dialog.editing_line,
                    self.mindmap_dialog.edit_rect,
                ) {
                    let mut commit = false;
                    let mut cancel_edit = false;
                    egui::Area::new(egui::Id::NULL.with("markd_mindmap_inline_edit"))
                        .fixed_pos(rect.min)
                        .show(ctx, |ui| {
                            let response = ui.add(
                                egui::TextEdit::singleline(&mut self.mindmap_dialog.edit_buffer)
                                    .desired_width(rect.width().max(80.0)),
                            );
                            response.request_focus();
                            if ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                                commit = true;
                            }
                            if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                                cancel_edit = true;
                            }
                        });
                    if commit {
                        self.mindmap_commit_edit();
                    }
                    if cancel_edit {
                        self.mindmap_dialog.editing_line = None;
                        self.mindmap_dialog.edit_buffer.clear();
                        self.mindmap_dialog.edit_rect = None;
                    }
                }
                // MindMaster 常用快捷键：Tab 子主题、Enter 同级、Delete 删除、F2 编辑。
                if canvas_hovered
                    && !settings_open
                    && !ctx.egui_wants_keyboard_input()
                    && self.mindmap_dialog.editing_line.is_none()
                    && self.mindmap_dialog.prompt.is_none()
                    && !find_open
                {
                    let none = egui::Modifiers::NONE;
                    let selected = self.mindmap_dialog.selected_line;
                    if ctx.input_mut(|i| i.consume_key(none, egui::Key::Tab)) {
                        op = Some("child");
                    } else if ctx.input_mut(|i| i.consume_key(none, egui::Key::Enter)) {
                        // 中心主题没有同级，Enter 直接加子主题。
                        op = Some(if selected == Some(0) {
                            "child"
                        } else {
                            "sibling"
                        });
                    } else if ctx.input_mut(|i| i.consume_key(none, egui::Key::F2)) {
                        if let Some(line) = selected
                            && let Some((_, rect)) = nodes.iter().find(|(l, _)| *l == line)
                        {
                            self.mindmap_begin_edit(line, *rect);
                        }
                    } else if selected != Some(0)
                        && (ctx.input_mut(|i| i.consume_key(none, egui::Key::Delete))
                            || ctx.input_mut(|i| i.consume_key(none, egui::Key::Backspace)))
                    {
                        op = Some("remove");
                    }
                }
                let pre_op_text = self.mindmap_dialog.text.clone();
                if let Some(icon) = icon_pick {
                    self.mindmap_apply_icon(&icon);
                }
                if pick_image
                    && let Some(path) = rfd::FileDialog::new()
                        .set_title("选择图片")
                        .add_filter("图片", &["png", "jpg", "jpeg", "gif", "webp", "svg"])
                        .pick_file()
                {
                    let name = path
                        .file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_else(|| "图片".to_string());
                    self.mindmap_insert_child_label("🖼 ", &name);
                }
                if ai_expand {
                    self.mindmap_ai_expand();
                }
                match op {
                    Some("child") => self.mindmap_add_child(),
                    Some("sibling") => self.mindmap_add_sibling(),
                    Some("parent") => self.mindmap_add_parent(),
                    Some("remove") => self.mindmap_remove(),
                    Some("indent") => self.mindmap_shift(1),
                    Some("outdent") => self.mindmap_shift(-1),
                    Some("reset") => {
                        self.mindmap_dialog.text = super::tabs::MINDMAP_OUTLINE.to_string();
                        self.mindmap_dialog.selected_line = Some(0);
                    }
                    Some("reset_pos") => self.mindmap_reset_positions(),
                    Some("undo") => self.mindmap_undo(),
                    Some("redo") => self.mindmap_redo(),
                    Some("find_next") => self.mindmap_find_next(),
                    Some("replace_one") => self.mindmap_replace_one(),
                    Some("replace_all") => self.mindmap_replace_all(),
                    Some("note") => {
                        let text = self.mindmap_dialog.prompt_text.clone();
                        self.mindmap_add_annotation(&text);
                        self.mindmap_dialog.prompt = None;
                    }
                    Some("frame") => {
                        let idx = self.mindmap_selected_index();
                        self.mindmap_dialog.style.toggle_frame(idx);
                        self.mindmap_dialog.prompt = None;
                    }
                    Some("link") => {
                        let text = self.mindmap_dialog.prompt_text.clone();
                        self.mindmap_insert_child_label("🔗 ", &text);
                        self.mindmap_dialog.prompt = None;
                    }
                    Some("summary") => {
                        let text = self.mindmap_dialog.prompt_text.clone();
                        self.mindmap_add_summary(&text);
                        self.mindmap_dialog.prompt = None;
                    }
                    Some("watermark") => {
                        self.mindmap_dialog.style.watermark =
                            self.mindmap_dialog.prompt_text.trim().to_string();
                        self.mindmap_dialog.prompt = None;
                    }
                    Some("insert") => self.confirm_mindmap_dialog(),
                    _ => {}
                }
                if self.mindmap_dialog.text != pre_op_text
                    && !matches!(op, Some("undo" | "redo" | "insert" | "cancel"))
                {
                    self.mindmap_record_undo(&pre_op_text);
                }
                if let Some(svg) = export_svg
                    && let Some(path) = rfd::FileDialog::new()
                        .set_title("导出思维导图")
                        .set_file_name("mindmap.svg")
                        .add_filter("SVG", &["svg"])
                        .save_file()
                {
                    match std::fs::write(&path, svg) {
                        Ok(()) => self.status = format!("已导出图片：{}", path.display()),
                        Err(e) => self.status = format!("导出图片失败：{e}"),
                    }
                }
                if export_pdf {
                    self.confirm_mindmap_dialog();
                    if !self.mindmap_dialog.open {
                        self.export_pdf(ctx);
                    }
                }
                if op == Some("cancel") {
                    self.mindmap_dialog.style.clear_positions();
                    self.mindmap_dialog.drag = None;
                    self.mindmap_dialog.detached = false;
                    self.mindmap_dialog.open = false;
                }
            };
            if detached {
                let viewport_id = egui::ViewportId::from_hash_of("markd_mindmap_viewport");
                let builder = egui::ViewportBuilder::default()
                    .with_title("思维导图")
                    .with_inner_size([1100.0, 600.0])
                    .with_min_inner_size([820.0, 420.0])
                    .with_resizable(true);
                ctx.show_viewport_immediate(viewport_id, builder, |vctx, _| {
                    // 原生窗口的默认清屏色是黑的；先铺一层与对话框一致的底色，
                    // 缩放或 DPI 取整时也不会在边缘露出黑边。
                    let bg = vctx.style().visuals.window_fill;
                    vctx.layer_painter(egui::LayerId::background()).rect_filled(
                        vctx.content_rect(),
                        0.0,
                        bg,
                    );
                    draw(vctx);
                });
            } else {
                draw(ctx);
            }
        }

        // Pandoc 导出：左侧选格式，右侧定保存位置，确认后才交给后台进程。
        if self.pandoc_dialog.open {
            let mut open = true;
            let mut confirm = false;
            let mut cancel = false;
            let mut pick_dir = false;
            let theme = self.theme.clone();
            let selected = crate::pandoc::format_by_id(&self.pandoc_dialog.format_id)
                .copied()
                .unwrap_or_else(|| *crate::pandoc::format_by_id("html5").unwrap());
            // 预览路径只用于展示；真正的路径在「导出」时按当时的输入重算。
            let preview = Self::pandoc_export_target(
                &self.pandoc_dialog.dir,
                &self.pandoc_dialog.name,
                &selected,
            )
            .display()
            .to_string();
            if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                cancel = true;
            }
            egui::Window::new("Pandoc 导出")
                .collapsible(false)
                .resizable(false)
                .open(&mut open)
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .default_width(760.0)
                .max_height(560.0)
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        // 左栏：全部 pandoc 输出格式，按分组隔开，可滚动。
                        ui.allocate_ui_with_layout(
                            egui::vec2(230.0, 360.0),
                            egui::Layout::top_down(egui::Align::LEFT),
                            |ui| {
                                ui.label(RichText::new("导出格式").strong());
                                ui.add_space(4.0);
                                egui::ScrollArea::vertical()
                                    .auto_shrink([false, false])
                                    .max_height(326.0)
                                    .show(ui, |ui| {
                                        let mut last_group = None;
                                        for f in crate::pandoc::FORMATS {
                                            if last_group != Some(f.group) {
                                                if last_group.is_some() {
                                                    ui.separator();
                                                }
                                                ui.label(
                                                    RichText::new(f.group.label())
                                                        .small()
                                                        .strong()
                                                        .color(theme.dim),
                                                );
                                                last_group = Some(f.group);
                                            }
                                            if ui
                                                .selectable_label(
                                                    f.id == self.pandoc_dialog.format_id,
                                                    f.label,
                                                )
                                                .clicked()
                                            {
                                                self.pandoc_dialog.format_id = f.id.to_string();
                                            }
                                        }
                                    });
                            },
                        );
                        ui.separator();
                        // 右栏：保存位置、文件名与本次导出的预览。
                        ui.allocate_ui_with_layout(
                            egui::vec2(ui.available_width(), 360.0),
                            egui::Layout::top_down(egui::Align::LEFT),
                            |ui| {
                                ui.label(RichText::new("保存位置").strong());
                                ui.add_space(4.0);
                                ui.horizontal(|ui| {
                                    ui.add(
                                        egui::TextEdit::singleline(&mut self.pandoc_dialog.dir)
                                            .hint_text("留空则用当前工作目录")
                                            .desired_width(340.0),
                                    );
                                    if ui.button("选择…").clicked() {
                                        pick_dir = true;
                                    }
                                });
                                ui.add_space(8.0);
                                ui.label(RichText::new("文件名称").strong());
                                ui.add_space(4.0);
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.pandoc_dialog.name)
                                        .hint_text("不含扩展名")
                                        .desired_width(340.0),
                                );
                                ui.add_space(10.0);
                                ui.label(RichText::new("导出预览").strong());
                                ui.add_space(4.0);
                                ui.group(|ui| {
                                    ui.label(
                                        RichText::new(format!("格式：{}", selected.label)).small(),
                                    );
                                    ui.label(
                                        RichText::new(format!("文件：{preview}"))
                                            .small()
                                            .color(theme.dim),
                                    );
                                    if !selected.hint.is_empty() {
                                        ui.add_space(4.0);
                                        ui.label(
                                            RichText::new(selected.hint)
                                                .small()
                                                .color(theme.accent),
                                        );
                                    }
                                });
                                ui.add_space(6.0);
                                ui.label(
                                    RichText::new(
                                        "Pandoc 路径与额外参数可在「偏好设置 → 导出」里修改。",
                                    )
                                    .small()
                                    .color(theme.dim),
                                );
                            },
                        );
                    });
                    ui.separator();
                    ui.horizontal(|ui| {
                        if ui.button("导出").clicked() {
                            confirm = true;
                        }
                        if ui.button("取消").clicked() {
                            cancel = true;
                        }
                    });
                });
            // 原生目录对话框在 UI 闭包结束后调用，避免阻塞 egui 构建。
            if pick_dir {
                if let Some(p) = rfd::FileDialog::new()
                    .set_title("选择导出目录")
                    .pick_folder()
                {
                    self.pandoc_dialog.dir = p.to_string_lossy().to_string();
                }
            }
            if confirm {
                let name = self.pandoc_dialog.name.trim().to_string();
                if name.is_empty() {
                    self.status = "请填写文件名称".to_string();
                } else {
                    let target =
                        Self::pandoc_export_target(&self.pandoc_dialog.dir, &name, &selected);
                    self.pandoc_dialog.open = false;
                    self.export_with_pandoc(ctx, selected, target);
                }
            }
            if cancel || !open {
                self.pandoc_dialog.open = false;
            }
        }

        if self.table_dialog {
            let mut open = true;
            let mut confirm = false;
            let mut cancel = false;
            egui::Window::new("插入表格")
                .collapsible(false)
                .resizable(false)
                .open(&mut open)
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.label("行数");
                        ui.add(egui::DragValue::new(&mut self.table_rows).range(1..=100));
                        ui.label("列数");
                        ui.add(egui::DragValue::new(&mut self.table_cols).range(1..=20));
                    });
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if ui.button("插入").clicked() {
                            confirm = true;
                        }
                        if ui.button("取消").clicked() {
                            cancel = true;
                        }
                    });
                });
            if confirm {
                let src = table_template(self.table_rows, self.table_cols);
                editor::insert_template(&mut self.doc, &mut self.editor, &src);
                self.on_changed();
            }
            if confirm || cancel || !open {
                self.table_dialog = false;
            }
        }
    }
}
