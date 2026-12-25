//! 工具条「字体颜色」按钮的调色板弹窗。
//!
//! 视觉与操作参照 WPS / Office：自动、主题颜色、标准色、渐变填充、
//! 更多填充色（自定义颜色 + Hex + 预览）与取色器。

use super::*;

const POPUP_WIDTH: f32 = 284.0;
const POPUP_INNER: f32 = 12.0;
const SWATCH: f32 = 19.0;
const SWATCH_GAP: f32 = 4.0;
const GRAD_W: f32 = 21.0;
const GRAD_H: f32 = 20.0;
const GRID_ROW_H: f32 = 22.0;

/// 弹窗返回给应用层的动作。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum FontColorAction {
    Apply([u8; 3]),
    Auto,
    Eyedropper,
}

const THEME_COLORS: [[[u8; 3]; 10]; 6] = [
    [
        [255, 255, 255],
        [0, 0, 0],
        [232, 232, 233],
        [14, 39, 65],
        [22, 96, 130],
        [233, 114, 49],
        [26, 107, 37],
        [14, 158, 214],
        [160, 43, 146],
        [77, 168, 46],
    ],
    [
        [242, 242, 242],
        [128, 128, 128],
        [209, 209, 209],
        [220, 234, 248],
        [192, 228, 246],
        [252, 227, 214],
        [194, 241, 200],
        [202, 237, 251],
        [242, 207, 237],
        [217, 242, 208],
    ],
    [
        [217, 217, 217],
        [89, 89, 89],
        [174, 174, 174],
        [166, 202, 236],
        [131, 203, 235],
        [246, 198, 173],
        [131, 227, 145],
        [150, 220, 248],
        [228, 158, 221],
        [179, 229, 162],
    ],
    [
        [191, 191, 191],
        [64, 64, 64],
        [116, 116, 116],
        [78, 148, 217],
        [70, 176, 225],
        [242, 170, 133],
        [71, 212, 91],
        [97, 203, 244],
        [216, 110, 204],
        [142, 217, 115],
    ],
    [
        [166, 166, 166],
        [37, 37, 37],
        [58, 58, 58],
        [32, 94, 153],
        [15, 73, 98],
        [191, 79, 21],
        [19, 79, 27],
        [11, 119, 160],
        [121, 32, 110],
        [58, 126, 34],
    ],
    [
        [128, 128, 128],
        [13, 13, 13],
        [24, 24, 24],
        [23, 63, 100],
        [11, 48, 65],
        [127, 52, 13],
        [14, 54, 18],
        [10, 79, 107],
        [80, 21, 73],
        [39, 84, 24],
    ],
];

const STANDARD_COLORS: [[u8; 3]; 10] = [
    [193, 25, 0],
    [255, 38, 0],
    [255, 192, 2],
    [253, 251, 1],
    [146, 208, 81],
    [2, 175, 80],
    [1, 176, 240],
    [3, 111, 192],
    [0, 33, 96],
    [113, 48, 160],
];

/// 渐变填充预设：(起始色, 结束色)。
const GRADIENTS: [[([u8; 3], [u8; 3]); 9]; 4] = [
    [
        ([0, 0, 0], [66, 66, 66]),
        ([19, 92, 124], [86, 155, 184]),
        ([229, 107, 43], [250, 190, 146]),
        ([23, 103, 34], [102, 181, 103]),
        ([13, 151, 205], [133, 212, 239]),
        ([154, 42, 141], [215, 127, 203]),
        ([75, 161, 45], [169, 214, 111]),
        ([254, 109, 80], [255, 184, 167]),
        ([255, 243, 239], [255, 255, 255]),
    ],
    [
        ([255, 236, 87], [255, 249, 196]),
        ([97, 199, 241], [199, 234, 250]),
        ([132, 239, 193], [216, 251, 234]),
        ([31, 98, 191], [144, 182, 239]),
        ([151, 184, 240], [216, 229, 250]),
        ([237, 83, 95], [250, 172, 178]),
        ([255, 159, 128], [255, 212, 198]),
        ([247, 168, 83], [255, 220, 170]),
        ([201, 173, 229], [234, 222, 246]),
    ],
    [
        ([254, 222, 117], [255, 241, 194]),
        ([219, 219, 219], [246, 246, 246]),
        ([255, 200, 95], [255, 228, 174]),
        ([46, 168, 227], [157, 217, 243]),
        ([254, 96, 101], [250, 178, 181]),
        ([81, 140, 211], [171, 201, 239]),
        ([252, 149, 55], [255, 205, 151]),
        ([251, 127, 146], [255, 195, 203]),
        ([51, 120, 203], [156, 193, 235]),
    ],
    [
        ([29, 29, 29], [90, 90, 90]),
        ([255, 221, 212], [255, 244, 240]),
        ([190, 217, 195], [228, 240, 230]),
        ([224, 234, 245], [245, 249, 253]),
        ([222, 224, 232], [246, 247, 249]),
        ([115, 210, 228], [192, 234, 242]),
        ([194, 151, 243], [231, 211, 251]),
        ([248, 219, 156], [253, 241, 216]),
        ([240, 238, 216], [251, 250, 240]),
    ],
];

