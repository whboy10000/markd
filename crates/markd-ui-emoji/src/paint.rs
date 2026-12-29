//! 插入表情弹窗的绘制辅助。
//!
//! 这里保留表情弹窗专用的小型主题色板与自绘工具，避免依赖 `markd-ui`
//! 应用层私有模块；配色与工具条弹窗保持同一套明暗主题口径。

use egui::{Align2, Color32, CornerRadius, FontFamily, FontId, Painter, Pos2, Rect, Stroke, Vec2};
use markd_core_theme::theme::Theme;

pub(crate) fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let mix = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_unmultiplied(
        mix(a.r(), b.r()),
        mix(a.g(), b.g()),
        mix(a.b(), b.b()),
        mix(a.a(), b.a()),
    )
}

/// CSS `cubic-bezier(x1, y1, x2, y2)` 求值：先反解 `x(t) == x` 的参数 `t`，再取 `y(t)`。
/// 允许 `y` 超出 `[0, 1]`（弹簧回弹曲线）；`x1` / `x2` 必须在 `[0, 1]` 内。
pub(crate) fn cubic_bezier_ease(x: f32, c: (f32, f32, f32, f32)) -> f32 {
    if x <= 0.0 {
        return 0.0;
    }
    if x >= 1.0 {
        return 1.0;
    }
    let (x1, y1, x2, y2) = (c.0 as f64, c.1 as f64, c.2 as f64, c.3 as f64);
    let cx =
        |t: f64| 3.0 * (1.0 - t).powi(2) * t * x1 + 3.0 * (1.0 - t) * t.powi(2) * x2 + t * t * t;
    let cy =
        |t: f64| 3.0 * (1.0 - t).powi(2) * t * y1 + 3.0 * (1.0 - t) * t.powi(2) * y2 + t * t * t;
    let mut t = x as f64;
    for _ in 0..8 {
        let err = cx(t) - x as f64;
        if err.abs() < 1e-7 {
            return cy(t) as f32;
        }
        let dt = 1e-5;
        let deriv = (cx((t + dt).min(1.0)) - cx((t - dt).max(0.0))) / 2.0 / dt;
        if deriv.abs() < 1e-7 {
            break;
        }
        t = (t - err / deriv).clamp(0.0, 1.0);
    }
    cy(t) as f32
}

fn snap_rect_to_pixels(rect: Rect, ppp: f32) -> Rect {
    let ppp = ppp.max(0.1);
    let s = |v: f32| (v * ppp).round() / ppp;
    Rect::from_min_max(
        Pos2::new(s(rect.min.x), s(rect.min.y)),
        Pos2::new(s(rect.max.x), s(rect.max.y)),
    )
}

/// 圆角矩形外轮廓采样点（屏幕顺时针，每个圆角 8 段，无重复顶点）。
fn rounded_contour(rect: Rect, radius: f32) -> Vec<Pos2> {
    let r = radius.clamp(0.0, rect.width().min(rect.height()) * 0.5);
    if r <= 0.01 {
        return vec![
            rect.left_top(),
            rect.right_top(),
            rect.right_bottom(),
            rect.left_bottom(),
        ];
    }
    const SEG: usize = 8;
    let corners = [
        (
            Pos2::new(rect.left() + r, rect.top() + r),
            std::f32::consts::PI,
        ),
        (
            Pos2::new(rect.right() - r, rect.top() + r),
            std::f32::consts::PI * 1.5,
        ),
        (Pos2::new(rect.right() - r, rect.bottom() - r), 0.0),
        (
            Pos2::new(rect.left() + r, rect.bottom() - r),
            std::f32::consts::PI * 0.5,
        ),
    ];
    let mut pts = Vec::with_capacity(4 * SEG);
    for (c, a0) in corners {
        for k in 0..SEG {
            let a = a0 + std::f32::consts::FRAC_PI_2 * k as f32 / SEG as f32;
            pts.push(Pos2::new(c.x + r * a.cos(), c.y + r * a.sin()));
        }
    }
    pts
}

/// 135° 对角圆角渐变：单个三角扇 Mesh + 平面线性顶点色，GPU 插值颜色。
pub(crate) fn paint_gradient_rounded(
    painter: &Painter,
    rect: Rect,
    radius: u8,
    c0: Color32,
    c1: Color32,
) {
    if rect.width() <= 0.0 || rect.height() <= 0.0 {
        return;
    }
    let rect = snap_rect_to_pixels(rect, painter.ctx().pixels_per_point());
    let pts = rounded_contour(rect, radius as f32);
    let w = rect.width().max(1.0);
    let h = rect.height().max(1.0);
    let color_at = |p: Pos2| {
        let u = (p.x - rect.left()) / w;
        let v = (p.y - rect.top()) / h;
        lerp_color(c0, c1, ((u + v) * 0.5).clamp(0.0, 1.0))
    };
    let mut mesh = egui::Mesh::default();
    mesh.vertices.push(egui::epaint::Vertex::untextured(
        rect.center(),
        color_at(rect.center()),
    ));
    for &p in &pts {
        mesh.vertices
            .push(egui::epaint::Vertex::untextured(p, color_at(p)));
    }
    let n = pts.len() as u32;
    for i in 0..n {
        mesh.indices.extend_from_slice(&[0, 1 + i, 1 + (i + 1) % n]);
    }
    painter.add(egui::Shape::mesh(mesh));
}

pub(crate) fn shadow_blob(painter: &Painter, rect: Rect, radius: u8, blur: f32, color: Color32) {
    if color.a() == 0 {
        return;
    }
    let mut shape = egui::epaint::RectShape::filled(rect, CornerRadius::same(radius), color);
    shape.blur_width = blur;
    painter.add(egui::Shape::Rect(shape));
}

