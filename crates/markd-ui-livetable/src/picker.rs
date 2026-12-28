//! 活表模板选择弹窗：按参考网页 `.live-modal / .lt-dlg` 1:1 复刻。
//!
//! 容器固定 1000×672（随窗口收缩），所有尺寸、配色、字号、圆角、阴影、
//! 入场/悬停/选中动效都直接对齐网页 CSS。整个弹窗用手工矩形布局绘制，
//! 避免 egui 自动布局在长文本卡片里把宽度撑爆。

use super::modal::{AdjustState, CusDraft, CusDraftField, PickerState};
use crate::model::{all_templates, preset_columns, seed_rows, template_meta};
use crate::palette::template_colors;
use egui::epaint::text::{LayoutJob, TextFormat};
use egui::{
    Align2, Area, Color32, Context, CursorIcon, FontFamily, FontId, Galley, Id, Layout, Margin,
    Order, Painter, Pos2, Rect, ScrollArea, Sense, Shape, Stroke, StrokeKind, TextEdit, Ui,
    UiBuilder, pos2, vec2,
};
use markd_core_theme::theme::{Theme, ThemeKind};
use std::sync::Arc;

#[derive(Clone, Copy)]
struct M {
    dark: bool,
    ink: Color32,
    ink_soft: Color32,
    muted: Color32,
    primary: Color32,
    primary2: Color32,
    line: Color32,
    line_strong: Color32,
    card: Color32,
    pill: Color32,
    foot_bg: Color32,
    paper_faint: Color32,
}

fn rgba(r: u8, g: u8, b: u8, a: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(r, g, b, (a.clamp(0.0, 1.0) * 255.0).round() as u8)
}

fn mixc(a: Color32, b: Color32, k: f32) -> Color32 {
    let k = k.clamp(0.0, 1.0);
    let f = |x: u8, y: u8| (x as f32 * (1.0 - k) + y as f32 * k).round() as u8;
    Color32::from_rgba_unmultiplied(
        f(a.r(), b.r()),
        f(a.g(), b.g()),
        f(a.b(), b.b()),
        f(a.a(), b.a()),
    )
}

fn with_alpha(c: Color32, a: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), (a.clamp(0.0, 1.0) * 255.0) as u8)
}

fn over(fg: Color32, bg: Color32) -> Color32 {
    let a = fg.a() as f32 / 255.0;
    let f = |x: u8, y: u8| (x as f32 * a + y as f32 * (1.0 - a)).round() as u8;
    Color32::from_rgb(f(fg.r(), bg.r()), f(fg.g(), bg.g()), f(fg.b(), bg.b()))
}

impl M {
    fn new(theme: &Theme) -> Self {
        let dark = matches!(theme.kind, ThemeKind::Dark);
        if dark {
            Self {
                dark,
                ink: Color32::from_rgb(0xe7, 0xeb, 0xf5),
                ink_soft: Color32::from_rgb(0xaa, 0xb4, 0xcc),
                muted: Color32::from_rgb(0x6b, 0x77, 0x96),
                primary: Color32::from_rgb(0x8b, 0x93, 0xff),
                primary2: Color32::from_rgb(0xa7, 0x8b, 0xfa),
                line: rgba(255, 255, 255, 0.07),
                line_strong: rgba(255, 255, 255, 0.13),
                card: Color32::from_rgb(0x16, 0x1c, 0x2f),
                pill: rgba(255, 255, 255, 0.06),
                foot_bg: rgba(255, 255, 255, 0.02),
                paper_faint: Color32::from_rgb(0x78, 0x84, 0xa3),
            }
        } else {
            Self {
                dark,
                ink: Color32::from_rgb(0x1b, 0x22, 0x33),
                ink_soft: Color32::from_rgb(0x5a, 0x64, 0x78),
                muted: Color32::from_rgb(0x9a, 0xa3, 0xb8),
                primary: Color32::from_rgb(0x63, 0x66, 0xf1),
                primary2: Color32::from_rgb(0x8b, 0x5c, 0xf6),
                line: rgba(20, 30, 60, 0.07),
                line_strong: rgba(20, 30, 60, 0.12),
                card: Color32::from_rgb(0xff, 0xff, 0xff),
                pill: Color32::from_rgb(0xef, 0xf2, 0xf9),
                foot_bg: Color32::from_rgb(0xf8, 0xf9, 0xfd),
                paper_faint: Color32::from_rgb(0x8a, 0x94, 0xac),
            }
        }
    }

    fn line_on_card(&self) -> Color32 {
        over(self.line, self.card)
    }

    fn strong_on_card(&self) -> Color32 {
        over(self.line_strong, self.card)
    }
}

struct S {
    m: M,
    bold: FontFamily,
}

const BOLD_NAME: &str = "markd-bold";

impl S {
    fn new(theme: &Theme, ctx: &Context) -> Self {
        let named = FontFamily::Name(BOLD_NAME.into());
        let has = ctx.fonts(|f| f.families().contains(&named));
        Self {
            m: M::new(theme),
            bold: if has { named } else { FontFamily::Proportional },
        }
    }

    fn font(&self, size: f32, weight: u16) -> FontId {
        if weight >= 700 {
            FontId::new(size, self.bold.clone())
        } else {
            FontId::new(size, FontFamily::Proportional)
        }
    }

    fn text(
        &self,
        painter: &Painter,
        pos: Pos2,
        anchor: Align2,
        text: &str,
        size: f32,
        weight: u16,
        color: Color32,
    ) -> Rect {
        painter.text(pos, anchor, text, self.font(size, weight), color)
    }

    fn layout(
        &self,
        ui: &Ui,
        text: &str,
        size: f32,
        weight: u16,
        color: Color32,
        max_width: f32,
        lh: f32,
    ) -> Arc<Galley> {
        let mut job = LayoutJob::default();
        job.wrap.max_width = max_width.max(1.0);
        job.wrap.break_anywhere = true;
        job.append(
            text,
            0.0,
            TextFormat {
                font_id: self.font(size, weight),
                color,
                line_height: Some(size * lh),
                ..Default::default()
            },
        );
        ui.fonts_mut(|f| f.layout_job(job))
    }
}