pub(super) fn rgb_hex(rgb: [u8; 3]) -> String {
    format!("{:02X}{:02X}{:02X}", rgb[0], rgb[1], rgb[2])
}

fn parse_hex_rgb(s: &str) -> Option<[u8; 3]> {
    let s = s.trim().trim_start_matches('#');
    if s.len() != 6 || !s.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let byte = |i: usize| u8::from_str_radix(&s[i..i + 2], 16).ok();
    Some([byte(0)?, byte(2)?, byte(4)?])
}

pub(super) fn prepare_custom_view(dialog: &mut FontColorDialog) {
    dialog.custom_rgb = dialog.rgb;
    dialog.hex_buf = rgb_hex(dialog.rgb);
}

pub(super) fn surface(theme: &Theme) -> egui::Color32 {
    if theme.kind.is_dark() {
        theme.panel
    } else {
        theme.bg
    }
}

pub(super) fn alpha(c: egui::Color32, a: f32) -> egui::Color32 {
    egui::Color32::from_rgba_unmultiplied(
        c.r(),
        c.g(),
        c.b(),
        (a.clamp(0.0, 1.0) * 255.0).round() as u8,
    )
}

pub(super) fn mix(a: egui::Color32, b: egui::Color32, t: f32) -> egui::Color32 {
    let t = t.clamp(0.0, 1.0);
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    egui::Color32::from_rgb(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()))
}

pub(super) fn popup_frame(theme: &Theme) -> egui::Frame {
    let shadow = egui::epaint::Shadow {
        offset: [0, 12],
        blur: 32,
        spread: 0,
        color: if theme.kind.is_dark() {
            egui::Color32::from_rgba_unmultiplied(0, 0, 0, 120)
        } else {
            egui::Color32::from_rgba_unmultiplied(20, 28, 50, 42)
        },
    };
    egui::Frame::new()
        .fill(surface(theme))
        .stroke(egui::Stroke::new(1.0, mix(theme.border, theme.text, 0.04)))
        .corner_radius(egui::CornerRadius::same(14))
        .inner_margin(egui::Margin::same(POPUP_INNER as i8))
        .shadow(shadow)
}

fn blend(a: [u8; 3], b: [u8; 3], t: f32) -> egui::Color32 {
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    egui::Color32::from_rgb(m(a[0], b[0]), m(a[1], b[1]), m(a[2], b[2]))
}

fn darken(c: [u8; 3], f: f32) -> egui::Color32 {
    egui::Color32::from_rgb(
        (c[0] as f32 * f) as u8,
        (c[1] as f32 * f) as u8,
        (c[2] as f32 * f) as u8,
    )
}

