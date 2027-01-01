//! 终端面板里的小图标与绘制工具。
//!
//! 参考网页的图标是 14–18px 的手绘线性 SVG，这里用 Painter 直接按同样的尺寸
//! 与线条画出来，避免引入额外的图标资源。

use egui::{
    Align2, Color32, FontFamily, FontId, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, pos2, vec2,
};

use super::session::TermPalette;

pub(super) fn text_width(painter: &Painter, text: &str, font: FontId) -> f32 {
    painter
        .layout_no_wrap(text.to_owned(), font, Color32::WHITE)
        .size()
        .x
}

pub(super) fn truncate_text(painter: &Painter, text: &str, font: FontId, max_w: f32) -> String {
    if max_w <= 0.0 {
        return String::new();
    }
    if text_width(painter, text, font.clone()) <= max_w {
        return text.to_string();
    }
    let ellipsis = "…";
    let ell_w = text_width(painter, ellipsis, font.clone());
    let mut out = String::new();
    for ch in text.chars() {
        let mut cand = out.clone();
        cand.push(ch);
        let w = text_width(painter, &cand, font.clone());
        if w + ell_w > max_w {
            break;
        }
        out = cand;
    }
    out.push('…');
    out
}

pub(super) fn line(painter: &Painter, a: Pos2, b: Pos2, color: Color32, width: f32) {
    painter.line_segment([a, b], Stroke::new(width, color));
}

/// 画一条带圆头端点的折线。
pub(super) fn polyline(painter: &Painter, points: &[Pos2], color: Color32, width: f32) {
    if points.len() < 2 {
        return;
    }
    painter.add(Shape::line(points.to_vec(), Stroke::new(width, color)));
    if width >= 1.3 {
        let r = width / 2.0;
        for p in points {
            painter.circle_filled(*p, r, color);
        }
    }
}

pub(super) fn draw_check(painter: &Painter, center: Pos2, color: Color32, scale: f32) {
    // 12×12 坐标系里的对勾：(1.5,6.15) → (4.55,9.2) → (10.5,2.75)
    let origin = pos2(center.x - 6.0 * scale, center.y - 6.0 * scale);
    let pts = [
        origin + vec2(1.5, 6.15) * scale,
        origin + vec2(4.55, 9.2) * scale,
        origin + vec2(10.5, 2.75) * scale,
    ];
    polyline(painter, &pts, color, 1.65 * scale);
}

pub(super) fn draw_close(painter: &Painter, center: Pos2, size: f32, color: Color32, width: f32) {
    let h = size / 2.0;
    line(
        painter,
        center + vec2(-h, -h),
        center + vec2(h, h),
        color,
        width,
    );
    line(
        painter,
        center + vec2(h, -h),
        center + vec2(-h, h),
        color,
        width,
    );
}

pub(super) fn draw_plus(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let h = size / 2.0;
    line(
        painter,
        center + vec2(0.0, -h),
        center + vec2(0.0, h),
        color,
        1.5,
    );
    line(
        painter,
        center + vec2(-h, 0.0),
        center + vec2(h, 0.0),
        color,
        1.5,
    );
}

pub(super) fn draw_chevron_right(painter: &Painter, center: Pos2, color: Color32) {
    let pts = [
        center + vec2(-1.8, -3.5),
        center + vec2(2.0, 0.0),
        center + vec2(-1.8, 3.5),
    ];
    polyline(painter, &pts, color, 1.5);
}

pub(super) fn draw_chevron_up(
    painter: &Painter,
    center: Pos2,
    color: Color32,
    color_disabled: Color32,
    enabled: bool,
) {
    let c = if enabled { color } else { color_disabled };
    let pts = [
        center + vec2(-3.6, 1.7),
        center + vec2(0.0, -1.9),
        center + vec2(3.6, 1.7),
    ];
    polyline(painter, &pts, c, 1.5);
}

pub(super) fn draw_chevron_down(
    painter: &Painter,
    center: Pos2,
    color: Color32,
    color_disabled: Color32,
    enabled: bool,
) {
    let c = if enabled { color } else { color_disabled };
    let pts = [
        center + vec2(-3.6, -1.7),
        center + vec2(0.0, 1.9),
        center + vec2(3.6, -1.7),
    ];
    polyline(painter, &pts, c, 1.5);
}

/// 页签上的分屏小图标：两根竖条，右条是强调蓝。
pub(super) fn draw_tab_split(painter: &Painter, rect: Rect, pal: &TermPalette) {
    let gap = 2.0;
    let bar_w = (rect.width() - gap) / 2.0;
    let left = Rect::from_min_size(rect.min, vec2(bar_w, rect.height()));
    let right = Rect::from_min_size(
        pos2(rect.min.x + bar_w + gap, rect.min.y),
        vec2(bar_w, rect.height()),
    );
    painter.rect_filled(left, 0.6, pal.split_icon_dim);
    painter.rect_filled(right, 0.6, pal.split_icon_accent);
}