fn ease_out_cubic(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

fn ease_in_out(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

// ---------------------------------------------------------------- 绘制基础件

fn rounded_points(rect: Rect, radii: [f32; 4]) -> Vec<Pos2> {
    // 顺序：左上 → 右上 → 右下 → 左下（顺时针）。
    let [tl, tr, br, bl] = radii.map(|r| r.clamp(0.0, rect.width().min(rect.height()) * 0.5));
    let mut out = Vec::with_capacity(4 * 7);
    let arc = |cx: f32, cy: f32, r: f32, a0: f32, a1: f32, out: &mut Vec<Pos2>| {
        if r <= 0.01 {
            out.push(pos2(cx, cy));
            return;
        }
        let n = 6;
        for i in 0..=n {
            let a = a0 + (a1 - a0) * i as f32 / n as f32;
            out.push(pos2(cx + a.cos() * r, cy + a.sin() * r));
        }
    };
    use std::f32::consts::PI;
    arc(
        rect.left() + tl,
        rect.top() + tl,
        tl,
        PI,
        1.5 * PI,
        &mut out,
    );
    arc(
        rect.right() - tr,
        rect.top() + tr,
        tr,
        1.5 * PI,
        2.0 * PI,
        &mut out,
    );
    arc(
        rect.right() - br,
        rect.bottom() - br,
        br,
        0.0,
        0.5 * PI,
        &mut out,
    );
    arc(
        rect.left() + bl,
        rect.bottom() - bl,
        bl,
        0.5 * PI,
        PI,
        &mut out,
    );
    out
}

/// 135° 线性渐变圆角矩形（左上 c0 → 右下 c1），用三角扇网格贴合圆角轮廓。
fn gradient_rounded(painter: &Painter, rect: Rect, radii: [f32; 4], c0: Color32, c1: Color32) {
    if rect.width() <= 0.0 || rect.height() <= 0.0 {
        return;
    }
    let pts = rounded_points(rect, radii);
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(rect.center(), mixc(c0, c1, 0.5));
    for p in &pts {
        let tx = ((p.x - rect.left()) / rect.width()).clamp(0.0, 1.0);
        let ty = ((p.y - rect.top()) / rect.height()).clamp(0.0, 1.0);
        mesh.colored_vertex(*p, mixc(c0, c1, (tx + ty) * 0.5));
    }
    let n = pts.len() as u32;
    for i in 0..n {
        mesh.indices.extend_from_slice(&[0, 1 + i, 1 + (i + 1) % n]);
    }
    painter.add(Shape::mesh(mesh));
}

/// 水平三段渐变（用于顶部分隔线 / 卡片顶部强调线）。
fn h_gradient(painter: &Painter, rect: Rect, c0: Color32, c1: Color32, c2: Color32, mid: f32) {
    if rect.width() <= 0.0 || rect.height() <= 0.0 {
        return;
    }
    let mut mesh = egui::Mesh::default();
    let y0 = rect.top();
    let y1 = rect.bottom();
    let x0 = rect.left();
    let xm = rect.left() + rect.width() * mid;
    let x1 = rect.right();
    mesh.colored_vertex(pos2(x0, y0), c0);
    mesh.colored_vertex(pos2(x0, y1), c0);
    mesh.colored_vertex(pos2(xm, y0), c1);
    mesh.colored_vertex(pos2(xm, y1), c1);
    mesh.colored_vertex(pos2(x1, y0), c2);
    mesh.colored_vertex(pos2(x1, y1), c2);
    mesh.indices
        .extend_from_slice(&[0, 1, 2, 1, 3, 2, 2, 3, 4, 3, 5, 4]);
    painter.add(Shape::mesh(mesh));
}

/// 柔和的径向光晕（多层同心圆叠加模拟 blur，不依赖着色器）。
fn radial_glow(
    painter: &Painter,
    clip: Rect,
    center: Pos2,
    radius: f32,
    color: Color32,
    strength: f32,
) {
    if strength <= 0.001 || radius <= 0.5 {
        return;
    }
    let p = painter.with_clip_rect(clip);
    let layers = 9;
    for i in 0..layers {
        let t = i as f32 / (layers - 1) as f32;
        let r = radius * (1.0 - t * 0.94) + 0.6;
        let a = strength * 0.16 * (0.55 + t * 0.75);
        p.circle_filled(center, r, with_alpha(color, a));
    }
}

fn dashed_h(painter: &Painter, y: f32, x0: f32, x1: f32, color: Color32) {
    let mut x = x0;
    while x < x1 {
        let end = (x + 3.0).min(x1);
        painter.line_segment([pos2(x, y), pos2(end, y)], Stroke::new(1.0, color));
        x += 6.0;
    }
}

fn rotate(p: Pos2, center: Pos2, deg: f32) -> Pos2 {
    let a = deg.to_radians();
    let v = p - center;
    center + vec2(v.x * a.cos() - v.y * a.sin(), v.x * a.sin() + v.y * a.cos())
}

// ---------------------------------------------------------------- 图标（24×24 网格）

fn icon_map(rect: Rect, x: f32, y: f32) -> Pos2 {
    let s = rect.width().min(rect.height()) / 24.0;
    pos2(
        rect.center().x + (x - 12.0) * s,
        rect.center().y + (y - 12.0) * s,
    )
}

fn icon_line(painter: &Painter, rect: Rect, pts: &[(f32, f32)], color: Color32, w: f32) {
    let pts: Vec<Pos2> = pts.iter().map(|(x, y)| icon_map(rect, *x, *y)).collect();
    if pts.len() >= 2 {
        painter.add(Shape::line(pts, Stroke::new(w, color)));
    }
}

fn icon_rect(
    painter: &Painter,
    rect: Rect,
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    rad: f32,
    color: Color32,
    w: f32,
) {
    let r = Rect::from_min_max(icon_map(rect, x0, y0), icon_map(rect, x1, y1));
    painter.rect_stroke(
        r,
        rad * rect.width() / 24.0,
        Stroke::new(w, color),
        StrokeKind::Inside,
    );
}

fn heart_pts(rect: Rect) -> Vec<Pos2> {
    let mut pts = Vec::new();
    let n = 40;
    for i in 0..=n {
        let t = i as f32 / n as f32 * std::f32::consts::TAU;
        let x = 12.0 + 8.0 * t.sin().powi(3);
        let y = 11.0
            - 0.42
                * (13.0 * t.cos()
                    - 5.0 * (2.0 * t).cos()
                    - 2.0 * (3.0 * t).cos()
                    - (4.0 * t).cos());
        pts.push(icon_map(rect, x, y));
    }
    pts
}

/// 24×24 线条图标：按参考网页 LT_SVG 路径逐项复刻。
fn paint_icon(painter: &Painter, kind: &str, rect: Rect, color: Color32, sw: f32) {
    let s = rect.width().min(rect.height()) / 24.0;
    let w = (sw * s).max(1.0);
    match kind {
        "x" => {
            icon_line(painter, rect, &[(6.0, 6.0), (18.0, 18.0)], color, w);
            icon_line(painter, rect, &[(18.0, 6.0), (6.0, 18.0)], color, w);
        }
        "plus" => {
            icon_line(painter, rect, &[(12.0, 5.0), (12.0, 19.0)], color, w);
            icon_line(painter, rect, &[(5.0, 12.0), (19.0, 12.0)], color, w);
        }
        "search" => {
            painter.circle_stroke(icon_map(rect, 11.0, 11.0), 7.0 * s, Stroke::new(w, color));
            icon_line(painter, rect, &[(16.2, 16.2), (21.0, 21.0)], color, w);
        }
        "arrow" => {
            icon_line(painter, rect, &[(5.0, 12.0), (19.0, 12.0)], color, w);
            icon_line(
                painter,
                rect,
                &[(13.0, 6.0), (19.0, 12.0), (13.0, 18.0)],
                color,
                w,
            );
        }
        "spark" => {
            let star = vec![
                icon_map(rect, 12.0, 3.0),
                icon_map(rect, 13.6, 7.4),
                icon_map(rect, 18.0, 9.0),
                icon_map(rect, 13.6, 10.6),
                icon_map(rect, 12.0, 15.0),
                icon_map(rect, 10.4, 10.6),
                icon_map(rect, 6.0, 9.0),
                icon_map(rect, 10.4, 7.4),
                icon_map(rect, 12.0, 3.0),
            ];
            painter.add(Shape::line(star, Stroke::new(w * 0.85, color)));
            painter.circle_filled(icon_map(rect, 18.8, 17.5), 2.2 * s, color);
        }
        "info" => {
            painter.circle_stroke(icon_map(rect, 12.0, 12.0), 9.0 * s, Stroke::new(w, color));
            icon_line(painter, rect, &[(12.0, 11.0), (12.0, 16.0)], color, w);
            painter.circle_filled(icon_map(rect, 12.0, 8.0), 1.0 * s, color);
        }
        "lock" => {
            icon_rect(painter, rect, 5.0, 10.5, 19.0, 20.0, 2.2, color, w);
            icon_line(painter, rect, &[(8.2, 10.5), (8.2, 7.5)], color, w);
            let c = icon_map(rect, 12.0, 7.5);
            painter.circle_stroke(c, 3.8 * s, Stroke::new(w, color));
        }
        "grid" => {
            for (x, y) in [(3.0, 3.0), (13.5, 3.0), (3.0, 13.5), (13.5, 13.5)] {
                icon_rect(painter, rect, x, y, x + 7.5, y + 7.5, 1.8, color, w);
            }
        }
        "custom" | "cfg" => {
            icon_line(painter, rect, &[(4.0, 7.0), (13.0, 7.0)], color, w);
            icon_line(painter, rect, &[(17.0, 7.0), (20.0, 7.0)], color, w);
            icon_line(painter, rect, &[(4.0, 12.0), (7.0, 12.0)], color, w);
            icon_line(painter, rect, &[(11.0, 12.0), (20.0, 12.0)], color, w);
            icon_line(painter, rect, &[(4.0, 17.0), (15.0, 17.0)], color, w);
            icon_line(painter, rect, &[(19.0, 17.0), (20.0, 17.0)], color, w);
            painter.circle_stroke(icon_map(rect, 15.0, 7.0), 2.0 * s, Stroke::new(w, color));
            painter.circle_stroke(icon_map(rect, 9.0, 12.0), 2.0 * s, Stroke::new(w, color));
            painter.circle_stroke(icon_map(rect, 17.0, 17.0), 2.0 * s, Stroke::new(w, color));
        }
        "checkList" | "task" => {
            icon_line(painter, rect, &[(9.0, 6.0), (20.0, 6.0)], color, w);
            icon_line(painter, rect, &[(9.0, 12.0), (20.0, 12.0)], color, w);
            icon_line(painter, rect, &[(9.0, 18.0), (20.0, 18.0)], color, w);
            icon_line(
                painter,
                rect,
                &[(3.0, 6.0), (4.5, 7.5), (7.0, 5.0)],
                color,
                w,
            );
            icon_line(
                painter,
                rect,
                &[(3.0, 12.0), (4.5, 13.5), (7.0, 11.0)],
                color,
                w,
            );
            icon_line(
                painter,
                rect,
                &[(3.0, 18.0), (4.5, 19.5), (7.0, 17.0)],
                color,
                w,
            );
        }
        "heart" => {
            let pts = heart_pts(rect);
            painter.add(Shape::line(pts, Stroke::new(w, color)));
        }
        "server" | "dev" => {
            if kind == "server" {
                icon_rect(painter, rect, 3.0, 4.0, 21.0, 10.0, 2.0, color, w);
                icon_rect(painter, rect, 3.0, 14.0, 21.0, 20.0, 2.0, color, w);
                painter.circle_filled(icon_map(rect, 7.0, 7.0), 1.1 * s, color);
                painter.circle_filled(icon_map(rect, 7.0, 17.0), 1.1 * s, color);
            } else {
                icon_rect(painter, rect, 2.0, 3.0, 22.0, 17.0, 2.0, color, w);
                icon_line(painter, rect, &[(8.0, 21.0), (16.0, 21.0)], color, w);
                icon_line(painter, rect, &[(12.0, 17.0), (12.0, 21.0)], color, w);
            }
        }
        "cus" => {
            icon_rect(painter, rect, 3.0, 3.0, 21.0, 21.0, 3.5, color, w);
            icon_line(painter, rect, &[(3.0, 9.0), (21.0, 9.0)], color, w);
            icon_line(painter, rect, &[(9.0, 9.0), (9.0, 21.0)], color, w);
            icon_line(painter, rect, &[(13.0, 13.0), (17.0, 13.0)], color, w);
            icon_line(painter, rect, &[(13.0, 17.0), (17.0, 17.0)], color, w);
        }
        "fin" => {
            icon_rect(painter, rect, 3.0, 6.0, 21.0, 19.0, 2.5, color, w);
            icon_line(painter, rect, &[(3.0, 10.0), (21.0, 10.0)], color, w);
            painter.circle_filled(icon_map(rect, 16.5, 14.5), 1.5 * s, color);
        }
        "fit" => {
            let pts = [
                (12.0, 22.0),
                (8.6, 19.6),
                (6.0, 16.0),
                (5.6, 12.2),
                (7.0, 8.6),
                (9.8, 6.4),
                (10.1, 3.6),
                (12.6, 6.7),
                (13.9, 9.1),
                (14.6, 8.0),
                (14.0, 5.0),
                (16.7, 7.5),
                (18.8, 11.4),
                (19.0, 15.4),
                (17.0, 19.0),
                (14.2, 21.4),
                (12.0, 22.0),
            ];
            icon_line(painter, rect, &pts, color, w);
        }
        "wl" => {
            icon_rect(painter, rect, 2.0, 6.0, 22.0, 20.0, 2.0, color, w);
            icon_line(painter, rect, &[(2.0, 10.0), (22.0, 10.0)], color, w);
            icon_line(painter, rect, &[(7.0, 6.0), (9.5, 10.0)], color, w);
            icon_line(painter, rect, &[(12.0, 6.0), (14.5, 10.0)], color, w);
            icon_line(painter, rect, &[(17.0, 6.0), (19.5, 10.0)], color, w);
            icon_line(
                painter,
                rect,
                &[(10.0, 14.5), (12.5, 16.5), (16.5, 12.5)],
                color,
                w,
            );
        }
        "rct" => {
            icon_line(painter, rect, &[(7.0, 3.0), (7.0, 12.0)], color, w);
            icon_line(painter, rect, &[(4.0, 3.0), (4.0, 8.0)], color, w);
            icon_line(painter, rect, &[(10.0, 3.0), (10.0, 8.0)], color, w);
            icon_line(painter, rect, &[(4.0, 8.0), (10.0, 8.0)], color, w);
            icon_line(painter, rect, &[(7.0, 12.0), (7.0, 21.0)], color, w);
            icon_line(
                painter,
                rect,
                &[(16.0, 3.0), (13.0, 9.0), (16.0, 9.0), (16.0, 21.0)],
                color,
                w,
            );
        }
        "logo" => {
            icon_rect(painter, rect, 3.0, 4.0, 21.0, 20.0, 3.5, color, w);
            icon_line(painter, rect, &[(3.0, 9.0), (21.0, 9.0)], color, w);
            icon_line(painter, rect, &[(9.0, 9.0), (9.0, 20.0)], color, w);
            // 闪电小标
            let bolt = [
                icon_map(rect, 13.5, 10.1),
                icon_map(rect, 11.2, 14.2),
                icon_map(rect, 13.3, 14.2),
                icon_map(rect, 12.8, 17.9),
                icon_map(rect, 15.4, 13.5),
                icon_map(rect, 13.3, 13.5),
                icon_map(rect, 13.5, 10.1),
            ];
            painter.add(Shape::convex_polygon(
                bolt[..6].to_vec(),
                color,
                Stroke::NONE,
            ));
        }
        _ => {
            icon_rect(painter, rect, 4.0, 4.0, 20.0, 20.0, 3.0, color, w);
        }
    }
}

// ---------------------------------------------------------------- 模板数据

struct CatDef {
    id: &'static str,
    name: &'static str,
    icon: &'static str,
    desc: &'static str,
}

const CATS: [CatDef; 5] = [
    CatDef {
        id: "all",
        name: "全部模板",
        icon: "grid",
        desc: "8 个动态数据块模板，含可自由定义字段类型与计算列的自定义表格。",
    },
    CatDef {
        id: "custom",
        name: "自定义",
        icon: "custom",
        desc: "自己定义表头字段与数据类型，支持计算列、聚合统计和图形分析。",
    },
    CatDef {
        id: "eff",
        name: "效率管理",
        icon: "checkList",
        desc: "任务与清单，把待办、进度与收藏梳理清楚。",
    },
    CatDef {
        id: "life",
        name: "生活记录",
        icon: "heart",
        desc: "记账、打卡与菜谱换算，让日常记录更有条理。",
    },
    CatDef {
        id: "dev",
        name: "开发运维",
        icon: "server",
        desc: "设备监控与配置速查，查看资源负载、整理参数默认值与开关。",
    },
];

fn cat_name(cat: &str) -> &'static str {
    CATS.iter()
        .find(|c| c.id == cat)
        .map(|c| c.name)
        .unwrap_or("全部模板")
}

fn cat_count(cat: &str) -> usize {
    all_templates()
        .iter()
        .filter(|t| cat == "all" || t.cat == cat)
        .count()
}

struct MiniRow {
    dot: &'static str,
    name: &'static str,
    val: &'static str,
    bar: Option<u8>,
}

fn hex(s: &str) -> Color32 {
    let b = u32::from_str_radix(s.trim_start_matches('#'), 16).unwrap_or(0);
    Color32::from_rgb(
        ((b >> 16) & 0xff) as u8,
        ((b >> 8) & 0xff) as u8,
        (b & 0xff) as u8,
    )
}

fn mini_rows(id: &str) -> [MiniRow; 2] {
    let r = |dot, name, val, bar| MiniRow {
        dot,
        name,
        val,
        bar,
    };
    match id {
        "task" => [
            r("#8b5cf6", "重构编辑器工具栏图标", "进行中", None),
            r("#6d28d9", "批注悬浮卡片交互", "已完成", None),
        ],
        "fin" => [
            r("#9333ea", "午餐 · 牛肉面", "¥35.00", None),
            r("#6d28d9", "房租", "¥1,800.00", None),
        ],
        "fit" => [
            r("#6d28d9", "晨间跑步", "30 分钟", None),
            r("#6d28d9", "阅读 20 页", "25 分钟", None),
        ],
        "wl" => [
            r("#6d28d9", "星际穿越", "已看完", None),
            r("#8b5cf6", "三体", "在看", None),
        ],
        "dev" => [
            r("#6d28d9", "Web-Server-01", "在线", Some(23)),
            r("#6d28d9", "DB-Master", "在线", Some(67)),
        ],
        "cfg" => [
            r("#6b21a8", "server.port", "8080", None),
            r("#a78bfa", "slow_query_log", "OFF", None),
        ],
        "rct" => [
            r("#a855f7", "鸡蛋", "2 个", None),
            r("#a855f7", "低筋面粉", "60 g", None),
        ],
        "cus" => [
            r("#7c3aed", "年度服务器续费", "¥8,000", None),
            r("#a78bfa", "Q4 市场投放", "¥15,000", None),
        ],
        _ => [r("#7c3aed", "", "", None), r("#7c3aed", "", "", None)],
    }
}

fn filtered_ids(q: &str, cat: &str) -> Vec<&'static str> {
    let raw = q.trim().to_lowercase();
    let tokens: Vec<&str> = raw.split_whitespace().filter(|t| !t.is_empty()).collect();
    let all = all_templates();
    let mut out = Vec::new();
    for m in &all {
        if tokens.is_empty() {
            if cat == "all" || m.cat == cat {
                out.push(m.id);
            }
        } else {
            let mut hay =
                format!("{} {} {} {}", m.name, m.desc, cat_name(m.cat), m.tags).to_lowercase();
            for r in seed_rows(m.id) {
                if let Some(v) = r
                    .get("name")
                    .or_else(|| r.get("note"))
                    .and_then(|v| v.as_str())
                {
                    hay.push(' ');
                    hay.push_str(&v.to_lowercase());
                }
            }
            if tokens.iter().all(|t| hay.contains(t)) {
                out.push(m.id);
            }
        }
    }
    out
}