fn paint_gradient(painter: &egui::Painter, rect: egui::Rect, from: [u8; 3], to: [u8; 3]) {
    let bg = blend(from, to, 0.5);
    painter.rect_filled(rect, egui::CornerRadius::same(4), bg);
    let r = rect.shrink(1.0);
    let mut mesh = egui::Mesh::default();
    for (pos, color) in [
        (r.left_top(), blend(from, to, 0.0)),
        (r.right_top(), blend(from, to, 0.9)),
        (r.left_bottom(), darken(from, 0.78)),
        (r.right_bottom(), darken(to, 0.88)),
    ] {
        mesh.vertices.push(egui::epaint::Vertex {
            pos,
            uv: egui::epaint::WHITE_UV,
            color,
        });
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(1, 3, 2);
    painter.add(egui::Shape::mesh(mesh));
}

pub(super) fn subtle_divider(ui: &mut egui::Ui, theme: &Theme, before: f32, after: f32) {
    ui.add_space(before);
    let (rect, _) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 1.0), egui::Sense::hover());
    ui.painter()
        .rect_filled(rect, egui::CornerRadius::same(0), alpha(theme.border, 0.8));
    ui.add_space(after);
}

fn grid_cell_w(total_w: f32, cols: usize, gap: f32) -> f32 {
    (total_w - gap * (cols.saturating_sub(1)) as f32) / cols.max(1) as f32
}

fn color_swatch(
    ui: &mut egui::Ui,
    theme: &Theme,
    rgb: [u8; 3],
    selected: bool,
    cell_w: f32,
) -> egui::Response {
    let (cell, resp) = ui.allocate_exact_size(egui::vec2(cell_w, GRID_ROW_H), egui::Sense::click());
    let hover = ui
        .ctx()
        .animate_bool_with_time(resp.id.with("h"), resp.hovered(), 0.12);
    let down = resp.is_pointer_button_down_on();
    let p = ui.painter();
    if hover > 0.001 || down {
        let a = if down { 0.16 } else { 0.10 * hover };
        p.rect_filled(cell, egui::CornerRadius::same(7), alpha(theme.accent, a));
    }
    let scale = if down { 0.92 } else { 1.0 };
    let sw = egui::Rect::from_center_size(cell.center(), egui::Vec2::splat(SWATCH * scale));
    let radius = egui::CornerRadius::same(5);
    let fill = egui::Color32::from_rgb(rgb[0], rgb[1], rgb[2]);
    p.rect_filled(sw, radius, fill);
    let border = mix(theme.border, theme.text, 0.08);
    if selected {
        p.rect_stroke(
            sw.expand(1.5),
            egui::CornerRadius::same(6),
            egui::Stroke::new(1.8, theme.accent),
            egui::StrokeKind::Inside,
        );
    } else {
        p.rect_stroke(
            sw,
            radius,
            egui::Stroke::new(1.0, mix(border, theme.accent, 0.45 * hover)),
            egui::StrokeKind::Inside,
        );
    }
    if selected {
        // 选中色块中心点一个小勾，浅色/深色底都能看清。
        let lum = rgb[0] as f32 * 0.299 + rgb[1] as f32 * 0.587 + rgb[2] as f32 * 0.114;
        let ink = if lum > 150.0 {
            egui::Color32::from_gray(28)
        } else {
            egui::Color32::WHITE
        };
        let c = sw.center();
        let stroke = egui::Stroke::new(1.7, ink);
        p.line_segment(
            [c + egui::vec2(-3.4, 0.0), c + egui::vec2(-0.9, 2.5)],
            stroke,
        );
        p.line_segment(
            [c + egui::vec2(-0.9, 2.5), c + egui::vec2(3.6, -2.6)],
            stroke,
        );
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(format!("#{}", rgb_hex(rgb)))
}

fn gradient_swatch(
    ui: &mut egui::Ui,
    theme: &Theme,
    from: [u8; 3],
    to: [u8; 3],
    selected: bool,
    cell_w: f32,
) -> egui::Response {
    let (cell, resp) = ui.allocate_exact_size(egui::vec2(cell_w, GRID_ROW_H), egui::Sense::click());
    let hover = ui
        .ctx()
        .animate_bool_with_time(resp.id.with("h"), resp.hovered(), 0.12);
    let down = resp.is_pointer_button_down_on();
    let p = ui.painter();
    if hover > 0.001 || down {
        let a = if down { 0.16 } else { 0.10 * hover };
        p.rect_filled(cell, egui::CornerRadius::same(7), alpha(theme.accent, a));
    }
    let scale = if down { 0.92 } else { 1.0 };
    let r = egui::Rect::from_center_size(cell.center(), egui::vec2(GRAD_W * scale, GRAD_H * scale));
    paint_gradient(p, r, from, to);
    let border = mix(theme.border, theme.text, 0.08);
    if selected {
        p.rect_stroke(
            r.expand(1.5),
            egui::CornerRadius::same(6),
            egui::Stroke::new(1.8, theme.accent),
            egui::StrokeKind::Inside,
        );
    } else {
        p.rect_stroke(
            r,
            egui::CornerRadius::same(4),
            egui::Stroke::new(1.0, mix(border, theme.accent, 0.45 * hover)),
            egui::StrokeKind::Inside,
        );
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(format!("#{} → #{}", rgb_hex(from), rgb_hex(to)))
}

pub(super) fn section_label(ui: &mut egui::Ui, theme: &Theme, text: &str) {
    let (rect, _) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 16.0), egui::Sense::hover());
    ui.painter().text(
        egui::pos2(rect.left() + 1.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        text,
        egui::FontId::proportional(11.0),
        mix(theme.dim, theme.text, 0.28),
    );
}

fn auto_row(ui: &mut egui::Ui, theme: &Theme) -> egui::Response {
    let width = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, 34.0), egui::Sense::click());
    let hover = ui
        .ctx()
        .animate_bool_with_time(resp.id.with("h"), resp.hovered(), 0.13);
    let down = resp.is_pointer_button_down_on();
    let p = ui.painter();
    if hover > 0.001 || down {
        let a = if down { 0.16 } else { 0.09 * hover };
        p.rect_filled(rect, egui::CornerRadius::same(9), alpha(theme.accent, a));
    }
    let tile = egui::Rect::from_center_size(
        egui::pos2(rect.left() + 22.0, rect.center().y),
        egui::Vec2::splat(26.0),
    );
    p.rect_filled(
        tile,
        egui::CornerRadius::same(7),
        alpha(theme.accent, if hover > 0.5 || down { 0.15 } else { 0.09 }),
    );
    p.rect_stroke(
        tile,
        egui::CornerRadius::same(7),
        egui::Stroke::new(1.0, alpha(theme.accent, 0.18)),
        egui::StrokeKind::Inside,
    );
    p.text(
        egui::pos2(tile.center().x, tile.center().y - 3.0),
        egui::Align2::CENTER_CENTER,
        "A",
        egui::FontId::proportional(14.0),
        theme.text,
    );
    let bar = egui::Rect::from_center_size(
        egui::pos2(tile.center().x, tile.bottom() - 6.5),
        egui::vec2(12.0, 2.0),
    );
    p.rect_filled(bar, egui::CornerRadius::same(1), theme.accent);
    p.text(
        egui::pos2(rect.left() + 44.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        "自动",
        egui::FontId::proportional(13.0),
        theme.text,
    );
    p.text(
        egui::pos2(rect.right() - 8.0, rect.center().y),
        egui::Align2::RIGHT_CENTER,
        "默认文字颜色",
        egui::FontId::proportional(10.5),
        alpha(theme.dim, 0.78),
    );
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text("恢复默认字体颜色")
}

