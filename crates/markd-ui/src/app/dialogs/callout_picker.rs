//! 「插入 → 内容提示」弹窗：按参考页 `markdown-toolbar.html` 的 `.co-modal`
//! 1:1 复现：840×538 双栏卡片（左 312 类型列表 + 右实时预览与标题/正文表单）、
//! 顶部渐变标题区、底部快捷键提示 + 取消/插入按钮；支持 1–5 切换、↑↓ 循环、
//! Enter 提交、Esc 取消、按类型记住草稿、恢复默认、入场/退场动画。
//!
//! 状态存在 egui 临时内存里（按类型草稿 / 上次选中类型），关闭动画结束后清空。

use super::super::paint::{
    paint_crisp_bar, paint_crisp_rounded_fill, paint_crisp_rounded_stroke,
    paint_gradient_rounded, rounded_contour, submit_mesh,
};
use super::image_insert::{ImPalette, paint_soft_shadow};
use crate::ast::CalloutKind;
use egui::text::{LayoutJob, TextFormat};
use egui::{
    Align, Color32, CursorIcon, FontFamily, FontId, Id, Layout, Margin, Pos2, Rect, Sense, Stroke,
    UiBuilder, Vec2,
};
use std::sync::Arc;

const CARD_W: f32 = 840.0;
const HEAD_H: f32 = 82.0;
const MAIN_PAD_X: f32 = 24.0;
const MAIN_PAD_TOP: f32 = 18.0;
const MAIN_PAD_BOTTOM: f32 = 20.0;
const FOOT_H: f32 = 67.0;
const LEFT_W: f32 = 312.0;
const GAP: f32 = 18.0;
const SIDE_HEAD_H: f32 = 18.0;
const SIDE_HEAD_GAP: f32 = 9.0;
const OPT_W: f32 = 307.0;
const ROW_H: f32 = 58.0;
const ROW_GAP: f32 = 7.0;
/// 左侧列表（head 27 + padding 6 + 5×58 + 4×7）= 351。
const MAIN_CONTENT_H: f32 = SIDE_HEAD_H + SIDE_HEAD_GAP + 6.0 + 5.0 * ROW_H + 4.0 * ROW_GAP;
const MAIN_H: f32 = MAIN_PAD_TOP + MAIN_CONTENT_H + MAIN_PAD_BOTTOM;
const CARD_H: f32 = HEAD_H + MAIN_H + FOOT_H;
const OPEN_MS: f64 = 0.24;
const CLOSE_MS: f64 = 0.24;
const BOX_MS: f64 = 0.32;
const INSERT_DELAY_MS: f64 = 0.07;

const STATE_ID: &str = "markd_callout_picker_state";
const LAST_KIND_ID: &str = "markd_callout_picker_last_kind";
const TITLE_ID: &str = "markd_callout_picker_title_input";
const BODY_ID: &str = "markd_callout_picker_body_input";

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum CalloutPick {
    None,
    Pick {
        kind: CalloutKind,
        title: String,
        body: String,
    },
    /// 退场动画结束，调用方可以关闭弹窗。
    Closed,
}

struct CalloutMeta {
    kind: CalloutKind,
    short: &'static str,
    desc: &'static str,
    body: &'static str,
    rgb: (u8, u8, u8),
}

/// 顺序与参考页 `CALLOUT_ORDER = ['note','tip','important','warn','danger']` 一致。
const META: [CalloutMeta; 5] = [
    CalloutMeta {
        kind: CalloutKind::Note,
        short: "提醒",
        desc: "用于补充说明、背景信息，不打断正文。",
        body: "在这里补充背景信息或额外说明，可直接修改。",
        rgb: (0x3b, 0x82, 0xf6),
    },
    CalloutMeta {
        kind: CalloutKind::Tip,
        short: "建议",
        desc: "用于分享小技巧、最佳实践或额外建议。",
        body: "在这里写下建议、技巧或最佳实践，可直接修改。",
        rgb: (0x10, 0xb9, 0x81),
    },
    CalloutMeta {
        kind: CalloutKind::Important,
        short: "重要",
        desc: "用于突出必须重点关注的关键结论。",
        body: "在这里强调必须重点关注的关键结论。",
        rgb: (0x8b, 0x5c, 0xf6),
    },
    CalloutMeta {
        kind: CalloutKind::Caution,
        short: "注意",
        desc: "用于提醒潜在风险或需谨慎处理的操作。",
        body: "在这里提醒潜在风险或需要谨慎处理的操作。",
        rgb: (0xf5, 0x9e, 0x0b),
    },
    CalloutMeta {
        kind: CalloutKind::Warning,
        short: "警告",
        desc: "用于强调严重风险、禁止事项或损失后果。",
        body: "在这里说明严重风险、禁止事项或可能造成损失的情况。",
        rgb: (0xf4, 0x3f, 0x5e),
    },
];

fn base_color(i: usize) -> Color32 {
    let (r, g, b) = META[i].rgb;
    Color32::from_rgb(r, g, b)
}

#[derive(Clone)]
struct Draft {
    title: String,
    body: String,
}

fn seed(i: usize) -> Draft {
    Draft {
        title: META[i].short.to_string(),
        body: META[i].body.to_string(),
    }
}

#[derive(Clone)]
struct PickerState {
    opened_at: f64,
    closing_at: Option<f64>,
    kind: usize,
    drafts: [Draft; 5],
    pending: Option<(usize, String, String)>,
    emitted: bool,
    focus_title: bool,
    focus_anchor: bool,
}

impl PickerState {
    fn new(kind: usize, now: f64) -> Self {
        Self {
            opened_at: now,
            closing_at: None,
            kind: kind.min(4),
            drafts: std::array::from_fn(seed),
            pending: None,
            emitted: false,
            focus_title: false,
            focus_anchor: true,
        }
    }
}

fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("markd-bold".into()))
}

fn mono_bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("markd-code-bold".into()))
}

fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let m = |x: u8, y: u8| -> u8 { (x as f32 + (y as f32 - x as f32) * t).round() as u8 };
    Color32::from_rgba_unmultiplied(
        m(a.r(), b.r()),
        m(a.g(), b.g()),
        m(a.b(), b.b()),
        m(a.a(), b.a()),
    )
}

fn with_alpha(c: Color32, a: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), (c.a() as f32 * a.clamp(0.0, 1.0)).round() as u8)
}

fn rgb_alpha(c: Color32, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), a)
}

/// CSS `cubic-bezier(x1,y1,x2,y2)`：x 用二分/牛顿反解，y 作为缓动输出。
fn cubic_bezier(t: f32, x1: f32, y1: f32, x2: f32, y2: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    let bezier = |u: f32, p1: f32, p2: f32| -> f32 {
        let v = 1.0 - u;
        3.0 * v * v * u * p1 + 3.0 * v * u * u * p2 + u * u * u
    };
    let mut lo = 0.0_f32;
    let mut hi = 1.0_f32;
    let mut u = t;
    for _ in 0..18 {
        let x = bezier(u, x1, x2);
        if (x - t).abs() < 1e-4 {
            break;
        }
        if x < t {
            lo = u;
        } else {
            hi = u;
        }
        u = (lo + hi) * 0.5;
    }
    bezier(u, y1, y2)
}

fn ease_css(t: f32) -> f32 {
    cubic_bezier(t, 0.25, 0.1, 0.25, 1.0)
}

fn font_of(family: FontFamily, size: f32) -> FontId {
    FontId::new(size, family)
}

fn layout_text(
    painter: &egui::Painter,
    text: &str,
    font: FontId,
    color: Color32,
    letter_spacing: f32,
    line_height: Option<f32>,
    wrap_width: Option<f32>,
) -> Arc<egui::Galley> {
    let mut job = LayoutJob::default();
    job.wrap.max_width = wrap_width.unwrap_or(f32::INFINITY);
    job.append(
        text,
        0.0,
        TextFormat {
            font_id: font,
            color,
            extra_letter_spacing: letter_spacing,
            line_height,
            ..Default::default()
        },
    );
    painter.layout_job(job)
}

fn arc_points(c: Pos2, r: f32, a0: f32, a1: f32, n: usize) -> Vec<Pos2> {
    (0..=n)
        .map(|i| {
            let a = a0 + (a1 - a0) * i as f32 / n as f32;
            Pos2::new(c.x + r * a.cos(), c.y + r * a.sin())
        })
        .collect()
}