fn count_label(id: &str) -> String {
    let unit = template_meta(id).map(|m| m.unit).unwrap_or("条");
    format!("{} {}", seed_rows(id).len(), unit)
}

// ---------------------------------------------------------------- 主入口

pub(super) fn show_picker(state: &mut PickerState, ctx: &Context, theme: &Theme) {
    let now = ctx.input(|i| i.time);
    if state.opened_at <= 0.0 {
        state.opened_at = now;
        state.grid_anim_at = now;
    }
    let open_t = ((now - state.opened_at) / 0.40).clamp(0.0, 1.0) as f32;
    let open_alpha_t = ((now - state.opened_at) / 0.26).clamp(0.0, 1.0) as f32;
    if open_t < 1.0 || open_alpha_t < 1.0 {
        ctx.request_repaint_after(std::time::Duration::from_millis(16));
    }
    let open_e = ease_out_cubic(open_t);
    let open_alpha = 0.35 + 0.65 * ease_out_cubic(open_alpha_t);
    let s = S::new(theme, ctx);
    let m = s.m;

    let screen = ctx.content_rect();
    let dlg_w = 1000.0_f32.min((screen.width() - 44.0).max(420.0));
    let dlg_h = 672.0_f32.min((screen.height() - 48.0).max(320.0));
    let center = screen.center();
    let base_pos = pos2(center.x - dlg_w * 0.5, center.y - dlg_h * 0.5);
    let dlg_pos = base_pos + vec2(0.0, 18.0 * (1.0 - open_e));

    // ---- 遮罩层 -----------------------------------------------------------
    let mut mask_clicked = false;
    Area::new(Id::unique("live_mask"))
        .order(Order::Middle)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let (r, resp) = ui.allocate_exact_size(screen.size(), Sense::click());
            let mask = if m.dark {
                rgba(3, 5, 14, 0.72)
            } else {
                rgba(13, 19, 44, 0.42)
            };
            ui.painter().rect_filled(r, 0.0, mask);
            mask_clicked = resp.clicked();
        });

    // ---- 弹窗主体 ---------------------------------------------------------
    let picker_id = Id::unique("live_picker");
    let mut close_clicked = false;
    let mut picked: Option<&'static str> = None;
    let mut open_adj: Option<&'static str> = None;
    let mut open_cus = false;
    let mut cat_clicked: Option<&'static str> = None;
    let mut reset_clicked = false;
    let mut clear_clicked = false;
    let mut search_changed = false;
    let mut search_focus_for_clear = false;

    Area::new(picker_id)
        .order(Order::Foreground)
        .fixed_pos(dlg_pos)
        .movable(false)
        .interactable(true)
        .show(ctx, |ui| {
            ui.set_clip_rect(screen);
            ui.multiply_opacity(open_alpha);
            let (dlg, _) = ui.allocate_exact_size(vec2(dlg_w, dlg_h), Sense::hover());
            let p = ui.painter().clone();
            let head_h = 78.0_f32.min(dlg_h * 0.24);
            let foot_h = 37.0_f32.min(dlg_h * 0.15);
            let body = Rect::from_min_max(
                pos2(dlg.left(), dlg.top() + head_h),
                pos2(dlg.right(), dlg.bottom() - foot_h),
            );
            let head = Rect::from_min_max(dlg.min, pos2(dlg.right(), body.top()));
            let foot = Rect::from_min_max(pos2(dlg.left(), body.bottom()), dlg.max);

            // 阴影：多层外扩矩形近似 CSS 大阴影。
            if m.dark {
                p.rect_filled(dlg.expand(10.0).translate(vec2(0.0, 18.0)), 34.0, rgba(0, 0, 0, 0.38));
                p.rect_filled(dlg.expand(24.0).translate(vec2(0.0, 28.0)), 48.0, rgba(0, 0, 0, 0.30));
            } else {
                p.rect_filled(dlg.expand(3.0).translate(vec2(0.0, 3.0)), 27.0, rgba(20, 30, 60, 0.08));
                p.rect_filled(dlg.expand(14.0).translate(vec2(0.0, 24.0)), 38.0, rgba(24, 34, 80, 0.14));
                p.rect_filled(dlg.expand(28.0).translate(vec2(0.0, 34.0)), 52.0, rgba(24, 34, 80, 0.10));
            }
            p.rect_filled(dlg, 24.0, m.card);

            // 弹窗内的两处径向光晕（超界部分裁到弹窗矩形内）。
            radial_glow(
                &p,
                dlg,
                pos2(dlg.left() + 25.0, dlg.top() - 15.0),
                145.0,
                m.primary,
                0.14,
            );
            radial_glow(
                &p,
                dlg,
                pos2(dlg.right() - 20.0, dlg.bottom() + 20.0),
                160.0,
                m.primary2,
                0.12,
            );

            // 头部：135° 渐变 + 底部分隔线 + 渐变高光线。
            let head_bg0 = mixc(m.card, m.primary, 0.07);
            gradient_rounded(&p, head, [24.0, 24.0, 0.0, 0.0], head_bg0, m.card);
            p.line_segment(
                [pos2(head.left(), head.bottom()), pos2(head.right(), head.bottom())],
                Stroke::new(1.0, m.line),
            );
            h_gradient(
                &p,
                Rect::from_min_max(
                    pos2(head.left(), head.bottom()),
                    pos2(head.right(), head.bottom() + 1.0),
                ),
                rgba(0, 0, 0, 0.0),
                with_alpha(m.primary, 0.24),
                rgba(0, 0, 0, 0.0),
                0.19,
            );

            // 顶部 1px 渐变高光线（left 12% → right 12%）。
            h_gradient(
                &p,
                Rect::from_min_max(
                    pos2(dlg.left() + dlg_w * 0.12, dlg.top()),
                    pos2(dlg.right() - dlg_w * 0.12, dlg.top() + 1.0),
                ),
                rgba(0, 0, 0, 0.0),
                with_alpha(m.primary, 0.58),
                rgba(0, 0, 0, 0.0),
                0.5,
            );

            // 弹窗边框
            p.rect_stroke(dlg, 24.0, Stroke::new(1.0, m.line_strong), StrokeKind::Inside);

            // ---- 头部内容 ----
            let mic = Rect::from_min_size(
                pos2(dlg.left() + 22.0, head.top() + 19.0),
                vec2(42.0, 42.0),
            );
            // 图标阴影
            p.rect_filled(
                mic.translate(vec2(0.0, 8.0)).expand(3.0),
                16.0,
                with_alpha(m.primary, if m.dark { 0.20 } else { 0.18 }),
            );
            gradient_rounded(&p, mic, [13.0; 4], m.primary, m.primary2);
            paint_icon(&p, "logo", mic.shrink(10.0), Color32::WHITE, 2.0);

            let title_x = mic.right() + 12.0;
            let title_y = head.top() + 17.0;
            let title_rect = s.text(
                &p,
                pos2(title_x, title_y),
                Align2::LEFT_TOP,
                "插入活表",
                17.0,
                800,
                m.ink,
            );
            let badge_pos = pos2(title_rect.right() + 8.0, title_y + 2.0);
            let badge_gal = s.layout(ui, "LIVE TABLE", 10.0, 800, m.primary, 120.0, 1.4);
            let badge_w = badge_gal.size().x + 12.0;
            let badge_rect = Rect::from_min_size(badge_pos, vec2(badge_w, 20.0));
            p.rect_filled(
                badge_rect,
                6.0,
                mixc(m.card, m.primary, 0.10),
            );
            p.rect_stroke(
                badge_rect,
                6.0,
                Stroke::new(1.0, with_alpha(m.primary, 0.16)),
                StrokeKind::Inside,
            );
            p.galley(badge_pos + vec2(6.0, 2.0), badge_gal, m.primary);

            s.text(
                &p,
                pos2(title_x, title_y + 27.0),
                Align2::LEFT_TOP,
                "选择活表模板，或从空白开始自定义字段与计算列",
                11.5,
                500,
                m.muted,
            );

            // 右上计数胶囊
            let pill_text = format!("{} 个模板 · 含自定义表格", all_templates().len());
            let pill_gal = s.layout(ui, &pill_text, 10.5, 700, m.primary, 240.0, 1.4);
            let pill_w = pill_gal.size().x + 20.0 + 11.0; // 左右 padding + 圆点(5)+gap6
            let pill_rect = Rect::from_min_size(
                pos2(
                    dlg.right() - 22.0 - 38.0 - pill_w,
                    head.top() + (head_h - 27.0) * 0.5,
                ),
                vec2(pill_w, 27.0),
            );
            p.rect_filled(pill_rect, 99.0, mixc(m.card, m.primary, 0.06));
            p.rect_stroke(
                pill_rect,
                99.0,
                Stroke::new(1.0, mixc(m.line_on_card(), m.primary, 0.16)),
                StrokeKind::Inside,
            );
            let dot = pos2(pill_rect.left() + 12.5, pill_rect.center().y);
            p.circle_filled(dot, 4.5, with_alpha(m.primary, 0.12));
            p.circle_filled(dot, 2.5, mixc(m.primary, m.primary2, 0.4));
            p.galley(
                pos2(pill_rect.left() + 20.0, pill_rect.center().y - pill_gal.size().y * 0.5),
                pill_gal,
                m.primary,
            );

            // 关闭按钮（右上角，悬停旋转 90°、变紫）
            let mx_rect = Rect::from_min_size(
                pos2(dlg.right() - 15.0 - 32.0, dlg.top() + 15.0),
                vec2(32.0, 32.0),
            );
            let mx_resp = ui.interact(mx_rect, picker_id.with("close"), Sense::click());
            if mx_resp.hovered() {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            }
            let mx_h = ui
                .ctx()
                .animate_bool_with_time(picker_id.with("close_hover"), mx_resp.hovered(), 0.20);
            if mx_h > 0.001 {
                p.rect_filled(mx_rect, 10.0, with_alpha(m.pill, mx_h));
            }
            let mx_color = mixc(m.muted, m.primary, mx_h);
            let mc = mx_rect.center();
            let mut ico = [
                pos2(mc.x - 6.0, mc.y - 6.0),
                pos2(mc.x + 6.0, mc.y + 6.0),
                pos2(mc.x + 6.0, mc.y - 6.0),
                pos2(mc.x - 6.0, mc.y + 6.0),
            ];
            for v in &mut ico {
                *v = rotate(*v, mc, 90.0 * ease_in_out(mx_h));
            }
            let sw = (1.9_f32).max(1.0);
            p.line_segment([ico[0], ico[1]], Stroke::new(sw, mx_color));
            p.line_segment([ico[2], ico[3]], Stroke::new(sw, mx_color));
            if mx_resp.clicked() {
                close_clicked = true;
            }

            // ---- 左侧分类栏 ----
            let side_w = 200.0_f32.min((dlg_w * 0.28).max(168.0));
            let side = Rect::from_min_max(
                pos2(dlg.left(), body.top()),
                pos2(dlg.left() + side_w, body.bottom()),
            );
            // 侧栏背景（左下圆角 24）
            gradient_rounded(
                &p,
                side,
                [0.0, 0.0, 24.0, 0.0],
                mixc(m.card, m.primary, 0.026),
                m.card,
            );
            p.line_segment(
                [pos2(side.right(), side.top()), pos2(side.right(), side.bottom())],
                Stroke::new(1.0, m.line),
            );

            // 侧栏标题
            let sh_y = side.top() + 14.0;
            s.text(
                &p,
                pos2(side.left() + 11.0 + 8.0, sh_y + 7.5),
                Align2::LEFT_CENTER,
                "模板分类",
                10.0,
                750,
                m.muted,
            );
            let em = s.layout(ui, "CATEGORIES", 9.5, 600, with_alpha(m.paper_faint, 0.75), 150.0, 1.3);
            p.galley(
                pos2(
                    side.right() - 11.0 - 8.0 - em.size().x,
                    sh_y + 7.5 - em.size().y * 0.5,
                ),
                em,
                with_alpha(m.paper_faint, 0.75),
            );

            // 分类按钮
            let cat_top = sh_y + 15.0 + 9.0;
            for (i, c) in CATS.iter().enumerate() {
                let cr = Rect::from_min_size(
                    pos2(side.left() + 11.0, cat_top + i as f32 * 40.0),
                    vec2(side.width() - 22.0, 37.0),
                );
                let br = ui.interact(cr, picker_id.with(("cat", c.id)), Sense::click());
                let on = state.cat == c.id && state.q.trim().is_empty();
                let hover = br.hovered();
                if hover {
                    ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                }
                let ht = ui
                    .ctx()
                    .animate_bool_with_time(picker_id.with(("cat_h", c.id)), hover && !on, 0.18);
                if on {
                    p.rect_filled(
                        cr,
                        11.0,
                        mixc(m.card, m.primary, if m.dark { 0.15 } else { 0.085 }),
                    );
                    p.rect_stroke(
                        cr,
                        11.0,
                        Stroke::new(1.0, with_alpha(m.primary, 0.17)),
                        StrokeKind::Inside,
                    );
                    // 左侧 3px 渐变指示条
                    let bar = Rect::from_min_max(
                        pos2(cr.left() - 1.0, cr.top() + 9.0),
                        pos2(cr.left() + 2.0, cr.bottom() - 9.0),
                    );
                    gradient_rounded(&p, bar, [3.0; 4], m.primary, m.primary2);
                } else if ht > 0.001 {
                    p.rect_filled(cr, 11.0, with_alpha(m.pill, ht));
                }
                let ic_bg = Rect::from_min_size(pos2(cr.left() + 8.0, cr.center().y - 12.5), vec2(25.0, 25.0));
                if on {
                    gradient_rounded(&p, ic_bg, [8.0; 4], m.primary, m.primary2);
                } else if ht > 0.001 {
                    // 悬停时图标底保持 pill；背景已经变 pill，这里补一层更明显的底色
                    p.rect_filled(ic_bg, 8.0, with_alpha(with_alpha(m.card, 0.5), ht));
                }
                let ic_color = if on {
                    Color32::WHITE
                } else {
                    mixc(m.ink_soft, m.ink, ht)
                };
                paint_icon(&p, c.icon, ic_bg.shrink(6.0), ic_color, 2.0);

                let name_color = if on {
                    m.primary
                } else {
                    mixc(m.ink_soft, m.ink, ht)
                };
                s.text(
                    &p,
                    pos2(ic_bg.right() + 8.0, cr.center().y),
                    Align2::LEFT_CENTER,
                    c.name,
                    12.0,
                    600,
                    name_color,
                );

                // 计数胶囊
                let cnt = cat_count(c.id);
                let ct_w = 19.0_f32.max(12.0 + cnt.to_string().len() as f32 * 5.5);
                let ct_rect = Rect::from_min_size(
                    pos2(cr.right() - 8.0 - ct_w, cr.center().y - 8.5),
                    vec2(ct_w, 17.0),
                );
                let ct_bg = if on {
                    with_alpha(m.primary, 0.12)
                } else {
                    over(m.pill, m.card)
                };
                p.rect_filled(ct_rect, 99.0, ct_bg);
                s.text(
                    &p,
                    ct_rect.center(),
                    Align2::CENTER_CENTER,
                    &cnt.to_string(),
                    9.5,
                    750,
                    if on { m.primary } else { m.muted },
                );
                if br.clicked() {
                    cat_clicked = Some(c.id);
                }
            }

            // 侧栏底部提示卡片（margin-top:auto）
            let tip_x = side.left() + 11.0;
            let tip_w = side.width() - 22.0;
            let tip_text = "插入后仍是文章的一部分：可直接编辑单元格、增删记录；自定义表格还能配置表头类型与计算列，修改会随文档一起自动保存。";
            let tip_gal = s.layout(ui, tip_text, 10.0, 500, m.ink_soft, tip_w - 20.0, 1.65);
            let tip_h = 10.0 + 15.0 + 4.0 + tip_gal.size().y + 9.0;
            let tip = Rect::from_min_size(
                pos2(tip_x, side.bottom() - 12.0 - tip_h.max(96.0)),
                vec2(tip_w, tip_h.max(96.0)),
            );
            gradient_rounded(
                &p,
                tip,
                [13.0; 4],
                mixc(m.card, m.primary, 0.07),
                mixc(m.card, m.primary2, 0.04),
            );
            p.rect_stroke(
                tip,
                13.0,
                Stroke::new(1.0, mixc(m.line_on_card(), m.primary, 0.13)),
                StrokeKind::Inside,
            );
            radial_glow(
                &p,
                tip,
                pos2(tip.right() - 4.0, tip.bottom() - 2.0),
                50.0,
                m.primary,
                0.30,
            );
            paint_icon(
                &p,
                "spark",
                Rect::from_min_size(pos2(tip.left() + 10.0, tip.top() + 10.0 + 1.0), vec2(12.0, 12.0)),
                m.primary,
                2.0,
            );
            s.text(
                &p,
                pos2(tip.left() + 10.0 + 12.0 + 5.0, tip.top() + 10.0 + 7.5),
                Align2::LEFT_CENTER,
                "活表 · 动态数据块",
                10.5,
                750,
                m.primary,
            );
            p.galley(
                pos2(tip.left() + 10.0, tip.top() + 10.0 + 15.0 + 4.0),
                tip_gal,
                m.ink_soft,
            );

            // ---- 右侧主区域 ----
            let main = Rect::from_min_max(pos2(side.right(), body.top()), pos2(dlg.right(), body.bottom()));
            let main_head_h = 64.0_f32;
            let main_head = Rect::from_min_max(main.min, pos2(main.right(), main.top() + main_head_h));

            // 当前标题/搜索状态
            let raw_q = state.q.trim().to_string();
            let tokens: Vec<&str> = raw_q.split_whitespace().collect();
            let ids = filtered_ids(&state.q, &state.cat);
            let cat = CATS
                .iter()
                .find(|c| c.id == state.cat)
                .unwrap_or(&CATS[0]);
            let (main_title, main_desc) = if !tokens.is_empty() {
                (
                    format!("搜索 “{}”", raw_q),
                    if ids.is_empty() {
                        "没有找到匹配的模板，换个关键词试试".to_string()
                    } else {
                        format!("在全部分类中找到 {} 个匹配模板", ids.len())
                    },
                )
            } else {
                (cat.name.to_string(), cat.desc.to_string())
            };

            let mh_cy = main_head.top() + 15.0 + 9.5;
            let mh_dot = pos2(main.left() + 20.0 + 3.0, mh_cy);
            p.circle_filled(mh_dot, 5.5, with_alpha(m.primary, 0.13));
            p.circle_filled(mh_dot, 3.0, mixc(m.primary, m.primary2, 0.45));
            let title_rect = s.text(
                &p,
                pos2(mh_dot.x + 3.0 + 7.0, mh_cy),
                Align2::LEFT_CENTER,
                &main_title,
                13.5,
                750,
                m.ink,
            );
            let cw = 19.0_f32.max(12.0 + ids.len().to_string().len() as f32 * 5.5);
            let count_rect = Rect::from_min_size(
                pos2(title_rect.right() + 7.0, mh_cy - 9.5),
                vec2(cw, 19.0),
            );
            p.rect_filled(count_rect, 6.0, over(m.pill, m.card));
            s.text(
                &p,
                count_rect.center(),
                Align2::CENTER_CENTER,
                &ids.len().to_string(),
                9.5,
                700,
                m.muted,
            );
            s.text(
                &p,
                pos2(main.left() + 20.0, main_head.top() + 36.0),
                Align2::LEFT_TOP,
                &main_desc,
                11.0,
                500,
                m.muted,
            );

            // 搜索框：宽 224、高 36，给图标与占位文字留出呼吸空间；
            // 此前 196×34 的盒子配 2px 水平边距，文字与放大镜/左框贴得太紧。
            let search_rect = Rect::from_min_size(
                pos2(main.right() - 20.0 - 224.0, main_head.top() + 15.5),
                vec2(224.0, 36.0),
            );
            let search_id = picker_id.with("search");
            let search_focused = ui.memory(|mem| mem.has_focus(search_id));
            let search_hover = ui.rect_contains_pointer(search_rect);
            let border_c = if search_focused {
                m.primary
            } else if search_hover {
                mixc(m.strong_on_card(), m.primary, 0.25)
            } else {
                m.strong_on_card()
            };
            if search_focused {
                // 3px 外发光
                for (e, a) in [(3.0, 0.05), (2.0, 0.08), (1.0, 0.12)] {
                    p.rect_filled(search_rect.expand(e), 10.0 + e, with_alpha(m.primary, a));
                }
            }
            p.rect_filled(
                search_rect,
                10.0,
                if search_focused {
                    m.card
                } else {
                    over(m.pill, m.card)
                },
            );
            p.rect_stroke(
                search_rect,
                10.0,
                Stroke::new(1.0, border_c),
                StrokeKind::Inside,
            );
            // 搜索图标：距左框 13px，与文字之间再留 15px 间距。
            paint_icon(
                &p,
                "search",
                Rect::from_min_size(
                    pos2(search_rect.left() + 13.0, search_rect.center().y - 7.0),
                    vec2(14.0, 14.0),
                ),
                if search_focused { m.primary } else { m.muted },
                2.0,
            );
            // 输入框本体（透明边框）：左侧避开图标、右侧给清空按钮留位，
            // 文本内边距 6px，并在整行高度内垂直居中，避免占位文字顶到边框。
            let te_rect = Rect::from_min_max(
                pos2(search_rect.left() + 36.0, search_rect.top() + 1.0),
                pos2(search_rect.right() - 30.0, search_rect.bottom() - 1.0),
            );
            let te = TextEdit::singleline(&mut state.q)
                .id(search_id)
                .frame(egui::Frame::NONE)
                .margin(Margin::symmetric(6, 0))
                .align(egui::Align2::LEFT_CENTER)
                .font(s.font(11.5, 500))
                .text_color(m.ink)
                .hint_text(
                    egui::RichText::new("搜索模板 / 场景...")
                        .font(s.font(11.5, 500))
                        .color(m.muted),
                )
                .desired_width(te_rect.width());
            let te_resp = ui
                .scope_builder(
                    UiBuilder::new()
                        .max_rect(te_rect)
                        .layout(Layout::left_to_right(egui::Align::Center)),
                    |ui| ui.add_sized(te_rect.size(), te),
                )
                .inner;
            if te_resp.changed() {
                search_changed = true;
            }
            // 清空按钮（有内容才显示）
            if !state.q.is_empty() {
                let clear_rect = Rect::from_min_size(
                    pos2(search_rect.right() - 5.0 - 22.0, search_rect.center().y - 11.0),
                    vec2(22.0, 22.0),
                );
                let cr = ui.interact(clear_rect, picker_id.with("search_clear"), Sense::click());
                if cr.hovered() {
                    ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                    p.rect_filled(clear_rect, 6.0, over(m.pill, m.card));
                }
                paint_icon(
                    &p,
                    "x",
                    clear_rect.shrink(5.5),
                    if cr.hovered() { m.ink } else { m.muted },
                    2.0,
                );
                if cr.clicked() {
                    clear_clicked = true;
                    search_focus_for_clear = true;
                }
            }
            // 自动聚焦（参考网页 170ms 后聚焦搜索框）
            if state.focus_search_pending && now - state.opened_at >= 0.17 {
                ui.memory_mut(|mem| mem.request_focus(search_id));
                state.focus_search_pending = false;
            }

            // ---- 卡片网格 ----
            let grid_rect = Rect::from_min_max(
                pos2(main.left() + 20.0, main_head.bottom() + 3.0),
                pos2(main.right() - 20.0, main.bottom() - 17.0),
            );
            // 搜索/分类/动画计时
            let grid_anim_at = state.grid_anim_at;

            ui.scope_builder(
                UiBuilder::new()
                    .max_rect(grid_rect)
                    .layout(Layout::top_down(egui::Align::LEFT)),
                |ui| {
                    ui.set_clip_rect(grid_rect);
                    if ids.is_empty() {
                        // 空状态
                        let card_w = grid_rect.width();
                        let empty_h = 260.0_f32;
                        let er = Rect::from_min_size(grid_rect.min, vec2(card_w.min(grid_rect.width()), empty_h));
                        let p = ui.painter();
                        p.rect_filled(er, 16.0, mixc(m.card, m.primary, 0.02));
                        let mut ep = p.clone();
                        ep.set_clip_rect(er);
                        // 虚线边框用短线段近似
                        let ec = over(m.line_strong, m.card);
                        for (x, y0, y1) in [(er.left(), er.top(), er.bottom()), (er.right(), er.top(), er.bottom())] {
                            let mut y = y0;
                            while y < y1 {
                                ep.line_segment([pos2(x, y), pos2(x, (y + 4.0).min(y1))], Stroke::new(1.0, ec));
                                y += 8.0;
                            }
                        }
                        for (y, x0, x1) in [(er.top(), er.left(), er.right()), (er.bottom(), er.left(), er.right())] {
                            let mut x = x0;
                            while x < x1 {
                                ep.line_segment([pos2(x, y), pos2((x + 4.0).min(x1), y)], Stroke::new(1.0, ec));
                                x += 8.0;
                            }
                        }
                        let cx = er.center().x;
                        let ic = Rect::from_center_size(pos2(cx, er.top() + 34.0 + 22.0), vec2(44.0, 44.0));
                        p.rect_filled(ic, 14.0, with_alpha(m.primary, 0.09));
                        paint_icon(p, "search", ic.shrink(12.0), m.primary, 2.0);
                        s.text(p, pos2(cx, ic.bottom() + 8.0 + 8.0), Align2::CENTER_CENTER, "没有找到匹配的模板", 13.0, 750, m.ink);
                        let sub = s.layout(ui, "试试搜索「任务」「记账」「菜谱」，或清空关键词查看全部模板", 11.0, 500, m.muted, er.width() - 40.0, 1.6);
                        let sub_sz = sub.size();
                        p.galley(pos2(cx - sub_sz.x * 0.5, ic.bottom() + 8.0 + 18.0), sub, m.muted);
                        let btn_rect = Rect::from_center_size(pos2(cx, ic.bottom() + 8.0 + 18.0 + sub_sz.y + 12.0 + 14.5), vec2(72.0, 29.0));
                        let b = ui.interact(btn_rect, picker_id.with("empty_reset"), Sense::click());
                        if b.hovered() {
                            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                        }
                        let hb = ui.ctx().animate_bool_with_time(picker_id.with("empty_reset_h"), b.hovered(), 0.18);
                        p.rect_filled(btn_rect, 9.0, mixc(m.card, m.primary, 0.0 + 0.08 * hb));
                        p.rect_stroke(btn_rect, 9.0, Stroke::new(1.0, mixc(m.line_on_card(), m.primary, 0.25)), StrokeKind::Inside);
                        s.text(p, btn_rect.center() + vec2(0.0, -0.5 * hb), Align2::CENTER_CENTER, "清空搜索", 11.0, 650, m.primary);
                        if b.clicked() {
                            reset_clicked = true;
                        }
                    } else {
                        let view = ScrollArea::vertical()
                            .id_salt(("lt_grid_scroll", state.cat.clone(), raw_q.clone()))
                            .auto_shrink([false, false])
                            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded)
                            .show(ui, |ui| {
                                let full_w = ui.available_width();
                                let sb_w = 9.0;
                                let card_w = ((full_w - sb_w - 11.0) * 0.5).max(200.0);
                                ui.set_width(full_w);
                                let mut idx = 0usize;
                                while idx < ids.len() {
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 11.0;
                                        for (j, id) in ids.iter().skip(idx).take(2).enumerate() {
                                            let rect = Rect::from_min_size(
                                                ui.cursor().min,
                                                vec2(card_w, 192.0),
                                            );
                                            let (_, _) = ui.allocate_exact_size(
                                                vec2(card_w, 192.0),
                                                Sense::hover(),
                                            );
                                            let choosing = state
                                                .choosing
                                                .as_ref()
                                                .is_some_and(|(cid, _)| cid == *id);
                                            let card_clicked = paint_card(
                                                ui,
                                                &s,
                                                picker_id,
                                                id,
                                                rect,
                                                idx + j,
                                                now,
                                                grid_anim_at,
                                                choosing,
                                            );
                                            match card_clicked {
                                                CardOut::None => {}
                                                CardOut::OpenAdj => open_adj = Some(id),
                                                CardOut::OpenCus => open_cus = true,
                                                CardOut::Pick => picked = Some(id),
                                            }
                                        }
                                    });
                                    ui.add_space(11.0);
                                    idx += 2;
                                }
                                ui.add_space(8.0);
                            });
                        let _ = view;
                    }
                },
            );

            // ---- 底部栏 ----
            gradient_rounded(
                &p,
                foot,
                [0.0, 0.0, 24.0, 24.0],
                mixc(m.foot_bg, m.primary, 0.025),
                mixc(m.foot_bg, m.primary, 0.025),
            );
            p.line_segment(
                [pos2(foot.left(), foot.top()), pos2(foot.right(), foot.top())],
                Stroke::new(1.0, m.line),
            );
            let foot_cy = foot.center().y - 0.5;
            paint_icon(
                &p,
                "info",
                Rect::from_min_size(pos2(foot.left() + 21.0, foot_cy - 6.0), vec2(12.0, 12.0)),
                m.primary,
                2.0,
            );
            let hint = "点击卡片即可插入 · 点「调整」可在插入前追加字段 · 「自定义表格」会先打开字段配置";
            let hint_gal = s.layout(ui, hint, 10.5, 600, m.muted, foot.width() - 180.0, 1.5);
            p.galley(
                pos2(foot.left() + 21.0 + 12.0 + 6.0, foot_cy - hint_gal.size().y * 0.5),
                hint_gal,
                m.muted,
            );
            // 右侧 Esc 关闭
            let esc_gal = s.layout_mono(ui, "Esc", 9.0, 600, m.ink_soft);
            let esc_w = esc_gal.size().x + 12.0;
            let close_gal = s.layout(ui, "关闭弹窗", 10.5, 500, m.muted, 90.0, 1.4);
            let close_x = foot.right() - 21.0 - close_gal.size().x;
            p.galley(
                pos2(close_x, foot_cy - close_gal.size().y * 0.5),
                close_gal,
                m.muted,
            );
            let esc_rect = Rect::from_min_size(
                pos2(close_x - 6.0 - esc_w, foot_cy - 9.5),
                vec2(esc_w, 19.0),
            );
            p.rect_filled(esc_rect, 5.0, m.card);
            p.rect_stroke(
                esc_rect,
                5.0,
                Stroke::new(1.0, m.strong_on_card()),
                StrokeKind::Inside,
            );
            p.line_segment(
                [
                    pos2(esc_rect.left() + 1.0, esc_rect.bottom() - 1.0),
                    pos2(esc_rect.right() - 1.0, esc_rect.bottom() - 1.0),
                ],
                Stroke::new(1.0, m.strong_on_card()),
            );
            p.galley(
                pos2(
                    esc_rect.center().x - esc_gal.size().x * 0.5,
                    esc_rect.center().y - esc_gal.size().y * 0.5,
                ),
                esc_gal,
                m.ink_soft,
            );
        });

    // ---- 交互收尾 ---------------------------------------------------------
    if search_changed {
        state.grid_anim_at = now;
    }
    if clear_clicked {
        state.q.clear();
        state.grid_anim_at = now;
        state.focus_search_pending = false;
        ctx.memory_mut(|m| m.request_focus(picker_id.with("search")));
    }
    if reset_clicked {
        state.q.clear();
        state.cat = "all".into();
        state.grid_anim_at = now;
        ctx.memory_mut(|m| m.request_focus(picker_id.with("search")));
    }
    if let Some(c) = cat_clicked {
        state.cat = c.to_string();
        state.q.clear();
        state.grid_anim_at = now;
        state.focus_search_pending = false;
    }
    if mask_clicked {
        close_clicked = true;
    }
    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        let search_focused = ctx.memory(|m| m.has_focus(picker_id.with("search")));
        if search_focused && !state.q.is_empty() {
            state.q.clear();
            state.grid_anim_at = now;
        } else {
            close_clicked = true;
        }
    }
    if close_clicked {
        state.close();
        return;
    }
    if let Some(id) = open_adj {
        state.adjust = Some(AdjustState {
            id: id.to_string(),
            title: String::new(),
            fields: Vec::new(),
        });
        return;
    }
    if open_cus || picked == Some("cus") {
        let cols = preset_columns("budget");
        state.cus = Some(CusDraft {
            title: "预算管理".into(),
            preset: "budget".into(),
            fields: cols
                .into_iter()
                .map(|c| CusDraftField {
                    key: c.key,
                    label: c.label,
                    ty: c.ty,
                    formula: c.formula,
                })
                .collect(),
            errors: Vec::new(),
        });
        return;
    }
    if let Some(id) = picked {
        if state.choosing.is_none() {
            state.choosing = Some((id.to_string(), now + 0.18));
            ctx.request_repaint_after(std::time::Duration::from_millis(16));
        }
    }
}