#[derive(Clone, Copy)]
enum RowIcon {
    ColorWheel,
    Palette,
    Eyedropper,
}

fn paint_row_icon(painter: &egui::Painter, center: egui::Pos2, icon: RowIcon, theme: &Theme) {
    match icon {
        RowIcon::ColorWheel => {
            let wheel = [
                egui::Color32::from_rgb(0xE5, 0x3A, 0x3A),
                egui::Color32::from_rgb(0xF2, 0x8C, 0x2E),
                egui::Color32::from_rgb(0xF2, 0xD2, 0x3A),
                egui::Color32::from_rgb(0x51, 0xC2, 0x5A),
                egui::Color32::from_rgb(0x34, 0xB8, 0xC8),
                egui::Color32::from_rgb(0x3A, 0x7E, 0xE0),
                egui::Color32::from_rgb(0x8A, 0x5C, 0xD8),
                egui::Color32::from_rgb(0xD6, 0x4E, 0xA8),
            ];
            let r = 7.4;
            for (i, color) in wheel.into_iter().enumerate() {
                let a0 = i as f32 / wheel.len() as f32 * std::f32::consts::TAU;
                let a1 = (i + 1) as f32 / wheel.len() as f32 * std::f32::consts::TAU;
                let mut pts = vec![center];
                for k in 0..4 {
                    let a = a0 + (a1 - a0) * k as f32 / 3.0;
                    pts.push(center + egui::vec2(a.cos(), a.sin()) * r);
                }
                painter.add(egui::Shape::convex_polygon(pts, color, egui::Stroke::NONE));
            }
            painter.circle_filled(center, 2.5, surface(theme));
        }
        RowIcon::Palette => {
            let stroke = egui::Stroke::new(1.3, theme.accent);
            painter.circle_stroke(center, 7.3, stroke);
            painter.circle_filled(center + egui::vec2(-2.7, -1.3), 1.25, theme.accent);
            painter.circle_filled(center + egui::vec2(0.2, -2.9), 1.25, theme.accent);
            painter.circle_filled(center + egui::vec2(2.9, -1.0), 1.25, theme.accent);
            painter.circle_filled(center + egui::vec2(-1.0, 2.9), 1.7, surface(theme));
            painter.circle_stroke(center + egui::vec2(-1.0, 2.9), 1.7, stroke);
        }
        RowIcon::Eyedropper => {
            let stroke = egui::Stroke::new(1.55, theme.accent);
            painter.line_segment(
                [
                    center + egui::vec2(-5.0, 5.0),
                    center + egui::vec2(2.5, -2.5),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    center + egui::vec2(-6.0, 6.0),
                    center + egui::vec2(-3.4, 3.6),
                ],
                egui::Stroke::new(1.9, theme.accent),
            );
            painter.circle_filled(center + egui::vec2(4.0, -4.0), 2.5, theme.accent);
            painter.line_segment(
                [
                    center + egui::vec2(0.0, -4.4),
                    center + egui::vec2(4.4, 0.0),
                ],
                egui::Stroke::new(1.2, theme.accent),
            );
        }
    }
}