/// 「移到编辑区」后的编辑器风格页签图标：蓝色方块 + `>_`。
pub(super) fn draw_editor_icon(painter: &Painter, rect: Rect, pal: &TermPalette) {
    painter.rect_filled(rect, 3.0, pal.accent);
    let font = FontId::new(7.0, FontFamily::Monospace);
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        ">_",
        font,
        Color32::WHITE,
    );
}

/// 工具条：拆分终端（圆角矩形 + 中间竖线）。
/// 对应参考 SVG：rect x1.75 y3.25 w14.75 h11.9 rx3.35 + 竖线 M9 3.4v11.6。
pub(super) fn draw_split_button(painter: &Painter, center: Pos2, color: Color32) {
    let r = Rect::from_center_size(center + vec2(0.125, 0.2), vec2(14.75, 11.9));
    painter.rect_stroke(r, 3.35, Stroke::new(1.5, color), StrokeKind::Inside);
    line(
        painter,
        center + vec2(0.0, -5.6),
        center + vec2(0.0, 6.0),
        color,
        1.5,
    );
}

/// 工具条：最大化（两对向内箭头）。
/// 对应参考 SVG：M10 4.15h4.2v4M13.1 5.1 9.85 7.95M8 13.85H3.8v-4M4.9 12.9 8.15 10.05。
pub(super) fn draw_maximize_button(painter: &Painter, center: Pos2, color: Color32) {
    let c = center;
    let w = 1.4;
    // 右上角箭头（平头端点 / 直角折角）
    line(
        painter,
        c + vec2(1.0, -4.85),
        c + vec2(5.2, -4.85),
        color,
        w,
    );
    line(
        painter,
        c + vec2(5.2, -4.85),
        c + vec2(5.2, -0.85),
        color,
        w,
    );
    line(
        painter,
        c + vec2(4.1, -3.9),
        c + vec2(0.85, -1.05),
        color,
        w,
    );
    // 左下角箭头
    line(
        painter,
        c + vec2(-1.0, 4.85),
        c + vec2(-5.2, 4.85),
        color,
        w,
    );
    line(
        painter,
        c + vec2(-5.2, 4.85),
        c + vec2(-5.2, 0.85),
        color,
        w,
    );
    line(
        painter,
        c + vec2(-4.1, 3.9),
        c + vec2(-0.85, 1.05),
        color,
        w,
    );
}

/// 工具条：三个小方块「更多」（新参考里改为 2×2 直角色块，间距为 -4 / 0 / +5）。
pub(super) fn draw_more_button(painter: &Painter, center: Pos2, color: Color32) {
    for dx in [-4.0, 0.0, 5.0] {
        let r = Rect::from_min_size(center + vec2(dx - 1.0, -1.0), vec2(2.0, 2.0));
        painter.rect_filled(r, 0.0, color);
    }
}

/// 工具条：收起 / 展开（chevron + 横线；收起时整体倒转 180°）。
/// 对应参考 SVG：M4.05 3.95 8 7.55l3.95-3.6 + M3.9 10.9h8.2。
pub(super) fn draw_hide_button(painter: &Painter, center: Pos2, color: Color32, collapsed: bool) {
    let c = center;
    let dir = if collapsed { -1.0 } else { 1.0 };
    let pts = [
        c + vec2(-3.95, -4.05 * dir),
        c + vec2(0.0, -0.45 * dir),
        c + vec2(3.95, -4.05 * dir),
    ];
    polyline(painter, &pts, color, 1.5);
    line(
        painter,
        c + vec2(-4.1, 2.9 * dir),
        c + vec2(4.1, 2.9 * dir),
        color,
        1.5,
    );
}

/// 菜单里的 dock / tabs 示意小图标暂不需要；底部轻提示与弹窗阴影统一用这个。
pub(super) fn paint_shadow(painter: &Painter, rect: Rect, radius: u8, spread: f32, alpha: u8) {
    for i in 0..3 {
        let k = (3 - i) as f32 / 3.0;
        let grow = spread * k;
        let r = rect.expand(grow).translate(vec2(0.0, 2.0 + grow * 0.8));
        let a = ((alpha as f32) * (0.28 + 0.22 * (i as f32))).min(255.0) as u8;
        painter.rect_filled(r, radius as f32 + grow, Color32::from_black_alpha(a));
    }
}

/// 顶部工具条的按钮框：返回按钮前景色，由调用方画图标。
pub(super) struct IconButtonStyle {
    pub(super) fg: Color32,
}

pub(super) fn paint_icon_button(
    painter: &Painter,
    rect: Rect,
    hovered: bool,
    active: bool,
    pal: &TermPalette,
    fg_override: Option<Color32>,
) -> IconButtonStyle {
    let bg = if active {
        pal.menu_active
    } else if hovered {
        pal.hover_bg
    } else {
        Color32::TRANSPARENT
    };
    if bg != Color32::TRANSPARENT {
        painter.rect_filled(rect, 6.0, bg);
    }
    IconButtonStyle {
        fg: fg_override.unwrap_or(pal.icon),
    }
}