enum CardOut {
    None,
    OpenAdj,
    OpenCus,
    Pick,
}

#[allow(clippy::too_many_arguments)]
fn paint_card(
    ui: &mut Ui,
    s: &S,
    picker_id: Id,
    id: &'static str,
    base_rect: Rect,
    idx: usize,
    now: f64,
    grid_anim_at: f64,
    choosing: bool,
) -> CardOut {
    let m = s.m;
    let (tc, tc2) = template_colors(id);
    let hover_id = picker_id.with(("card_hover", id));
    let press_id = picker_id.with(("card_press", id));
    let choose_id = picker_id.with(("card_choose", id));

    // 入场动画：translateY(11px) scale(.972) opacity 0 →
    // duration .46s，delay idx*42ms，cubic-bezier(.22,1,.36,1)。
    let delay = idx as f64 * 0.042;
    let t = (((now - grid_anim_at - delay) / 0.46).clamp(0.0, 1.0)) as f32;
    let ent = ease_out_cubic(t);
    if t < 1.0 {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(16));
    }
    let entry_scale = 0.972 + 0.028 * ent;
    let entry_y = 11.0 * (1.0 - ent);
    let entry_rect = Rect::from_center_size(
        base_rect.center() + vec2(0.0, entry_y),
        vec2(
            base_rect.width() * entry_scale,
            base_rect.height() * entry_scale,
        ),
    );

    let resp = ui.interact(base_rect, picker_id.with(("card", id)), Sense::click());
    let tune_rect_pre = Rect::from_min_size(
        pos2(base_rect.right() - 13.0 - 150.0, base_rect.top() + 158.0),
        vec2(46.0, 22.0),
    );
    let _ = tune_rect_pre;
    let hovered = resp.hovered();
    if hovered {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let hover_t = ui.ctx().animate_bool_with_time(hover_id, hovered, 0.26);
    let press_t = ui
        .ctx()
        .animate_bool_with_time(press_id, resp.is_pointer_button_down_on(), 0.14);
    let choose_t = ui.ctx().animate_bool_with_time(choose_id, choosing, 0.18);

    // 跳过尚未开始入场（opacity 0）的卡片绘制。
    if t <= 0.001 {
        return if resp.clicked() {
            CardOut::Pick
        } else {
            CardOut::None
        };
    }

    let go_text = if id == "cus" {
        "配置并插入"
    } else {
        "插入"
    };
    let go_w = go_text.chars().count() as f32 * 10.0 + 3.0 + 10.0;
    let tune_w = 46.0_f32;
    let acts_w = if id == "cus" {
        go_w
    } else {
        tune_w + 6.0 + go_w
    };
    let footer_top = base_rect.top() + 158.0;
    let tune_rect = Rect::from_min_size(
        pos2(base_rect.right() - 13.0 - acts_w, footer_top),
        vec2(tune_w, 22.0),
    );
    let tune_hovered = id != "cus" && ui.rect_contains_pointer(tune_rect);
    let tune_resp = if id != "cus" {
        let r = ui.interact(tune_rect, picker_id.with(("tune", id)), Sense::click());
        if r.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        Some(r)
    } else {
        None
    };
    let tune_t = if let Some(tr) = &tune_resp {
        ui.ctx()
            .animate_bool_with_time(picker_id.with(("tune_h", id)), tr.hovered(), 0.16)
    } else {
        0.0
    };
    let go_t = ui
        .ctx()
        .animate_bool_with_time(picker_id.with(("go", id)), hovered, 0.22);

    // 绘制变换：悬停上浮 3px；按下 translateY(-1px) scale(.992)；选中 scale(.982)。
    let mut scale = 1.0_f32;
    let mut yoff = -3.0 * hover_t;
    if resp.is_pointer_button_down_on() && !choosing {
        yoff = -1.0;
        scale = 0.992;
    }
    if choose_t > 0.001 {
        yoff *= 1.0 - choose_t;
        scale = scale * (1.0 - choose_t) + 0.982 * choose_t;
    }
    let mut rect = entry_rect.translate(vec2(0.0, yoff));
    if (scale - 1.0).abs() > 0.0001 {
        rect = Rect::from_center_size(rect.center(), rect.size() * scale);
    }
    let _ = press_t;
    let radius = 16.0;
    let p = ui.painter().clone();

    // 悬停时的彩色投影
    if hover_t > 0.001 {
        for (exp, dy, a) in [(7.0, 14.0, 0.10), (13.0, 20.0, 0.07), (21.0, 26.0, 0.04)] {
            p.rect_filled(
                rect.expand(exp).translate(vec2(0.0, dy)),
                radius + exp * 0.5,
                with_alpha(tc, a * hover_t),
            );
        }
    } else if m.dark {
        p.rect_filled(rect.translate(vec2(0.0, 2.0)), radius, rgba(0, 0, 0, 0.18));
    }
    // 选中外圈 3px
    if choose_t > 0.001 {
        p.rect_stroke(
            rect.expand(3.0),
            radius + 3.0,
            Stroke::new(3.0, with_alpha(tc, 0.16 * choose_t)),
            StrokeKind::Inside,
        );
    }
    // 卡片背景 158° 渐变
    gradient_rounded(&p, rect, [radius; 4], mixc(m.card, tc, 0.045), m.card);
    // 右上角径向光晕
    let glow_scale = 1.0 + 0.14 * hover_t;
    radial_glow(
        &p,
        rect,
        pos2(rect.right() - 42.0, rect.top() + 24.0),
        38.0 * glow_scale,
        tc,
        0.50 * (0.5 + 0.4 * hover_t) * (1.0 + 0.14 * hover_t),
    );
    // 顶部 2px 渐变强调线
    let line_rect = Rect::from_min_max(
        pos2(rect.left() + 3.0, rect.top() + 1.0),
        pos2(rect.right() - 3.0, rect.top() + 3.0),
    );
    h_gradient(
        &p,
        line_rect,
        with_alpha(tc, 0.40 + 0.60 * hover_t),
        with_alpha(tc2, 0.62 * (0.40 + 0.60 * hover_t)),
        with_alpha(tc2, 0.0),
        0.62,
    );
    // 边框
    let border = if choosing || choose_t > 0.5 {
        tc
    } else {
        mixc(m.line_on_card(), tc, 0.42 * hover_t)
    };
    p.rect_stroke(rect, radius, Stroke::new(1.0, border), StrokeKind::Inside);

    // ---- 顶部：图标 / 标题 / 加号 ----
    let pad = 13.0;
    let top_y = rect.top() + 12.0;
    let ic_rect = Rect::from_min_size(pos2(rect.left() + pad, top_y), vec2(34.0, 34.0));
    // 图标阴影
    if !m.dark {
        p.rect_filled(
            ic_rect.translate(vec2(0.0, 6.0)).expand(2.0),
            11.0,
            with_alpha(tc, 0.20),
        );
    }
    gradient_rounded(&p, ic_rect, [10.0; 4], tc, tc2);
    paint_icon(&p, id, ic_rect.shrink(8.5), Color32::WHITE, 2.0);

    let meta = template_meta(id);
    let name = meta.as_ref().map(|x| x.name).unwrap_or("活表");
    let sub = if id == "cus" {
        "自定义 · 5 种字段类型".to_string()
    } else {
        format!(
            "{}",
            cat_name(meta.as_ref().map(|x| x.cat).unwrap_or("all"))
        )
    };
    let hd_x = ic_rect.right() + 9.0;
    s.text(
        &p,
        pos2(hd_x, top_y + 1.0),
        Align2::LEFT_TOP,
        name,
        13.5,
        750,
        m.ink,
    );
    s.text(
        &p,
        pos2(hd_x, top_y + 20.5),
        Align2::LEFT_TOP,
        &sub,
        10.0,
        600,
        m.muted,
    );

    // 右上加号按钮
    let plus_rect = Rect::from_min_size(
        pos2(rect.right() - pad + 1.0 - 26.0, top_y + 4.0),
        vec2(26.0, 26.0),
    );
    let plus_bg = if hover_t > 0.001 {
        mixc(mixc(m.card, tc, 0.06), tc, hover_t)
    } else {
        mixc(m.card, tc, 0.06)
    };
    if hover_t > 0.001 {
        p.rect_filled(
            plus_rect.translate(vec2(0.0, 1.0)).expand(1.0),
            9.0,
            with_alpha(tc, 0.20 * hover_t),
        );
    }
    if hover_t > 0.5 {
        gradient_rounded(&p, plus_rect, [8.0; 4], tc, tc2);
    } else {
        p.rect_filled(plus_rect, 8.0, plus_bg);
        p.rect_stroke(
            plus_rect,
            8.0,
            Stroke::new(1.0, mixc(m.line_on_card(), tc, 0.16)),
            StrokeKind::Inside,
        );
    }
    let plus_color = mixc(tc, Color32::WHITE, hover_t);
    let pc = plus_rect.center();
    let plus_scale = 1.0 + 0.04 * hover_t;
    let plus_len = 6.5 * plus_scale;
    let rot = 90.0 * ease_in_out(hover_t);
    for (a, b) in [
        (pos2(pc.x, pc.y - plus_len), pos2(pc.x, pc.y + plus_len)),
        (pos2(pc.x - plus_len, pc.y), pos2(pc.x + plus_len, pc.y)),
    ] {
        p.line_segment(
            [rotate(a, pc, rot), rotate(b, pc, rot)],
            Stroke::new(1.6, plus_color),
        );
    }

    // ---- 描述（最多两行）----
    let desc = meta.as_ref().map(|x| x.desc).unwrap_or("");
    let desc_rect = Rect::from_min_size(
        pos2(rect.left() + pad, rect.top() + 54.0),
        vec2(rect.width() - pad * 2.0, 35.2),
    );
    let desc_gal = s.layout(ui, desc, 11.0, 500, m.ink_soft, desc_rect.width(), 1.6);
    p.with_clip_rect(desc_rect).galley(
        pos2(desc_rect.left(), desc_rect.top()),
        desc_gal,
        m.ink_soft,
    );

    // ---- mini 预览 ----
    let mini = Rect::from_min_size(
        pos2(rect.left() + pad, rect.top() + 97.2),
        vec2(rect.width() - pad * 2.0, 54.0),
    );
    let mini_bg = if m.dark {
        rgba(255, 255, 255, 0.032)
    } else {
        mixc(over(m.pill, m.card), tc, 0.034)
    };
    p.rect_filled(mini, 10.0, mini_bg);
    p.rect_stroke(
        mini,
        10.0,
        Stroke::new(1.0, mixc(m.line_on_card(), tc, 0.11)),
        StrokeKind::Inside,
    );
    let rows = mini_rows(id);
    let sep_c = with_alpha(over(m.line_strong, m.card), 0.62);
    for (i, row) in rows.iter().enumerate() {
        let ry = mini.top() + 4.0 + i as f32 * 23.0;
        let cy = ry + 11.5;
        if i == 0 {
            dashed_h(&p, ry + 23.0, mini.left() + 8.0, mini.right() - 8.0, sep_c);
        }
        let dot_c = hex(row.dot);
        p.circle_filled(pos2(mini.left() + 8.0 + 2.5, cy), 2.5, dot_c);
        let val_x = mini.right() - 8.0;
        let val_gal = s.layout(ui, row.val, 9.5, 650, m.muted, 110.0, 1.3);
        let val_w = val_gal.size().x;
        p.galley(
            pos2(val_x - val_w, cy - val_gal.size().y * 0.5),
            val_gal,
            m.muted,
        );
        let mut name_right = val_x - val_w - 6.0;
        if let Some(bar) = row.bar {
            let bar_rect = Rect::from_min_size(pos2(name_right - 32.0, cy - 1.5), vec2(32.0, 3.0));
            p.rect_filled(bar_rect, 99.0, with_alpha(tc, 0.13));
            let fill = Rect::from_min_size(
                bar_rect.min,
                vec2(bar_rect.width() * bar as f32 / 100.0, 3.0),
            );
            p.rect_filled(fill, 99.0, tc);
            name_right = bar_rect.left() - 6.0;
        }
        let name_x = mini.left() + 8.0 + 5.0 + 6.0;
        let name_gal = s.layout(
            ui,
            row.name,
            10.5,
            600,
            m.ink,
            (name_right - name_x).max(20.0),
            1.3,
        );
        p.with_clip_rect(mini)
            .galley(pos2(name_x, cy - name_gal.size().y * 0.5), name_gal, m.ink);
    }

    // ---- 卡片底部元信息 + 操作 ----
    let ft_cy = footer_top + 11.0;
    let meta_text = if id == "cus" {
        "自由定义字段 · 6 个示例字段".to_string()
    } else {
        format!("示例数据 · {}", count_label(id))
    };
    let meta_x = rect.left() + pad;
    p.circle_filled(pos2(meta_x + 2.0, ft_cy), 2.0, tc);
    let meta_gal = s.layout(ui, &meta_text, 9.5, 650, m.muted, 230.0, 1.4);
    p.galley(
        pos2(meta_x + 7.0, ft_cy - meta_gal.size().y * 0.5),
        meta_gal,
        m.muted,
    );

    // 调整按钮（非自定义卡片；与 base_rect 对齐）
    if let Some(tr) = &tune_resp {
        let t_col = mixc(m.ink_soft, tc, tune_t);
        let t_bg = mixc(mixc(m.card, tc, 0.04), tc, 0.09 * tune_t);
        let t_border = mixc(mixc(m.line_on_card(), tc, 0.15), tc, 0.38);
        let draw_t = tune_rect.translate(vec2(0.0, -1.0 * tune_t));
        p.rect_filled(draw_t, 6.0, t_bg);
        p.rect_stroke(
            draw_t,
            6.0,
            Stroke::new(1.0, mixc(t_border, m.line_on_card(), 1.0 - tune_t)),
            StrokeKind::Inside,
        );
        paint_icon(
            &p,
            "cfg",
            Rect::from_min_size(
                pos2(draw_t.left() + 7.0, draw_t.center().y - 5.0),
                vec2(10.0, 10.0),
            ),
            t_col,
            2.0,
        );
        s.text(
            &p,
            pos2(draw_t.left() + 7.0 + 10.0 + 3.0, draw_t.center().y),
            Align2::LEFT_CENTER,
            "调整",
            9.0,
            750,
            t_col,
        );
        let _ = tr;
    }
    // 插入文字 + 箭头（悬停时从右侧淡入）
    if go_t > 0.001 {
        let go_x = rect.right() - pad - go_w + 4.0 * (1.0 - go_t);
        let gcy = ft_cy;
        s.text(
            &p,
            pos2(go_x, gcy),
            Align2::LEFT_CENTER,
            go_text,
            10.0,
            750,
            with_alpha(tc, go_t),
        );
        let arrow = Rect::from_min_size(pos2(go_x + go_w - 10.0, gcy - 5.0), vec2(10.0, 10.0));
        paint_icon(&p, "arrow", arrow, with_alpha(tc, go_t), 2.0);
    }

    // 交互返回值
    if let Some(tr) = &tune_resp {
        if tr.clicked() {
            return CardOut::OpenAdj;
        }
    }
    if resp.clicked() {
        return if id == "cus" {
            CardOut::OpenCus
        } else {
            CardOut::Pick
        };
    }
    let _ = tune_hovered;
    CardOut::None
}