fn action_row(
    ui: &mut egui::Ui,
    theme: &Theme,
    label: &str,
    icon: RowIcon,
    chevron: bool,
    tonal: bool,
) -> egui::Response {
    let width = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, 32.0), egui::Sense::click());
    let hover = ui
        .ctx()
        .animate_bool_with_time(resp.id.with("h"), resp.hovered(), 0.12);
    let down = resp.is_pointer_button_down_on();
    let p = ui.painter();
    let radius = egui::CornerRadius::same(8);
    let base_a = if tonal { 0.07 } else { 0.0 };
    let bg_a = if down {
        0.16
    } else if hover > 0.001 {
        base_a + 0.09 * hover
    } else {
        base_a
    };
    if bg_a > 0.001 {
        p.rect_filled(rect, radius, alpha(theme.accent, bg_a));
    }
    if tonal {
        p.rect_stroke(
            rect,
            radius,
            egui::Stroke::new(1.0, alpha(theme.accent, 0.16)),
            egui::StrokeKind::Inside,
        );
    }
    let tile = egui::Rect::from_center_size(
        egui::pos2(rect.left() + 22.0, rect.center().y),
        egui::Vec2::splat(24.0),
    );
    p.rect_filled(
        tile,
        egui::CornerRadius::same(7),
        mix(surface(theme), theme.accent, 0.12 + 0.05 * hover),
    );
    paint_row_icon(p, tile.center(), icon, theme);
    p.text(
        egui::pos2(rect.left() + 42.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        egui::FontId::proportional(12.5),
        if tonal {
            mix(theme.text, theme.accent, 0.25)
        } else {
            theme.text
        },
    );
    if chevron {
        let c = egui::pos2(rect.right() - 12.0 + hover * 1.2, rect.center().y);
        let stroke = egui::Stroke::new(1.4, mix(theme.dim, theme.accent, 0.45));
        p.line_segment(
            [c + egui::vec2(-2.2, -3.6), c + egui::vec2(1.3, 0.0)],
            stroke,
        );
        p.line_segment(
            [c + egui::vec2(1.3, 0.0), c + egui::vec2(-2.2, 3.6)],
            stroke,
        );
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn flat_text_button(ui: &mut egui::Ui, theme: &Theme, label: &str) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(56.0, 24.0), egui::Sense::click());
    let hover = ui
        .ctx()
        .animate_bool_with_time(resp.id.with("h"), resp.hovered(), 0.12);
    if hover > 0.001 {
        ui.painter().rect_filled(
            rect,
            egui::CornerRadius::same(7),
            alpha(theme.accent, 0.10 * hover),
        );
    }
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        label,
        egui::FontId::proportional(12.0),
        theme.accent,
    );
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn custom_view(
    ui: &mut egui::Ui,
    theme: &Theme,
    dialog: &mut FontColorDialog,
) -> Option<FontColorAction> {
    let mut picked = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        if flat_text_button(ui, theme, "‹ 返回").clicked() {
            dialog.custom_open = false;
        }
        ui.label(RichText::new("自定义颜色").size(13.5).color(theme.text));
    });
    subtle_divider(ui, theme, 6.0, 8.0);

    let preview = egui::Color32::from_rgb(
        dialog.custom_rgb[0],
        dialog.custom_rgb[1],
        dialog.custom_rgb[2],
    );
    section_label(ui, theme, "预览");
    egui::Frame::new()
        .fill(theme.bg)
        .stroke(egui::Stroke::new(1.0, alpha(theme.border, 0.9)))
        .corner_radius(egui::CornerRadius::same(10))
        .inner_margin(egui::Margin::symmetric(10, 12))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.vertical_centered(|ui| {
                ui.label(
                    RichText::new("Aa 文字颜色")
                        .size(18.0)
                        .strong()
                        .color(preview),
                );
            });
        });
    ui.add_space(8.0);

    section_label(ui, theme, "自定义颜色");
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 5.0;
        let mut srgb = dialog.custom_rgb;
        if ui.color_edit_button_srgb(&mut srgb).changed() {
            dialog.custom_rgb = srgb;
            dialog.hex_buf = rgb_hex(srgb);
        }
        ui.label(RichText::new("#").monospace().color(theme.dim));
        let hex_resp = ui.add(
            egui::TextEdit::singleline(&mut dialog.hex_buf)
                .desired_width(72.0)
                .char_limit(7)
                .font(egui::TextStyle::Monospace),
        );
        if hex_resp.changed()
            && let Some(rgb) = parse_hex_rgb(&dialog.hex_buf)
        {
            dialog.custom_rgb = rgb;
        }
    });
    ui.add_space(4.0);
    ui.spacing_mut().slider_width = 140.0;
    let mut c = egui::Color32::from_rgb(
        dialog.custom_rgb[0],
        dialog.custom_rgb[1],
        dialog.custom_rgb[2],
    );
    let before = c;
    let changed =
        egui::color_picker::color_picker_color32(ui, &mut c, egui::color_picker::Alpha::Opaque);
    if changed || c != before {
        dialog.custom_rgb = [c.r(), c.g(), c.b()];
        dialog.hex_buf = rgb_hex(dialog.custom_rgb);
    }
    subtle_divider(ui, theme, 6.0, 8.0);
    ui.horizontal(|ui| {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let apply = ui.add(
                egui::Button::new(RichText::new("应用").color(egui::Color32::WHITE))
                    .fill(theme.accent)
                    .corner_radius(8.0)
                    .min_size(egui::vec2(64.0, 28.0)),
            );
            if apply.clicked() {
                picked = Some(FontColorAction::Apply(dialog.custom_rgb));
            }
            let cancel = ui.add(
                egui::Button::new(RichText::new("取消").color(theme.text))
                    .fill(surface(theme))
                    .stroke(egui::Stroke::new(1.0, theme.border))
                    .corner_radius(8.0)
                    .min_size(egui::vec2(64.0, 28.0)),
            );
            if cancel.clicked() {
                dialog.custom_open = false;
            }
        });
    });
    picked
}