/// 仅顶部两角圆角的轮廓（用于标题区渐变裁剪）。
fn top_rounded_contour(rect: Rect, r: f32) -> Vec<Pos2> {
    let r = r.min(rect.width() * 0.5).min(rect.height());
    let mut pts = Vec::new();
    pts.push(rect.left_bottom());
    pts.extend(arc_points(
        Pos2::new(rect.left() + r, rect.top() + r),
        r,
        std::f32::consts::PI,
        std::f32::consts::PI * 1.5,
        12,
    ));
    pts.extend(arc_points(
        Pos2::new(rect.right() - r, rect.top() + r),
        r,
        std::f32::consts::PI * 1.5,
        std::f32::consts::PI * 2.0,
        12,
    ));
    pts.push(rect.right_bottom());
    pts
}

/// 仅底部两角圆角的轮廓（用于底栏背景裁剪）。
fn bottom_rounded_contour(rect: Rect, r: f32) -> Vec<Pos2> {
    let r = r.min(rect.width() * 0.5).min(rect.height());
    let mut pts = Vec::new();
    pts.push(rect.left_top());
    pts.push(Pos2::new(rect.left(), rect.bottom() - r));
    pts.extend(arc_points(
        Pos2::new(rect.left() + r, rect.bottom() - r),
        r,
        std::f32::consts::PI,
        std::f32::consts::PI * 0.5,
        12,
    ));
    pts.extend(arc_points(
        Pos2::new(rect.right() - r, rect.bottom() - r),
        r,
        std::f32::consts::PI * 0.5,
        0.0,
        12,
    ));
    pts.push(Pos2::new(rect.right(), rect.top()));
    pts
}

fn fill_contour_mesh(
    painter: &egui::Painter,
    pts: &[Pos2],
    center: Pos2,
    color_at: impl Fn(Pos2) -> Color32,
) {
    if pts.len() < 3 {
        return;
    }
    let mut mesh = egui::Mesh::default();
    mesh.vertices
        .push(egui::epaint::Vertex::untextured(center, color_at(center)));
    for &pt in pts {
        mesh.vertices
            .push(egui::epaint::Vertex::untextured(pt, color_at(pt)));
    }
    let n = pts.len() as u32;
    for i in 0..n {
        mesh.indices
            .extend_from_slice(&[0, 1 + i, 1 + (i + 1) % n]);
    }
    submit_mesh(painter, mesh);
}

/// 径向渐变光晕（CSS `radial-gradient(circle, color 0%, transparent 70%)`）。
fn paint_radial_glow(
    painter: &egui::Painter,
    center: Pos2,
    rx: f32,
    ry: f32,
    inner: Color32,
) {
    let n = 48usize;
    let clear = Color32::from_rgba_unmultiplied(inner.r(), inner.g(), inner.b(), 0);
    let mut mesh = egui::Mesh::default();
    mesh.vertices
        .push(egui::epaint::Vertex::untextured(center, inner));
    for k in 0..n {
        let a = k as f32 / n as f32 * std::f32::consts::TAU;
        mesh.vertices.push(egui::epaint::Vertex::untextured(
            Pos2::new(center.x + rx * 0.7 * a.cos(), center.y + ry * 0.7 * a.sin()),
            clear,
        ));
    }
    for k in 0..n {
        let a = k as f32 / n as f32 * std::f32::consts::TAU;
        mesh.vertices.push(egui::epaint::Vertex::untextured(
            Pos2::new(center.x + rx * a.cos(), center.y + ry * a.sin()),
            clear,
        ));
    }
    for k in 0..n {
        let k2 = (k + 1) % n;
        let (c, r0, r1) = (0, 1 + k as u32, 1 + k2 as u32);
        mesh.indices.extend_from_slice(&[c, r0, r1]);
        let (a0, a1) = (r0, r1);
        let (b0, b1) = (1 + n as u32 + k as u32, 1 + n as u32 + k2 as u32);
        mesh.indices.extend_from_slice(&[a0, b0, a1, a1, b0, b1]);
    }
    submit_mesh(painter, mesh);
}

/// 聚焦光圈：`box-shadow: 0 0 0 4px var(--glow)`（只画原框之外的 4px 环带）。
fn paint_focus_glow(painter: &egui::Painter, rect: Rect, radius: u8, glow: Color32) {
    let outer_rect = rect.expand(4.0);
    let outer_r = radius as f32 + 4.0;
    let inner_r = radius as f32;
    let outer = rounded_contour(outer_rect, outer_r);
    let inner = rounded_contour(rect, inner_r);
    let n = outer.len().min(inner.len());
    if n < 3 {
        return;
    }
    let mut mesh = egui::Mesh::default();
    for i in 0..n {
        mesh.vertices
            .push(egui::epaint::Vertex::untextured(outer[i], glow));
    }
    for i in 0..n {
        mesh.vertices
            .push(egui::epaint::Vertex::untextured(inner[i], glow));
    }
    for i in 0..n {
        let j = (i + 1) % n;
        let (o0, o1) = (i as u32, j as u32);
        let (i0, i1) = (n as u32 + i as u32, n as u32 + j as u32);
        mesh.indices.extend_from_slice(&[o0, o1, i0, o1, i1, i0]);
    }
    submit_mesh(painter, mesh);
}

fn paint_kbd(
    painter: &egui::Painter,
    rect: Rect,
    label: &str,
    pal: &ImPalette,
    bg: Color32,
    border: Color32,
    fg: Color32,
    size: f32,
) {
    paint_crisp_rounded_fill(painter, rect, 6, bg);
    paint_crisp_rounded_stroke(painter, rect, 6, 1.0, border);
    let g = layout_text(painter, label, mono_bold(size), fg, 0.0, None, None);
    painter.galley(
        Pos2::new(
            rect.center().x - g.size().x * 0.5,
            rect.center().y - g.size().y * 0.5,
        ),
        g,
        fg,
    );
    let _ = pal;
}

/// 标题图标：24 网格气泡 + 感叹号（参考页 `CO_HEAD_ICON`）。
fn paint_head_icon(painter: &egui::Painter, rect: Rect, color: Color32) {
    let s = rect.width() / 24.0;
    let o = rect.min;
    let pt = |x: f32, y: f32| Pos2::new(o.x + x * s, o.y + y * s);
    let stroke = Stroke::new((1.9 * s).max(1.0), color);
    let mut pts = Vec::new();
    pts.push(pt(21.0, 14.5));
    pts.extend(arc_points(pt(18.5, 14.5), 2.5 * s, 0.0, std::f32::consts::FRAC_PI_2, 8));
    pts.push(pt(8.5, 17.0));
    pts.push(pt(4.0, 20.5));
    pts.push(pt(4.0, 5.5));
    pts.extend(arc_points(pt(6.5, 5.5), 2.5 * s, std::f32::consts::PI, std::f32::consts::PI * 1.5, 8));
    pts.push(pt(18.5, 3.0));
    pts.extend(arc_points(pt(18.5, 5.5), 2.5 * s, -std::f32::consts::FRAC_PI_2, 0.0, 8));
    pts.push(pt(21.0, 14.5));
    painter.add(egui::Shape::line(pts, stroke));
    painter.add(egui::Shape::line(
        vec![pt(12.0, 7.8), pt(12.0, 11.8)],
        stroke,
    ));
    painter.circle_filled(pt(12.0, 15.0), (1.0 * s).max(0.7), color);
}

/// 恢复默认图标：24 网格逆时针圆弧 + 左上角箭头（参考页 `CO_RESET_ICON`）。
fn paint_reset_icon(painter: &egui::Painter, rect: Rect, color: Color32) {
    let s = rect.width() / 24.0;
    let o = rect.min;
    let pt = |x: f32, y: f32| Pos2::new(o.x + x * s, o.y + y * s);
    let stroke = Stroke::new((2.0 * s).max(0.9), color);
    let mut arc = Vec::new();
    for i in 0..=34 {
        let t = i as f32 / 34.0;
        let a = (180.0 - t * 307.0).to_radians();
        arc.push(pt(12.0 + 9.0 * a.cos(), 12.0 + 9.0 * a.sin()));
    }
    painter.add(egui::Shape::line(arc, stroke));
    painter.add(egui::Shape::line(
        vec![pt(3.0, 3.0), pt(3.0, 8.0), pt(8.0, 8.0)],
        stroke,
    ));
}

/// 关闭按钮 X：15px 图标，悬停旋转 90°（0.25s 回弹曲线）。
fn paint_close_x(painter: &egui::Painter, center: Pos2, color: Color32, angle: f32) {
    let half = 3.9_f32;
    let stroke = Stroke::new(1.25, color);
    let (sn, cs) = angle.sin_cos();
    let rot = |x: f32, y: f32| -> Pos2 {
        Pos2::new(center.x + x * cs - y * sn, center.y + x * sn + y * cs)
    };
    painter.line_segment([rot(-half, -half), rot(half, half)], stroke);
    painter.line_segment([rot(-half, half), rot(half, -half)], stroke);
}