pub(crate) fn text_at(
    painter: &Painter,
    pos: Pos2,
    align: Align2,
    text: &str,
    size: f32,
    color: Color32,
    bold: bool,
) {
    let fam = if bold {
        FontFamily::Name("markd-bold".into())
    } else {
        FontFamily::Proportional
    };
    painter.text(pos, align, text, FontId::new(size, fam), color);
}

pub(crate) fn mono_bold() -> FontFamily {
    FontFamily::Name("markd-code-bold".into())
}

pub(crate) fn ellipsis_job(
    text: &str,
    font: FontId,
    color: Color32,
    max_w: f32,
) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::default();
    job.wrap = egui::text::TextWrapping {
        max_width: max_w,
        max_rows: 1,
        break_anywhere: true,
        overflow_character: Some('…'),
    };
    job.append(
        text,
        0.0,
        egui::TextFormat {
            font_id: font,
            color,
            ..Default::default()
        },
    );
    job
}

pub(crate) fn paint_x(
    painter: &Painter,
    center: Pos2,
    half: f32,
    color: Color32,
    wide: f32,
    angle: f32,
) {
    let stroke = Stroke::new(wide, color);
    let (s, c) = angle.sin_cos();
    let rot = |p: Vec2| Vec2::new(p.x * c - p.y * s, p.x * s + p.y * c);
    let a = center + rot(Vec2::new(-half, -half));
    let b = center + rot(Vec2::new(half, half));
    let d = center + rot(Vec2::new(-half, half));
    let e = center + rot(Vec2::new(half, -half));
    painter.line_segment([a, b], stroke);
    painter.line_segment([d, e], stroke);
}

pub(crate) fn paint_search_icon(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let s = size / 24.0;
    let stroke = Stroke::new(1.6 * s.max(0.8), color);
    let c = center + Vec2::new(-2.0 * s, -2.0 * s);
    painter.circle_stroke(c, 7.0 * s, stroke);
    painter.line_segment(
        [
            center + Vec2::new(3.5 * s, 3.5 * s),
            center + Vec2::new(8.0 * s, 8.0 * s),
        ],
        stroke,
    );
}

pub(crate) struct EpPalette {
    pub(crate) card: Color32,
    pub(crate) border: Color32,
    pub(crate) ink: Color32,
    pub(crate) ink_soft: Color32,
    pub(crate) muted: Color32,
    pub(crate) primary: Color32,
    pub(crate) primary2: Color32,
    pub(crate) pill: Color32,
    pub(crate) glow: Color32,
    pub(crate) line: Color32,
    pub(crate) foot_bg: Color32,
    pub(crate) dark: bool,
    pub(crate) shadow_big: Color32,
    pub(crate) shadow_mid: Color32,
    pub(crate) shadow_small: Color32,
    pub(crate) hover_shadow: Color32,
    pub(crate) tab_on_dark: Color32,
}

impl EpPalette {
    pub(crate) fn new(theme: &Theme) -> Self {
        let dark = theme.kind.is_dark();
        let rgba = Color32::from_rgba_unmultiplied;
        // 与 markd-ui 工具条 ToolbarPalette::from_dark 保持同一组明暗主题颜色。
        let (card, border, line, pill, ink, ink_soft, muted, primary, primary2, glow) = if dark {
            (
                rgba(22, 28, 47, 255),
                rgba(255, 255, 255, 23),
                rgba(255, 255, 255, 18),
                rgba(255, 255, 255, 15),
                rgba(231, 235, 245, 255),
                rgba(170, 180, 204, 255),
                rgba(107, 119, 150, 255),
                rgba(139, 147, 255, 255),
                rgba(167, 139, 250, 255),
                rgba(139, 147, 255, 71),
            )
        } else {
            (
                rgba(255, 255, 255, 255),
                rgba(20, 30, 60, 31),
                rgba(20, 30, 60, 18),
                rgba(239, 242, 249, 255),
                rgba(27, 34, 51, 255),
                rgba(90, 100, 120, 255),
                rgba(154, 163, 184, 255),
                rgba(99, 102, 241, 255),
                rgba(139, 92, 246, 255),
                rgba(99, 102, 241, 46),
            )
        };
        Self {
            card,
            border,
            ink,
            ink_soft,
            muted,
            primary,
            primary2,
            pill,
            glow,
            line,
            foot_bg: if dark {
                rgba(255, 255, 255, 5)
            } else {
                Color32::from_rgb(0xf8, 0xf9, 0xfd)
            },
            dark,
            shadow_big: if dark {
                rgba(0, 0, 0, 184)
            } else {
                rgba(28, 40, 100, 107)
            },
            shadow_mid: if dark {
                rgba(0, 0, 0, 128)
            } else {
                rgba(28, 40, 100, 46)
            },
            shadow_small: if dark {
                rgba(0, 0, 0, 90)
            } else {
                rgba(20, 30, 60, 15)
            },
            hover_shadow: if dark {
                rgba(0, 0, 0, 140)
            } else {
                rgba(30, 40, 100, 61)
            },
            tab_on_dark: Color32::from_rgb(0xc7, 0xcd, 0xff),
        }
    }

    /// 搜索框聚焦时的底色（参考页 `--hover-bg`）。
    pub(crate) fn card_bright(&self) -> Color32 {
        if self.dark {
            Color32::from_rgb(0x23, 0x2b, 0x46)
        } else {
            Color32::WHITE
        }
    }
}