fn font_color_panel(
    ui: &mut egui::Ui,
    theme: &Theme,
    dialog: &mut FontColorDialog,
) -> Option<FontColorAction> {
    if dialog.custom_open {
        return custom_view(ui, theme, dialog);
    }
    let mut picked = None;
    ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
    ui.set_width(POPUP_WIDTH - POPUP_INNER * 2.0);

    if auto_row(ui, theme).clicked() {
        picked = Some(FontColorAction::Auto);
    }
    subtle_divider(ui, theme, 8.0, 8.0);

    let content_w = ui.available_width();
    let theme_cw = grid_cell_w(content_w, 10, SWATCH_GAP);
    section_label(ui, theme, "主题颜色");
    ui.add_space(5.0);
    for row in THEME_COLORS {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = SWATCH_GAP;
            for rgb in row {
                let resp = color_swatch(ui, theme, rgb, dialog.rgb == rgb, theme_cw);
                if resp.clicked() {
                    picked = Some(FontColorAction::Apply(rgb));
                }
            }
        });
        ui.add_space(2.0);
    }

    ui.add_space(8.0);
    section_label(ui, theme, "标准色");
    ui.add_space(5.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = SWATCH_GAP;
        for rgb in STANDARD_COLORS {
            let resp = color_swatch(ui, theme, rgb, dialog.rgb == rgb, theme_cw);
            if resp.clicked() {
                picked = Some(FontColorAction::Apply(rgb));
            }
        }
    });

    ui.add_space(10.0);
    section_label(ui, theme, "渐变填充");
    ui.add_space(5.0);
    let grad_cw = grid_cell_w(content_w, 9, SWATCH_GAP);
    for row in GRADIENTS {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = SWATCH_GAP;
            for (from, to) in row {
                let resp = gradient_swatch(ui, theme, from, to, dialog.rgb == from, grad_cw);
                if resp.clicked() {
                    picked = Some(FontColorAction::Apply(from));
                }
            }
        });
        ui.add_space(2.0);
    }

    ui.add_space(6.0);
    if action_row(ui, theme, "更多填充色", RowIcon::ColorWheel, true, true).clicked() {
        prepare_custom_view(dialog);
        dialog.custom_open = true;
    }
    subtle_divider(ui, theme, 4.0, 4.0);
    if action_row(
        ui,
        theme,
        "其他字体颜色(M)...",
        RowIcon::Palette,
        false,
        false,
    )
    .clicked()
    {
        prepare_custom_view(dialog);
        dialog.custom_open = true;
    }
    ui.add_space(2.0);
    if action_row(ui, theme, "取色器(E)", RowIcon::Eyedropper, false, false).clicked() {
        picked = Some(FontColorAction::Eyedropper);
    }

    if picked.is_none() {
        let (m, e) = ui.input(|i| {
            (
                i.key_pressed(egui::Key::M) && !i.modifiers.command && !i.modifiers.ctrl,
                i.key_pressed(egui::Key::E) && !i.modifiers.command && !i.modifiers.ctrl,
            )
        });
        if m {
            prepare_custom_view(dialog);
            dialog.custom_open = true;
        } else if e {
            picked = Some(FontColorAction::Eyedropper);
        }
    }
    picked
}