impl S {
    fn layout_mono(
        &self,
        ui: &Ui,
        text: &str,
        size: f32,
        weight: u16,
        color: Color32,
    ) -> Arc<Galley> {
        let mut job = LayoutJob::default();
        job.append(
            text,
            0.0,
            TextFormat {
                font_id: FontId::new(
                    size,
                    if weight >= 600 {
                        self.bold.clone()
                    } else {
                        FontFamily::Proportional
                    },
                ),
                color,
                ..Default::default()
            },
        );
        ui.fonts_mut(|f| f.layout_job(job))
    }
}


#[cfg(test)]
mod tests {
    use super::*;

    /// 搜索框里的放大镜、占位文字与框线之间必须留出呼吸空间，
    /// 且占位文字在 36px 高的输入框内垂直居中（之前紧贴左边框 / 偏上）。
    #[test]
    fn search_hint_has_breathing_room_inside_box() {
        let ctx = Context::default();
        let theme = Theme::get(ThemeKind::Light);
        let mut state = PickerState::default();
        state.open();
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(1400.0, 900.0));
        let mut shapes = Vec::new();
        for i in 0..6 {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    time: Some(i as f64 * 0.05),
                    ..Default::default()
                },
                |root| {
                    let _ = state.show(root, &theme);
                },
            );
            out.textures_delta.clear();
            shapes = out.shapes;
        }

        let mut hint: Option<(Pos2, egui::Vec2)> = None;
        let mut box_rect: Option<Rect> = None;
        for cs in &shapes {
            match &cs.shape {
                Shape::Text(t) if t.galley.text().contains("搜索模板") => {
                    hint = Some((t.pos, t.galley.size()));
                }
                Shape::Rect(r)
                    if (r.rect.width() - 224.0).abs() < 0.6
                        && (r.rect.height() - 36.0).abs() < 0.6 =>
                {
                    box_rect = Some(r.rect);
                }
                _ => {}
            }
        }
        let (pos, size) = hint.expect("应渲染出搜索占位文字");
        let box_rect = box_rect.expect("应渲染出 224×36 的搜索框");
        let left_gap = pos.x - box_rect.left();
        let right_gap = box_rect.right() - (pos.x + size.x);
        let top_gap = pos.y - box_rect.top();
        let bottom_gap = box_rect.bottom() - (pos.y + size.y);
        assert!(
            left_gap >= 36.0,
            "占位文字距左边框应至少 36px（放大镜 + 间距），实际 {left_gap:.1}px"
        );
        assert!(
            right_gap >= 30.0,
            "占位文字距右边框应至少 30px，实际 {right_gap:.1}px"
        );
        assert!(
            top_gap >= 6.0 && bottom_gap >= 6.0 && (top_gap - bottom_gap).abs() <= 2.5,
            "占位文字应垂直居中且不贴边：上 {top_gap:.1}px / 下 {bottom_gap:.1}px"
        );
    }
}