fn paint_plus(painter: &egui::Painter, center: Pos2, size: f32, color: Color32) {
    let s = size / 24.0;
    let stroke = Stroke::new((2.2 * s).max(1.0), color);
    let half = 7.0 * s;
    painter.line_segment(
        [
            Pos2::new(center.x - half, center.y),
            Pos2::new(center.x + half, center.y),
        ],
        stroke,
    );
    painter.line_segment(
        [
            Pos2::new(center.x, center.y - half),
            Pos2::new(center.x, center.y + half),
        ],
        stroke,
    );
}

struct DocsPal {
    paper: Color32,
    paper_ink: Color32,
    paper_soft: Color32,
    paper_faint: Color32,
    line: Color32,
}

fn docs_pal(pal: &ImPalette) -> DocsPal {
    if pal.dark {
        DocsPal {
            paper: Color32::from_rgb(0x18, 0x1f, 0x36),
            paper_ink: Color32::from_rgb(0xe3, 0xe9, 0xf8),
            paper_soft: Color32::from_rgb(0xaa, 0xb4, 0xcf),
            paper_faint: Color32::from_rgb(0x78, 0x84, 0xa3),
            line: Color32::from_rgba_unmultiplied(255, 255, 255, 18),
        }
    } else {
        DocsPal {
            paper: Color32::WHITE,
            paper_ink: Color32::from_rgb(0x23, 0x2b, 0x40),
            paper_soft: Color32::from_rgb(0x5b, 0x66, 0x80),
            paper_faint: Color32::from_rgb(0x8a, 0x94, 0xac),
            line: Color32::from_rgba_unmultiplied(20, 30, 60, 18),
        }
    }
}

/// 绘制预览里的提示块（参考页 `.md-callout`）：返回实际占用高度。
fn paint_preview_callout(
    painter: &egui::Painter,
    pal: &ImPalette,
    kind_idx: usize,
    title: &str,
    body: &str,
    rect_x: f32,
    paper_center_y: f32,
    width: f32,
) -> f32 {
    let meta = &META[kind_idx];
    let base = base_color(kind_idx);
    let dp = docs_pal(pal);
    let dark = pal.dark;
    let raw_t = title.trim();
    let raw_b = body.trim();
    let tt = if raw_t.is_empty() { meta.short } else { raw_t };
    let body_placeholder = raw_b.is_empty();
    let bb = if body_placeholder { meta.body } else { raw_b };

    let text_w = (width - 75.0).max(40.0);
    let title_g = layout_text(
        painter,
        tt,
        bold(13.5),
        callout_title_color(base, dp.paper_ink),
        0.0,
        Some(13.5 * 1.7),
        Some(text_w),
    );
    let body_color = if body_placeholder {
        dp.paper_faint
    } else {
        dp.paper_soft
    };
    let body_g = layout_text(
        painter,
        bb,
        font_of(FontFamily::Proportional, 13.5),
        body_color,
        0.0,
        Some(13.5 * 1.7),
        Some(text_w),
    );
    let title_h = title_g.size().y;
    let body_h = body_g.size().y;
    let text_h = title_h + 2.0 + body_h + 2.0;
    let content_h = text_h.max(26.0);
    let callout_h = 26.0 + content_h + 2.0;
    let callout_rect = Rect::from_min_size(
        Pos2::new(rect_x, paper_center_y - callout_h * 0.5),
        Vec2::new(width, callout_h),
    );

    let cbg = mix(dp.paper, base, if dark { 0.13 } else { 0.07 });
    let cborder = if dark {
        mix(base, dp.line, 0.66)
    } else {
        mix(base, dp.line, 0.76)
    };
    let shadow = if dark {
        Color32::from_rgba_unmultiplied(0, 0, 0, 120)
    } else {
        rgb_alpha(base, 26)
    };
    paint_soft_shadow(painter, callout_rect, 14, shadow, 8.0, 20.0);
    paint_crisp_rounded_fill(painter, callout_rect, 14, cbg);
    paint_crisp_rounded_stroke(painter, callout_rect, 14, 1.0, cborder);

    // 左侧 3px 竖条
    let bar_h = (callout_rect.height() - 24.0).max(0.0);
    if bar_h > 0.0 {
        let bar = Rect::from_min_size(
            Pos2::new(callout_rect.left() + 0.5, callout_rect.top() + 12.0),
            Vec2::new(3.0, bar_h),
        );
        paint_crisp_rounded_fill(painter, bar, 1, rgb_alpha(base, 209));
    }

    // 图标盒 26×26
    let icon_rect = Rect::from_min_size(
        Pos2::new(callout_rect.left() + 19.0, callout_rect.top() + 15.0),
        Vec2::splat(26.0),
    );
    paint_crisp_rounded_fill(painter, icon_rect, 8, mix(dp.paper, base, 0.13));
    paint_crisp_rounded_stroke(
        painter,
        icon_rect,
        8,
        1.0,
        Color32::from_rgba_unmultiplied(base.r(), base.g(), base.b(), 41),
    );
    crate::render::paint_callout_icon(
        painter,
        Rect::from_center_size(icon_rect.center(), Vec2::splat(16.0)),
        meta.kind,
        callout_title_color(base, dp.paper_ink),
    );

    // 标题 + 正文
    let tx = icon_rect.right() + 11.0;
    let ty = callout_rect.top() + 14.0;
    painter.galley(Pos2::new(tx, ty), title_g.clone(), dp.paper_ink);
    painter.galley(
        Pos2::new(tx, ty + title_g.size().y + 2.0),
        body_g,
        body_color,
    );
    callout_h
}

fn callout_title_color(base: Color32, paper_ink: Color32) -> Color32 {
    mix(base, paper_ink, 0.24)
}

fn kind_skin(i: usize, pal: &ImPalette) -> (Color32, Color32, Color32, Color32) {
    let base = base_color(i);
    if pal.dark {
        (
            mix(base, Color32::WHITE, 0.22),
            mix(base, Color32::WHITE, 0.36),
            rgb_alpha(base, 46),
            rgb_alpha(base, 107),
        )
    } else {
        (
            base,
            mix(base, pal.ink, 0.22),
            rgb_alpha(base, 23),
            rgb_alpha(base, 77),
        )
    }
}