/// 在工具条「字体颜色」按钮下方展开调色板弹窗。
pub(super) fn font_color_popup(
    button: &egui::Response,
    theme: &Theme,
    dialog: &mut FontColorDialog,
) -> Option<FontColorAction> {
    let mut is_open = dialog.open;
    let mut picked = None;
    egui::Popup::from_response(button)
        .open_bool(&mut is_open)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .width(POPUP_WIDTH)
        .gap(4.0)
        .frame(popup_frame(theme))
        .show(|ui| {
            picked = font_color_panel(ui, theme, dialog);
        });
    dialog.open = is_open && picked.is_none();
    if picked.is_some() {
        dialog.open = false;
    }
    picked
}

/// 工具条折叠或不在「开始」页时，从菜单/快捷键打开的字体颜色退回到居中浮窗，
/// 复用同一套调色板内容。
pub(super) fn font_color_fallback(
    ctx: &egui::Context,
    theme: &Theme,
    dialog: &mut FontColorDialog,
) -> Option<FontColorAction> {
    if !dialog.open {
        return None;
    }
    let mut window_open = true;
    let mut picked = None;
    egui::Window::new("字体颜色")
        .collapsible(false)
        .resizable(false)
        .open(&mut window_open)
        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .show(ctx, |ui| {
            picked = font_color_panel(ui, theme, dialog);
        });
    if picked.is_some() || !window_open {
        dialog.open = false;
    }
    picked
}