/// 绘制内容提示弹窗。`callout_picker_open` 为真期间每帧调用。
pub(crate) fn show_callout_picker(
    ctx: &egui::Context,
    theme: &crate::theme::Theme,
) -> CalloutPick {
    let now = ctx.input(|i| i.time);
    let state_key = Id::unique(STATE_ID);
    let mut st = match ctx.data(|d| d.get_temp::<PickerState>(state_key)) {
        Some(s) => s,
        None => {
            let last = ctx
                .data(|d| d.get_temp::<usize>(Id::unique(LAST_KIND_ID)))
                .unwrap_or(0)
                .min(4);
            PickerState::new(last, now)
        }
    };

    // Esc：开始退场（无提交）。
    if st.closing_at.is_none() && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        st.closing_at = Some(now);
    }

    let pal = ImPalette::new(theme.kind.is_dark());
    let screen = ctx.content_rect();
    let max_card_h = (screen.height() - 60.0).max(260.0);
    let card_h = CARD_H.min(max_card_h);
    let main_h = (card_h - HEAD_H - FOOT_H).max(120.0);
    let card_rect = Rect::from_center_size(screen.center(), Vec2::new(CARD_W, card_h));

    // 当前编辑内容（先读出来，帧末写回对应类型的草稿槽）。
    let mut title_val = st.drafts[st.kind].title.clone();
    let mut body_val = st.drafts[st.kind].body.clone();
    let mut title_focused = false;
    let mut body_focused = false;
    let mut close_clicked = false;
    let mut commit_clicked = false;
    let mut backdrop_clicked = false;

    // ---------- 遮罩层 ----------
    let closing_now = st.closing_at.is_some();
    let mask_opacity = match st.closing_at {
        Some(start) => 1.0 - ease_css(((now - start) / CLOSE_MS) as f32),
        None => ease_css(((now - st.opened_at) / OPEN_MS) as f32),
    }
    .clamp(0.0, 1.0);
    let mask_color = if pal.dark {
        Color32::from_rgba_unmultiplied(139, 92, 246, 41)
    } else {
        Color32::from_rgba_unmultiplied(99, 102, 241, 31)
    };
    let mask_resp = egui::Area::new(Id::unique("callout_picker_mask"))
        .order(egui::Order::Foreground)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let (rect, resp) = ui.allocate_exact_size(screen.size(), Sense::click());
            ui.set_opacity(mask_opacity);
            let p = ui.painter();
            p.rect_filled(rect, 0.0, pal.mask);
            paint_radial_glow(
                p,
                Pos2::new(rect.center().x, rect.top() + rect.height() * 0.42),
                620.0,
                380.0,
                mask_color,
            );
            resp
        })
        .inner;
    if mask_resp.clicked() && !closing_now {
        let pointer = ctx.input(|i| i.pointer.interact_pos());
        if pointer.is_none_or(|p| !card_rect.contains(p)) {
            backdrop_clicked = true;
            if st.closing_at.is_none() {
                st.closing_at = Some(now);
            }
        }
    }
    let closing = st.closing_at.is_some();

    // ---------- 卡片 ----------
    let card_opacity = match st.closing_at {
        Some(start) => 1.0 - ease_css(((now - start) / CLOSE_MS) as f32),
        None => ease_css(((now - st.opened_at) / OPEN_MS) as f32),
    }
    .clamp(0.0, 1.0);
    let e = match st.closing_at {
        Some(start) => 1.0 - ease_css(((now - start) / BOX_MS) as f32),
        None => cubic_bezier(
            ((now - st.opened_at) / BOX_MS) as f32,
            0.34,
            1.4,
            0.64,
            1.0,
        ),
    };
    let scale = 0.97 + 0.03 * e;
    let dy = 16.0 * (1.0 - e);
    let card_area_id = Id::unique("callout_picker_card");
    let card_layer = egui::LayerId::new(egui::Order::Tooltip, card_area_id);
    ctx.set_transform_layer(
        card_layer,
        egui::emath::TSTransform {
            scaling: scale,
            translation: Vec2::new(
                card_rect.center().x * (1.0 - scale),
                card_rect.center().y * (1.0 - scale) + dy,
            ),
        },
    );

    let header_rect = Rect::from_min_size(card_rect.min, Vec2::new(card_rect.width(), HEAD_H));
    let left_x = card_rect.left() + MAIN_PAD_X;
    let side_top = card_rect.top() + HEAD_H + MAIN_PAD_TOP;
    let main_content_h = main_h - MAIN_PAD_TOP - MAIN_PAD_BOTTOM;
    let side_h = main_content_h;
    let stage_x = left_x + LEFT_W + GAP;
    let stage_w = card_rect.width() - MAIN_PAD_X * 2.0 - LEFT_W - GAP;
    let stage_rect = Rect::from_min_size(Pos2::new(stage_x, side_top), Vec2::new(stage_w, side_h));
    let footer_top = card_rect.top() + HEAD_H + main_h;
    let footer_rect = Rect::from_min_size(Pos2::new(card_rect.left(), footer_top), Vec2::new(card_rect.width(), FOOT_H));

    let mut card_output = egui::Area::new(card_area_id)
        .order(egui::Order::Tooltip)
        .fixed_pos(card_rect.min)
        .show(ctx, |ui| {
            let _ = ui.allocate_exact_size(card_rect.size(), Sense::hover());
            ui.set_opacity(card_opacity);
            let p = ui.painter().clone();

            // 阴影（两层，参考页双阴影）
            let (s1, s2) = if pal.dark {
                (
                    Color32::from_rgba_unmultiplied(0, 0, 0, 173),
                    Color32::from_rgba_unmultiplied(0, 0, 0, 107),
                )
            } else {
                (
                    Color32::from_rgba_unmultiplied(28, 38, 92, 82),
                    Color32::from_rgba_unmultiplied(28, 38, 92, 36),
                )
            };
            paint_soft_shadow(&p, card_rect, 24, s1, 40.0, 60.0);
            paint_soft_shadow(&p, card_rect, 24, s2, 10.0, 24.0);
            paint_crisp_rounded_fill(&p, card_rect, 24, pal.card);

            // 标题区渐变（120deg，primary 8% → card 52% → primary2 5%）
            let hpts = top_rounded_contour(header_rect, 23.0);
            let c_left = mix(pal.card, pal.primary, 0.08);
            let c_right = mix(pal.card, pal.primary2, 0.05);
            fill_contour_mesh(&p, &hpts, header_rect.center(), |pt| {
                let u = ((pt.x - header_rect.left()) / header_rect.width().max(1.0)).clamp(0.0, 1.0);
                if u < 0.52 {
                    mix(c_left, pal.card, u / 0.52)
                } else {
                    mix(pal.card, c_right, (u - 0.52) / 0.48)
                }
            });
            // 右上光晕
            let glow_clip = p.clip_rect().intersect(header_rect);
            let hp = p.with_clip_rect(glow_clip);
            paint_radial_glow(
                &hp,
                Pos2::new(card_rect.right() - 142.0, card_rect.top() + 30.0),
                68.0,
                68.0,
                rgb_alpha(pal.primary, 31),
            );
            paint_crisp_bar(
                &p,
                Rect::from_min_size(
                    Pos2::new(card_rect.left() + 1.0, header_rect.bottom() - 1.0),
                    Vec2::new(card_rect.width() - 2.0, 1.0),
                ),
                pal.line,
            );

            // 底栏背景（底部圆角）+ 顶边线
            let foot_bg = if pal.dark {
                mix(pal.card, Color32::WHITE, 0.02)
            } else {
                Color32::from_rgb(0xf8, 0xf9, 0xfd)
            };
            let fpts = bottom_rounded_contour(footer_rect, 23.0);
            fill_contour_mesh(&p, &fpts, footer_rect.center(), |_| foot_bg);
            paint_crisp_bar(
                &p,
                Rect::from_min_size(
                    Pos2::new(footer_rect.left() + 1.0, footer_rect.top()),
                    Vec2::new(footer_rect.width() - 2.0, 1.0),
                ),
                pal.line,
            );
            // 卡片外框
            paint_crisp_rounded_stroke(&p, card_rect, 24, 1.0, pal.card_border);

            // ---------- 标题区 ----------
            let content_top = card_rect.top() + 20.0;
            let content_center_y = content_top + (HEAD_H - 20.0 - 17.0) * 0.5;
            let icon_rect = Rect::from_center_size(
                Pos2::new(left_x + 21.0, content_center_y),
                Vec2::new(42.0, 42.0),
            );
            paint_soft_shadow(&p, icon_rect, 13, pal.glow, 10.0, 22.0);
            paint_gradient_rounded(&p, icon_rect, 13, pal.primary, pal.primary2);
            paint_crisp_bar(
                &p,
                Rect::from_min_size(
                    Pos2::new(icon_rect.left() + 9.0, icon_rect.top() + 1.0),
                    Vec2::new(icon_rect.width() - 18.0, 1.0),
                ),
                Color32::from_white_alpha(82),
            );
            paint_head_icon(
                &p,
                Rect::from_center_size(icon_rect.center(), Vec2::splat(21.0)),
                Color32::WHITE,
            );

            let title_x = icon_rect.right() + 12.0;
            let title_g = layout_text(
                &p,
                "插入内容提示",
                bold(16.5),
                pal.ink,
                0.1,
                None,
                None,
            );
            let badge_g = layout_text(
                &p,
                "5 种类型",
                bold(9.5),
                mix(pal.primary, pal.ink, 0.22),
                0.8,
                None,
                None,
            );
            let subtitle_g = layout_text(
                &p,
                "选择提示类型，可自定义标题与正文；插入后仍可继续编辑。",
                font_of(FontFamily::Proportional, 12.0),
                pal.muted,
                0.0,
                Some(18.0),
                None,
            );
            let block_h = title_g.size().y + 4.0 + subtitle_g.size().y;
            let block_top = content_center_y - block_h * 0.5;
            let title_pos = Pos2::new(title_x, block_top);
            p.galley(title_pos, title_g.clone(), pal.ink);
            // 「5 种类型」胶囊
            let badge_w = badge_g.size().x + 14.0;
            let badge_h = badge_g.size().y + 4.0;
            let badge_rect = Rect::from_min_size(
                Pos2::new(
                    title_x + title_g.size().x + 8.0,
                    title_pos.y + title_g.size().y * 0.5 - badge_h * 0.5,
                ),
                Vec2::new(badge_w, badge_h),
            );
            paint_crisp_rounded_fill(&p, badge_rect, 20, rgb_alpha(pal.primary, 26));
            paint_crisp_rounded_stroke(
                &p,
                badge_rect,
                20,
                1.0,
                rgb_alpha(pal.primary, 46),
            );
            p.galley(
                Pos2::new(
                    badge_rect.center().x - badge_g.size().x * 0.5,
                    badge_rect.center().y - badge_g.size().y * 0.5,
                ),
                badge_g,
                pal.ink,
            );
            p.galley(
                Pos2::new(title_x, title_pos.y + title_g.size().y + 4.0),
                subtitle_g,
                pal.muted,
            );

            // 关闭按钮 32×32，top/right 14
            let close_rect = Rect::from_min_size(
                Pos2::new(card_rect.right() - 14.0 - 32.0, card_rect.top() + 14.0),
                Vec2::splat(32.0),
            );
            let close_resp = ui
                .interact(
                    close_rect,
                    Id::unique("callout_picker_close"),
                    if closing { Sense::hover() } else { Sense::click() },
                )
                .on_hover_cursor(CursorIcon::PointingHand);
            let chov = ctx.animate_bool_with_time(
                Id::unique("callout_picker_close_hov"),
                close_resp.hovered() && !closing,
                0.2,
            );
            if chov > 0.0 && chov < 1.0 {
                ctx.request_repaint();
            }
            if !closing && close_resp.clicked() {
                close_clicked = true;
            }
            paint_crisp_rounded_fill(&p, close_rect, 10, with_alpha(pal.hover_bg, chov));
            paint_crisp_rounded_stroke(
                &p,
                close_rect,
                10,
                1.0,
                with_alpha(pal.line, chov),
            );
            let x_angle = (std::f32::consts::FRAC_PI_2
                * cubic_bezier(chov, 0.34, 1.56, 0.64, 1.0))
            .clamp(0.0, std::f32::consts::FRAC_PI_2 * 1.05);
            paint_close_x(
                &p,
                close_rect.center(),
                mix(pal.muted, pal.primary, chov),
                x_angle,
            );

            // ---------- 左侧：类型列表 ----------
            let side_hdr = Rect::from_min_size(
                Pos2::new(left_x + 2.0, side_top),
                Vec2::new(LEFT_W - 4.0, SIDE_HEAD_H),
            );
            let hdr_g = layout_text(
                &p,
                "选择提示类型",
                bold(11.0),
                pal.muted,
                0.5,
                Some(15.0),
                None,
            );
            p.galley(
                Pos2::new(side_hdr.left(), side_hdr.center().y - hdr_g.size().y * 0.5),
                hdr_g,
                pal.muted,
            );
            // 右侧 1 – 5 键帽
            let dash_g = layout_text(
                &p,
                "–",
                font_of(FontFamily::Proportional, 11.0),
                pal.muted,
                0.0,
                None,
                None,
            );
            let k5 = Rect::from_min_size(
                Pos2::new(side_hdr.right() - 18.0, side_hdr.center().y - 9.0),
                Vec2::splat(18.0),
            );
            paint_kbd(&p, k5, "5", &pal, pal.pill, pal.card_border, pal.muted, 9.5);
            let dash_x = k5.left() - 5.0 - dash_g.size().x;
            p.galley(
                Pos2::new(dash_x, side_hdr.center().y - dash_g.size().y * 0.5),
                dash_g.clone(),
                pal.muted,
            );
            let k1 = Rect::from_min_size(
                Pos2::new(dash_x - 5.0 - 18.0, side_hdr.center().y - 9.0),
                Vec2::splat(18.0),
            );
            paint_kbd(&p, k1, "1", &pal, pal.pill, pal.card_border, pal.muted, 9.5);

            // 选项列表（可滚动，高度不足时裁切）
            let opts_rect = Rect::from_min_max(
                Pos2::new(left_x, side_top + SIDE_HEAD_H + SIDE_HEAD_GAP),
                Pos2::new(left_x + LEFT_W, side_top + side_h),
            );
            let mut oui = ui.new_child(
                UiBuilder::new()
                    .max_rect(opts_rect)
                    .layout(Layout::top_down(Align::Min))
                    .id_salt("callout_opts_ui"),
            );
            oui.set_clip_rect(opts_rect);
            oui.spacing_mut().item_spacing = Vec2::ZERO;
            egui::ScrollArea::vertical()
                .id_salt("callout_opts_scroll")
                .max_height(opts_rect.height())
                .auto_shrink([false, false])
                .show(&mut oui, |ui| {
                    ui.set_width(OPT_W);
                    ui.spacing_mut().item_spacing = Vec2::ZERO;
                    // 滚动区自己的 painter：带 ScrollArea 裁剪，内容过长时不会画到弹窗底栏上。
                    let p = ui.painter().clone();
                    ui.add_space(2.0);
                    for i in 0..META.len() {
                        if i > 0 {
                            ui.add_space(ROW_GAP);
                        }
                        let (raw, resp) = ui.allocate_exact_size(
                            Vec2::new(OPT_W, ROW_H),
                            if closing { Sense::hover() } else { Sense::click() },
                        );
                        let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
                        let is_on = st.kind == i;
                        let hovered = resp.hovered() && !closing;
                        let hov_t = ctx.animate_bool_with_time(
                            Id::unique(("callout_opt_hov", i)),
                            hovered,
                            0.18,
                        );
                        let on_t = ctx.animate_bool_with_time(
                            Id::unique(("callout_opt_on", i)),
                            is_on,
                            0.18,
                        );
                        if (hov_t > 0.0 && hov_t < 1.0) || (on_t > 0.0 && on_t < 1.0) {
                            ctx.request_repaint();
                        }
                        let meta = &META[i];
                        let (co, co_ink, co_soft, co_line) = kind_skin(i, &pal);
                        let base = base_color(i);
                        // `.co-opts` 左内边距 2px + hover/选中 translateX(2px)。
                        let shift = 2.0 + 2.0 * hov_t.max(on_t);
                        let r = raw.translate(Vec2::new(shift, 0.0));

                        // color-mix(in srgb, base N%, surface)：t 是往 base 偏的比例。
                        let selected_bg = if pal.dark {
                            mix(pal.hover_bg, base, 0.17)
                        } else {
                            mix(pal.card, base, 0.08)
                        };
                        let selected_border = if pal.dark {
                            mix(pal.line, base, 0.46)
                        } else {
                            mix(pal.line, base, 0.38)
                        };
                        let fill = mix(with_alpha(pal.pill, hov_t), selected_bg, on_t);
                        let border = mix(with_alpha(pal.pill_line, hov_t), selected_border, on_t);
                        if on_t > 0.01 {
                            paint_soft_shadow(
                                &p,
                                r,
                                14,
                                rgb_alpha(base, (28.0 * on_t) as u8),
                                6.0,
                                16.0,
                            );
                        }
                        paint_crisp_rounded_fill(&p, r, 14, fill);
                        if border.a() > 2 {
                            paint_crisp_rounded_stroke(&p, r, 14, 1.0, border);
                        }
                        // 选中左侧竖条
                        if on_t > 0.01 {
                            let full_h = ROW_H - 28.0;
                            let bh = full_h * (0.5 + 0.5 * on_t);
                            let bar = Rect::from_min_size(
                                Pos2::new(r.left() - 1.0, r.center().y - bh * 0.5),
                                Vec2::new(3.0, bh),
                            );
                            paint_crisp_rounded_fill(
                                &p,
                                bar,
                                1,
                                rgb_alpha(co, (230.0 * on_t) as u8),
                            );
                        }
                        // 图标盒（hover 时整体 scale 1.05）
                        let icon_scale = 1.0 + 0.05 * hov_t;
                        let icon_center = Pos2::new(
                            r.left() + 11.0 + 16.0,
                            r.top() + 11.0 + 16.0,
                        );
                        let icon_size = 32.0 * icon_scale;
                        let icon_box = Rect::from_center_size(icon_center, Vec2::splat(icon_size));
                        let icon_bg = mix(
                            co_soft,
                            if pal.dark {
                                mix(pal.hover_bg, base, 0.24)
                            } else {
                                mix(pal.card, base, 0.15)
                            },
                            on_t,
                        );
                        paint_crisp_rounded_fill(&p, icon_box, 10, icon_bg);
                        paint_crisp_rounded_stroke(
                            &p,
                            icon_box,
                            10,
                            1.0,
                            rgb_alpha(base, 36),
                        );
                        crate::render::paint_callout_icon(
                            &p,
                            Rect::from_center_size(
                                icon_box.center(),
                                Vec2::splat(16.0 * icon_scale),
                            ),
                            meta.kind,
                            co_ink,
                        );

                        // 标题 + 说明（宽 217）
                        let tx = r.left() + 52.0;
                        let title_color = mix(
                            pal.ink,
                            mix(co_ink, pal.ink, 0.12),
                            on_t,
                        );
                        let desc_color = mix(
                            pal.muted,
                            mix(co_ink, pal.muted, 0.52),
                            on_t,
                        );
                        let tg = layout_text(
                            &p,
                            meta.kind.title(),
                            bold(13.0),
                            title_color,
                            0.0,
                            Some(13.0 * 1.4),
                            Some(217.0),
                        );
                        p.galley(Pos2::new(tx, r.top() + 12.0), tg, title_color);
                        let dg = layout_text(
                            &p,
                            meta.desc,
                            font_of(FontFamily::Proportional, 11.0),
                            desc_color,
                            0.0,
                            Some(11.0 * 1.5),
                            Some(217.0),
                        );
                        p.galley(Pos2::new(tx, r.top() + 32.0), dg, desc_color);

                        // 右侧快捷键角标
                        let key_rect = Rect::from_min_size(
                            Pos2::new(r.left() + 278.0, r.top() + 12.0),
                            Vec2::splat(19.0),
                        );
                        paint_kbd(
                            &p,
                            key_rect,
                            &(i + 1).to_string(),
                            &pal,
                            mix(pal.pill, co_soft, on_t),
                            mix(pal.line, co_line, on_t),
                            mix(pal.muted, co_ink, on_t),
                            9.5,
                        );

                        if !closing && resp.clicked() && !is_on {
                            // 切到新类型：载入该类型草稿（草稿在帧末统一写回）。
                            st.drafts[st.kind].title = title_val.clone();
                            st.drafts[st.kind].body = body_val.clone();
                            st.kind = i;
                            title_val = st.drafts[i].title.clone();
                            body_val = st.drafts[i].body.clone();
                            ctx.request_repaint();
                        }
                    }
                    ui.add_space(4.0);
                });

            // ---------- 右侧：预览 + 表单 ----------
            let stage_pts = rounded_contour(stage_rect, 18.0);
            let pill = pal.pill;
            let c0 = mix(pill, pal.primary, 0.05);
            let c2 = mix(pill, pal.primary2, 0.04);
            fill_contour_mesh(&p, &stage_pts, stage_rect.center(), |pt| {
                let u = (pt.x - stage_rect.left()) / stage_rect.width().max(1.0);
                let v = (pt.y - stage_rect.top()) / stage_rect.height().max(1.0);
                let t = ((0.5 * u + 0.866 * v) / 1.366).clamp(0.0, 1.0);
                if t < 0.54 {
                    mix(c0, pill, t / 0.54)
                } else {
                    mix(pill, c2, (t - 0.54) / 0.46)
                }
            });
            paint_crisp_rounded_stroke(&p, stage_rect, 18, 1.0, pal.pill_line);

            let stage_inner = Rect::from_min_max(
                Pos2::new(stage_rect.left() + 15.0, stage_rect.top() + 14.0),
                Pos2::new(stage_rect.right() - 15.0, stage_rect.bottom() - 15.0),
            );
            let mut sui = ui.new_child(
                UiBuilder::new()
                    .max_rect(stage_inner)
                    .layout(Layout::top_down(Align::Min))
                    .id_salt("callout_stage_ui"),
            );
            sui.set_clip_rect(stage_rect.shrink(2.0));
            sui.spacing_mut().item_spacing = Vec2::ZERO;

            let mut want_title_focus = st.focus_title;
            st.focus_title = false;

            egui::ScrollArea::vertical()
                .id_salt("callout_stage_scroll")
                .max_height(stage_inner.height())
                .auto_shrink([false, false])
                .show(&mut sui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing = Vec2::ZERO;
                    // 滚动区自己的 painter：带舞台裁剪，预览/表单变长时不会溢出到卡片外。
                    let p = ui.painter().clone();
                    let w = ui.available_width();

                    // 预览头
                    let (pv_head, _) =
                        ui.allocate_exact_size(Vec2::new(w, 15.0), Sense::hover());
                    let dot = Pos2::new(pv_head.left() + 5.0, pv_head.center().y);
                    p.circle_filled(dot, 5.5, rgb_alpha(pal.primary, 26));
                    p.circle_filled(dot, 3.0, pal.primary);
                    let pv_g = layout_text(
                        &p,
                        "实时预览",
                        bold(11.0),
                        pal.ink_soft,
                        0.5,
                        Some(15.0),
                        None,
                    );
                    p.galley(
                        Pos2::new(pv_head.left() + 14.0, pv_head.center().y - pv_g.size().y * 0.5),
                        pv_g,
                        pal.ink_soft,
                    );
                    let hint_g = layout_text(
                        &p,
                        "与文档中的提示块样式一致",
                        font_of(FontFamily::Proportional, 10.5),
                        pal.muted,
                        0.0,
                        None,
                        None,
                    );
                    p.galley(
                        Pos2::new(
                            pv_head.right() - 2.0 - hint_g.size().x,
                            pv_head.center().y - hint_g.size().y * 0.5,
                        ),
                        hint_g,
                        pal.muted,
                    );
                    ui.add_space(11.0);

                    // 预览纸面：先按当前输入算高度（正文为空时用淡色占位默认文案）
                    let dp = docs_pal(&pal);
                    let paper_w = ui.available_width();
                    let callout_w = (paper_w - 34.0).max(80.0);
                    let raw_b = body_val.trim();
                    let preview_body: String = if raw_b.is_empty() {
                        META[st.kind].body.to_string()
                    } else {
                        raw_b.to_string()
                    };
                    let text_w = (callout_w - 75.0).max(40.0);
                    let tg_measure = layout_text(
                        &p,
                        if title_val.trim().is_empty() {
                            META[st.kind].short
                        } else {
                            title_val.trim()
                        },
                        bold(13.5),
                        Color32::WHITE,
                        0.0,
                        Some(13.5 * 1.7),
                        Some(text_w),
                    );
                    let bg_measure = layout_text(
                        &p,
                        &preview_body,
                        font_of(FontFamily::Proportional, 13.5),
                        Color32::WHITE,
                        0.0,
                        Some(13.5 * 1.7),
                        Some(text_w),
                    );
                    let measured_text_h = tg_measure.size().y + 2.0 + bg_measure.size().y + 2.0;
                    let measured_callout_h = 26.0 + measured_text_h.max(26.0) + 2.0;
                    let paper_h = (measured_callout_h + 32.0).max(96.0);
                    let (paper_rect, _) =
                        ui.allocate_exact_size(Vec2::new(paper_w, paper_h), Sense::hover());
                    let paper_shadow = if pal.dark {
                        Color32::from_rgba_unmultiplied(0, 0, 0, 120)
                    } else {
                        Color32::from_rgba_unmultiplied(30, 44, 90, 26)
                    };
                    paint_soft_shadow(&p, paper_rect, 14, paper_shadow, 10.0, 24.0);
                    paint_crisp_rounded_fill(&p, paper_rect, 14, dp.paper);
                    paint_crisp_rounded_stroke(&p, paper_rect, 14, 1.0, dp.line);
                    paint_crisp_bar(
                        &p,
                        Rect::from_min_size(
                            Pos2::new(paper_rect.left() + 13.0, paper_rect.top() + 1.0),
                            Vec2::new(paper_rect.width() - 26.0, 1.0),
                        ),
                        if pal.dark {
                            Color32::from_white_alpha(10)
                        } else {
                            Color32::from_white_alpha(140)
                        },
                    );
                    paint_preview_callout(
                        &p,
                        &pal,
                        st.kind,
                        &title_val,
                        &body_val,
                        paper_rect.left() + 17.0,
                        paper_rect.center().y,
                        callout_w,
                    );
                    ui.add_space(11.0);

                    // 标题 label 行 + 恢复默认（行高 22）
                    let (l1, _) = ui.allocate_exact_size(Vec2::new(w, 22.0), Sense::hover());
                    let lab1 = layout_text(
                        &p,
                        "标题",
                        bold(11.5),
                        pal.ink_soft,
                        0.15,
                        None,
                        None,
                    );
                    p.galley(
                        Pos2::new(l1.left() + 2.0, l1.center().y - lab1.size().y * 0.5),
                        lab1,
                        pal.ink_soft,
                    );
                    let reset_txt = layout_text(
                        &p,
                        "恢复默认",
                        bold(10.0),
                        pal.muted,
                        0.0,
                        None,
                        None,
                    );
                    let reset_w = 11.0 + 4.0 + reset_txt.size().x + 14.0;
                    let reset_rect = Rect::from_min_size(
                        Pos2::new(l1.right() - reset_w, l1.top()),
                        Vec2::new(reset_w, 22.0),
                    );
                    let reset_resp = ui
                        .interact(
                            reset_rect,
                            Id::unique("callout_picker_reset"),
                            if closing { Sense::hover() } else { Sense::click() },
                        )
                        .on_hover_cursor(CursorIcon::PointingHand);
                    let rhov = ctx.animate_bool_with_time(
                        Id::unique("callout_picker_reset_hov"),
                        reset_resp.hovered() && !closing,
                        0.16,
                    );
                    if rhov > 0.0 && rhov < 1.0 {
                        ctx.request_repaint();
                    }
                    paint_crisp_rounded_fill(&p, reset_rect, 6, with_alpha(pal.card, rhov));
                    paint_crisp_rounded_stroke(
                        &p,
                        reset_rect,
                        6,
                        1.0,
                        with_alpha(pal.line, rhov),
                    );
                    let rfg = mix(pal.muted, pal.primary, rhov);
                    paint_reset_icon(
                        &p,
                        Rect::from_center_size(
                            Pos2::new(reset_rect.left() + 7.0 + 5.5, reset_rect.center().y),
                            Vec2::splat(11.0),
                        ),
                        rfg,
                    );
                    p.galley(
                        Pos2::new(
                            reset_rect.left() + 7.0 + 11.0 + 4.0,
                            reset_rect.center().y - reset_txt.size().y * 0.5,
                        ),
                        reset_txt,
                        rfg,
                    );
                    if !closing && reset_resp.clicked() {
                        let k = st.kind;
                        st.drafts[k] = seed(k);
                        title_val = st.drafts[k].title.clone();
                        body_val = st.drafts[k].body.clone();
                        want_title_focus = true;
                        ctx.request_repaint();
                    }
                    ui.add_space(5.0);

                    // 标题输入框 38 高
                    let (title_rect, _) =
                        ui.allocate_exact_size(Vec2::new(w, 38.0), Sense::hover());
                    paint_crisp_rounded_fill(&p, title_rect, 11, pal.hover_bg);
                    paint_crisp_rounded_stroke(&p, title_rect, 11, 1.0, pal.card_border);
                    let title_id = Id::unique(TITLE_ID);
                    let mut tchild = ui.new_child(
                        UiBuilder::new()
                            .max_rect(Rect::from_min_max(
                                Pos2::new(title_rect.left() + 12.0, title_rect.top()),
                                Pos2::new(title_rect.right() - 12.0, title_rect.bottom()),
                            ))
                            .layout(Layout::left_to_right(Align::Center))
                            .id_salt("callout_title_child"),
                    );
                    tchild.spacing_mut().item_spacing.x = 0.0;
                    tchild.style_mut().visuals.selection.bg_fill = rgb_alpha(pal.primary, 70);
                    tchild.style_mut().visuals.selection.stroke = Stroke::new(1.0, pal.primary);
                    let tedit = egui::TextEdit::singleline(&mut title_val)
                        .id(title_id)
                        .frame(egui::Frame::NONE)
                        .margin(Margin::same(0))
                        .desired_width((title_rect.width() - 24.0).max(10.0))
                        .font(FontId::proportional(13.0))
                        .text_color(pal.ink)
                        .char_limit(40)
                        .hint_text(egui::RichText::new("输入提示标题").color(pal.muted));
                    let tresp = tchild.add(tedit).on_hover_cursor(CursorIcon::Text);
                    if want_title_focus {
                        tresp.request_focus();
                    }
                    title_focused = tresp.has_focus() || want_title_focus;
                    if tresp.changed() {
                        ctx.request_repaint();
                    }
                    if title_focused {
                        paint_focus_glow(&p, title_rect, 11, pal.glow);
                        paint_crisp_rounded_stroke(&p, title_rect, 11, 1.0, pal.primary);
                    }
                    ui.add_space(9.0);

                    // 正文 label 行
                    let (l2, _) = ui.allocate_exact_size(Vec2::new(w, 15.0), Sense::hover());
                    let lab2 = layout_text(
                        &p,
                        "正文内容",
                        bold(11.5),
                        pal.ink_soft,
                        0.15,
                        None,
                        None,
                    );
                    p.galley(
                        Pos2::new(l2.left() + 2.0, l2.center().y - lab2.size().y * 0.5),
                        lab2,
                        pal.ink_soft,
                    );
                    let count_n = body_val.chars().count();
                    if count_n > 0 {
                        let cg = layout_text(
                            &p,
                            &format!("{count_n} / 500"),
                            font_of(FontFamily::Proportional, 10.5),
                            pal.muted,
                            0.0,
                            None,
                            None,
                        );
                        p.galley(
                            Pos2::new(
                                l2.right() - 2.0 - cg.size().x,
                                l2.center().y - cg.size().y * 0.5,
                            ),
                            cg,
                            pal.muted,
                        );
                    }
                    ui.add_space(5.0);

                    // 正文 textarea：可见区域 73 高，内部滚动
                    let (ta_rect, _) =
                        ui.allocate_exact_size(Vec2::new(w, 73.0), Sense::hover());
                    paint_crisp_rounded_fill(&p, ta_rect, 11, pal.hover_bg);
                    paint_crisp_rounded_stroke(&p, ta_rect, 11, 1.0, pal.card_border);
                    let body_id = Id::unique(BODY_ID);
                    let inner = Rect::from_min_max(
                        Pos2::new(ta_rect.left() + 12.0, ta_rect.top() + 8.0),
                        Pos2::new(ta_rect.right() - 12.0, ta_rect.bottom() - 8.0),
                    );
                    let mut bchild = ui.new_child(
                        UiBuilder::new()
                            .max_rect(inner)
                            .layout(Layout::top_down(Align::Min))
                            .id_salt("callout_body_child"),
                    );
                    bchild.set_clip_rect(inner);
                    bchild.spacing_mut().item_spacing = Vec2::ZERO;
                    bchild.style_mut().visuals.selection.bg_fill = rgb_alpha(pal.primary, 70);
                    bchild.style_mut().visuals.selection.stroke = Stroke::new(1.0, pal.primary);
                    let body_resp = egui::ScrollArea::vertical()
                        .id_salt("callout_body_scroll")
                        .max_height(inner.height())
                        .auto_shrink([false, false])
                        .show(&mut bchild, |ui| {
                            let iw = ui.available_width();
                            let bedit = egui::TextEdit::multiline(&mut body_val)
                                .id(body_id)
                                .frame(egui::Frame::NONE)
                                .margin(Margin::same(0))
                                .desired_width(iw)
                                .desired_rows(3)
                                .font(FontId::proportional(13.0))
                                .text_color(pal.ink)
                                .char_limit(500)
                                .hint_text(egui::RichText::new("输入提示内容…").color(pal.muted));
                            ui.add(bedit).on_hover_cursor(CursorIcon::Text)
                        })
                        .inner;
                    body_focused = body_resp.has_focus();
                    if body_resp.changed() {
                        ctx.request_repaint();
                    }
                    if body_focused {
                        paint_focus_glow(&p, ta_rect, 11, pal.glow);
                        paint_crisp_rounded_stroke(&p, ta_rect, 11, 1.0, pal.primary);
                    }
                });

            // ---------- 底栏 ----------
            let fc_y = footer_rect.top() + 14.0 + 19.0;
            let mut kx = footer_rect.left() + MAIN_PAD_X;
            let key_font = mono_bold(9.5);
            let txt_font = font_of(FontFamily::Proportional, 11.0);
            for (k, label) in [
                ("1–5", "切换类型"),
                ("↑↓", "选择"),
                ("Enter", "插入"),
                ("Esc", "取消"),
            ] {
                let kg = layout_text(&p, k, key_font.clone(), pal.ink_soft, 0.0, None, None);
                let kw = (kg.size().x + 12.0).max(20.0);
                let kr = Rect::from_min_size(Pos2::new(kx, fc_y - 10.0), Vec2::new(kw, 20.0));
                paint_kbd(
                    &p,
                    kr,
                    k,
                    &pal,
                    pal.pill,
                    pal.card_border,
                    pal.ink_soft,
                    9.5,
                );
                let lg = layout_text(&p, label, txt_font.clone(), pal.muted, 0.0, None, None);
                p.galley(
                    Pos2::new(kr.right() + 5.0, fc_y - lg.size().y * 0.5),
                    lg.clone(),
                    pal.muted,
                );
                kx = kr.right() + 5.0 + lg.size().x + 10.0;
            }

            // 主按钮：插入提示块
            let ptext = "插入提示块";
            let pg = layout_text(
                &p,
                ptext,
                bold(12.5),
                Color32::WHITE,
                0.0,
                None,
                None,
            );
            let primary_w = 19.0 * 2.0 + 14.0 + 7.0 + pg.size().x;
            let primary_rect = Rect::from_min_size(
                Pos2::new(card_rect.right() - MAIN_PAD_X - primary_w, footer_rect.top() + 14.0),
                Vec2::new(primary_w, 38.0),
            );
            let presp = ui
                .interact(
                    primary_rect,
                    Id::unique("callout_picker_insert"),
                    if closing { Sense::hover() } else { Sense::click() },
                )
                .on_hover_cursor(CursorIcon::PointingHand);
            let phov = ctx.animate_bool_with_time(
                Id::unique("callout_picker_insert_hov"),
                presp.hovered() && !closing,
                0.2,
            );
            let pactive = !closing && presp.is_pointer_button_down_on();
            if phov > 0.0 && phov < 1.0 {
                ctx.request_repaint();
            }
            if !closing && presp.clicked() {
                commit_clicked = true;
            }
            let pdy = if phov > 0.0 && !pactive { -1.0 * phov } else { 0.0 };
            let pscale = if pactive { 0.97 } else { 1.0 };
            let pdraw = Rect::from_center_size(
                Pos2::new(primary_rect.center().x, primary_rect.center().y + pdy),
                primary_rect.size() * pscale,
            );
            let pshadow = if phov > 0.5 {
                Color32::from_rgba_unmultiplied(99, 102, 241, 158)
            } else {
                Color32::from_rgba_unmultiplied(99, 102, 241, 133)
            };
            paint_soft_shadow(
                &p,
                pdraw,
                11,
                pshadow,
                if phov > 0.5 { 12.0 } else { 9.0 },
                if phov > 0.5 { 28.0 } else { 24.0 },
            );
            paint_gradient_rounded(&p, pdraw, 11, pal.primary, pal.primary2);
            let group_w = 14.0 + 7.0 + pg.size().x;
            let gx = pdraw.center().x - group_w * 0.5;
            paint_plus(
                &p,
                Pos2::new(gx + 7.0, pdraw.center().y),
                14.0,
                Color32::WHITE,
            );
            p.galley(
                Pos2::new(gx + 14.0 + 7.0, pdraw.center().y - pg.size().y * 0.5),
                pg,
                Color32::WHITE,
            );

            // 次按钮：取消
            let ctext = "取消";
            let cg = layout_text(
                &p,
                ctext,
                bold(12.5),
                pal.ink_soft,
                0.0,
                None,
                None,
            );
            let cancel_w = 17.0 * 2.0 + cg.size().x;
            let cancel_rect = Rect::from_min_size(
                Pos2::new(primary_rect.left() - 10.0 - cancel_w, footer_rect.top() + 14.0),
                Vec2::new(cancel_w, 38.0),
            );
            let cresp = ui
                .interact(
                    cancel_rect,
                    Id::unique("callout_picker_cancel"),
                    if closing { Sense::hover() } else { Sense::click() },
                )
                .on_hover_cursor(CursorIcon::PointingHand);
            let chov2 = ctx.animate_bool_with_time(
                Id::unique("callout_picker_cancel_hov"),
                cresp.hovered() && !closing,
                0.2,
            );
            let cactive = !closing && cresp.is_pointer_button_down_on();
            if chov2 > 0.0 && chov2 < 1.0 {
                ctx.request_repaint();
            }
            if !closing && cresp.clicked() {
                close_clicked = true;
            }
            let cdy = if chov2 > 0.0 && !cactive { -1.0 * chov2 } else { 0.0 };
            let cscale = if cactive { 0.97 } else { 1.0 };
            let cdraw = Rect::from_center_size(
                Pos2::new(cancel_rect.center().x, cancel_rect.center().y + cdy),
                cancel_rect.size() * cscale,
            );
            if chov2 > 0.01 {
                paint_soft_shadow(&p, cdraw, 11, rgb_alpha(pal.glow, (pal.glow.a() as f32 * chov2) as u8), 6.0, 16.0);
            }
            paint_crisp_rounded_fill(&p, cdraw, 11, pal.hover_bg);
            paint_crisp_rounded_stroke(
                &p,
                cdraw,
                11,
                1.0,
                mix(pal.card_border, pal.primary, chov2),
            );
            let ccol = mix(pal.ink_soft, pal.primary, chov2);
            let cg2 = layout_text(&p, ctext, bold(12.5), ccol, 0.0, None, None);
            p.galley(
                Pos2::new(
                    cdraw.center().x - cg2.size().x * 0.5,
                    cdraw.center().y - cg2.size().y * 0.5,
                ),
                cg2,
                ccol,
            );

            // 焦点锚：进场时把焦点从正文编辑区抢过来，避免在弹窗里输入却写进文档。
            let anchor_rect = Rect::from_min_size(card_rect.left_top(), Vec2::splat(1.0));
            let anchor_resp = ui.interact(
                anchor_rect,
                Id::unique("callout_picker_focus_anchor"),
                Sense::click(),
            );
            if st.focus_anchor {
                anchor_resp.request_focus();
                st.focus_anchor = false;
            }
        });
    let _ = &mut card_output;

    // 帧末把当前类型的编辑内容写回草稿槽。
    let cur_kind = st.kind;
    st.drafts[cur_kind] = Draft {
        title: title_val.clone(),
        body: body_val.clone(),
    };

    // 点击关闭 / 取消 / 遮罩：开始退场。
    if !closing && (close_clicked || backdrop_clicked) && st.closing_at.is_none() {
        st.closing_at = Some(now);
    }

    // 键盘：Esc 已在顶部处理；其余键只在未进入退场时响应。
    if !closing && st.closing_at.is_none() {
        let enter = ctx.input(|i| i.key_pressed(egui::Key::Enter));
        let cmd_or_ctrl = ctx.input(|i| i.modifiers.command || i.modifiers.ctrl);
        let typing = title_focused || body_focused;
        let mut switch_to: Option<usize> = None;
        if !typing && !commit_clicked && !close_clicked {
            for (key, idx) in [
                (egui::Key::Num1, 0usize),
                (egui::Key::Num2, 1),
                (egui::Key::Num3, 2),
                (egui::Key::Num4, 3),
                (egui::Key::Num5, 4),
            ] {
                if ctx.input(|i| i.key_pressed(key)) {
                    switch_to = Some(idx);
                    break;
                }
            }
            if switch_to.is_none() {
                if ctx.input(|i| i.key_pressed(egui::Key::ArrowDown)) {
                    switch_to = Some((st.kind + 1) % META.len());
                } else if ctx.input(|i| i.key_pressed(egui::Key::ArrowUp)) {
                    switch_to = Some((st.kind + META.len() - 1) % META.len());
                }
            }
        }
        let mut do_commit = commit_clicked;
        if enter && !commit_clicked && !close_clicked {
            if body_focused && !cmd_or_ctrl {
                // 正文 textarea 里普通 Enter 是换行，Cmd/Ctrl+Enter 才提交。
            } else {
                do_commit = true;
            }
        }
        if let Some(idx) = switch_to {
            st.drafts[st.kind].title = title_val.clone();
            st.drafts[st.kind].body = body_val.clone();
            st.kind = idx;
            title_val = st.drafts[idx].title.clone();
            body_val = st.drafts[idx].body.clone();
            ctx.request_repaint();
        }
        if do_commit {
            let meta = &META[st.kind];
            let t = title_val.trim();
            let b = body_val.trim();
            let title = if t.is_empty() { meta.short.to_string() } else { t.to_string() };
            let body = if b.is_empty() { meta.body.to_string() } else { b.to_string() };
            ctx.data_mut(|d| d.insert_temp(Id::unique(LAST_KIND_ID), st.kind));
            st.pending = Some((st.kind, title, body));
            st.emitted = false;
            st.closing_at = Some(now);
            ctx.request_repaint();
        }
    }

    // 退场阶段：70ms 后把结果交给调用方（插入动作在淡出中发生），240ms 后关闭。
    let mut result = CalloutPick::None;
    if let Some(start) = st.closing_at {
        let elapsed = now - start;
        if let Some((k, t, b)) = st.pending.clone() {
            if !st.emitted && elapsed >= INSERT_DELAY_MS {
                st.emitted = true;
                result = CalloutPick::Pick {
                    kind: META[k].kind,
                    title: t,
                    body: b,
                };
            }
        }
        if elapsed >= CLOSE_MS {
            // 清掉本次会话状态：下次打开重新读取「上次选中类型」并播放进场动画；
            // 草稿按参考页 JS 的作用域也不跨打开保留。
            ctx.data_mut(|d| d.remove::<PickerState>(state_key));
            return CalloutPick::Closed;
        }
        ctx.request_repaint();
    } else if now - st.opened_at < BOX_MS {
        ctx.request_repaint();
    }
    ctx.data_mut(|d| d.insert_temp(state_key, st));
    result
}
