//! 文档元数据（YAML Front Matter）卡片：1:1 对齐参考页 `.md-yfm`。
//!
//! 同一套构建器同时服务两处：
//! - 正文里的元数据块（带 编辑 / 复制 / 折叠 / 移除 工具按钮）；
//! - 编辑弹窗右侧的实时预览（紧凑尺寸、无工具按钮）。

use super::*;
use crate::yfm::{YfmState, custom_value};
use std::sync::Arc;

const YFM_A: Color32 = Color32::from_rgb(108, 40, 217);
const YFM_A2: Color32 = Color32::from_rgb(167, 139, 250);

fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let f = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_unmultiplied(
        f(a.r(), b.r()),
        f(a.g(), b.g()),
        f(a.b(), b.b()),
        f(a.a(), b.a()),
    )
}

fn alpha(c: Color32, a: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), (a.clamp(0.0, 1.0) * 255.0) as u8)
}

/// 把矩形四边吸附到物理像素网格：1px 边框若落在半像素上，
/// 四角圆弧会被抗锯齿摊成一层灰边，看起来发虚。
fn snap_rect_to_pixels(rect: Rect, ppp: f32) -> Rect {
    let s = ppp.max(1.0);
    let snap = |v: f32| (v * s).round() / s;
    Rect::from_min_max(
        egui::pos2(snap(rect.left()), snap(rect.top())),
        egui::pos2(snap(rect.right()), snap(rect.bottom())),
    )
}

/// 顺时针圆角矩形轮廓：四个角各取 `seg` 段等分弧，并包含切点，
/// 相邻圆角之间用直线段相连（保证圆角与直边相接处也是真切线）。
fn rounded_outline(rect: Rect, radius: f32, seg: usize) -> Vec<Pos2> {
    let seg = seg.max(2);
    let r = radius.clamp(0.0, rect.width().min(rect.height()) * 0.5);
    let mut pts = Vec::with_capacity(4 * (seg + 1));
    if r <= 0.01 {
        for corner in [
            rect.left_top(),
            rect.right_top(),
            rect.right_bottom(),
            rect.left_bottom(),
        ] {
            for _ in 0..=seg {
                pts.push(corner);
            }
        }
        return pts;
    }
    let corners = [
        (
            egui::pos2(rect.left() + r, rect.top() + r),
            std::f32::consts::PI,
            std::f32::consts::PI * 1.5,
        ),
        (
            egui::pos2(rect.right() - r, rect.top() + r),
            std::f32::consts::PI * 1.5,
            std::f32::consts::TAU,
        ),
        (
            egui::pos2(rect.right() - r, rect.bottom() - r),
            0.0,
            std::f32::consts::FRAC_PI_2,
        ),
        (
            egui::pos2(rect.left() + r, rect.bottom() - r),
            std::f32::consts::FRAC_PI_2,
            std::f32::consts::PI,
        ),
    ];
    for (c, a0, a1) in corners {
        for k in 0..=seg {
            let a = a0 + (a1 - a0) * k as f32 / seg as f32;
            pts.push(egui::pos2(c.x + r * a.cos(), c.y + r * a.sin()));
        }
    }
    pts
}

/// 实心圆角矩形网格：与描边环共用同一轮廓，避免 `rect_filled` 的
/// 向外 feathering 在清晰边框外侧留下一圈半透明灰边。
fn rounded_fill_mesh(rect: Rect, radius: f32, color: Color32, seg: usize) -> egui::Mesh {
    let pts = rounded_outline(rect, radius, seg);
    let mut mesh = egui::Mesh::default();
    mesh.vertices
        .push(egui::epaint::Vertex::untextured(rect.center(), color));
    for &p in &pts {
        mesh.vertices
            .push(egui::epaint::Vertex::untextured(p, color));
    }
    let n = pts.len() as u32;
    for i in 0..n {
        mesh.indices.extend_from_slice(&[0, 1 + i, 1 + (i + 1) % n]);
    }
    mesh
}

/// 顶部两角圆角、底部直角的轮廓（元数据卡片头部底色）。
fn rounded_top_outline(rect: Rect, radius: f32, seg: usize) -> Vec<Pos2> {
    let seg = seg.max(2);
    let r = radius.clamp(0.0, rect.width().min(rect.height()) * 0.5);
    if r <= 0.01 {
        return vec![
            rect.left_top(),
            rect.right_top(),
            rect.right_bottom(),
            rect.left_bottom(),
        ];
    }
    let mut pts = Vec::with_capacity(2 * (seg + 1) + 2);
    for (c, a0, a1) in [
        (
            egui::pos2(rect.left() + r, rect.top() + r),
            std::f32::consts::PI,
            std::f32::consts::PI * 1.5,
        ),
        (
            egui::pos2(rect.right() - r, rect.top() + r),
            std::f32::consts::PI * 1.5,
            std::f32::consts::TAU,
        ),
    ] {
        for k in 0..=seg {
            let a = a0 + (a1 - a0) * k as f32 / seg as f32;
            pts.push(egui::pos2(c.x + r * a.cos(), c.y + r * a.sin()));
        }
    }
    pts.push(rect.right_bottom());
    pts.push(rect.left_bottom());
    pts
}

/// 无羽化的「上圆角下直角」实心填充网格：头部底色也沿同一清晰圆角边界收口。
fn rounded_top_fill_mesh(rect: Rect, radius: f32, color: Color32, seg: usize) -> egui::Mesh {
    let pts = rounded_top_outline(rect, radius, seg);
    let mut mesh = egui::Mesh::default();
    mesh.vertices
        .push(egui::epaint::Vertex::untextured(rect.center(), color));
    for &p in &pts {
        mesh.vertices
            .push(egui::epaint::Vertex::untextured(p, color));
    }
    let n = pts.len() as u32;
    for i in 0..n {
        mesh.indices.extend_from_slice(&[0, 1 + i, 1 + (i + 1) % n]);
    }
    mesh
}

fn gradient_rounded(painter: &egui::Painter, rect: Rect, radius: f32, c0: Color32, c1: Color32) {
    if rect.width() <= 0.0 || rect.height() <= 0.0 {
        return;
    }
    let pts = rounded_outline(rect, radius, 12);
    let w = rect.width().max(1.0);
    let h = rect.height().max(1.0);
    let color_at = |p: Pos2| {
        let u = (p.x - rect.left()) / w;
        let v = (p.y - rect.top()) / h;
        mix(c0, c1, ((u + v) * 0.5).clamp(0.0, 1.0))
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

/// 圆角描边环：用「外轮廓 + 内缩轮廓」之间的实心三角带绘制，
/// 不走 epaint 的 feathering 描边——细边框在圆角处不会糊成一层灰边。
/// `rect` 需已对齐物理像素，`stroke_w` 为内侧线宽。
fn rounded_stroke_mesh(
    rect: Rect,
    radius: f32,
    stroke_w: f32,
    color: Color32,
    seg: usize,
) -> egui::Mesh {
    let outer = rounded_outline(rect, radius, seg);
    let inner_rect = rect.shrink(stroke_w);
    let inner_radius = (radius - stroke_w).max(0.0);
    let inner = rounded_outline(inner_rect, inner_radius, seg);
    let n = outer.len();
    let mut mesh = egui::Mesh::default();
    mesh.vertices.reserve(n * 2);
    mesh.indices.reserve(n * 6);
    for &p in &outer {
        mesh.vertices
            .push(egui::epaint::Vertex::untextured(p, color));
    }
    for &p in &inner {
        mesh.vertices
            .push(egui::epaint::Vertex::untextured(p, color));
    }
    for i in 0..n {
        let j = (i + 1) % n;
        let oi = i as u32;
        let oj = j as u32;
        let ii = (n + i) as u32;
        let ij = (n + j) as u32;
        mesh.indices.extend_from_slice(&[oi, ii, oj, oj, ii, ij]);
    }
    mesh
}

/// 左侧竖条在圆角矩形内的裁切轮廓（顺时针闭合多边形）。
/// 相当于参考网页里 `overflow:hidden` 的圆角裁切：顶层/底层不再顶到卡片
/// 上下直边，而是沿左上/左下圆弧收口，紧贴圆角结束。
fn clipped_left_bar_polygon(rect: Rect, radius: f32, bar_w: f32) -> Vec<Pos2> {
    const SEG: usize = 10;
    let l = rect.left();
    let t = rect.top();
    let b = rect.bottom();
    let r = radius.clamp(0.0, rect.width().min(rect.height()) * 0.5);
    let bw = bar_w.clamp(0.0, rect.width());
    if bw <= 0.0 || rect.width() <= 0.0 || rect.height() <= 0.0 {
        return Vec::new();
    }
    if r <= 0.01 {
        return vec![
            egui::pos2(l, t),
            egui::pos2(l + bw, t),
            egui::pos2(l + bw, b),
            egui::pos2(l, b),
        ];
    }
    let mut pts = Vec::with_capacity(2 * (SEG + 1) + 2);
    // 左上圆弧：从与竖条右边相交的圆弧点，走到左侧切点。
    if bw <= r {
        let a_bottom = ((bw - r) / r).clamp(-1.0, 1.0).acos();
        let a_top = std::f32::consts::TAU - a_bottom;
        let c = egui::pos2(l + r, t + r);
        for k in 0..=SEG {
            let a = a_top + (std::f32::consts::PI - a_top) * k as f32 / SEG as f32;
            pts.push(egui::pos2(c.x + r * a.cos(), c.y + r * a.sin()));
        }
    } else {
        pts.push(egui::pos2(l + bw, t));
        let c = egui::pos2(l + r, t + r);
        for k in 0..=SEG {
            let a =
                std::f32::consts::PI * 1.5 - std::f32::consts::FRAC_PI_2 * k as f32 / SEG as f32;
            pts.push(egui::pos2(c.x + r * a.cos(), c.y + r * a.sin()));
        }
    }
    // 左直边到底部左下圆角的左侧切点。
    pts.push(egui::pos2(l, b - r));
    let c = egui::pos2(l + r, b - r);
    // 左下圆弧：从左侧切点走到与竖条右边相交的圆弧点（k=0 与上一点重合，跳过）。
    if bw <= r {
        let a_bottom = ((bw - r) / r).clamp(-1.0, 1.0).acos();
        for k in 1..=SEG {
            let a =
                std::f32::consts::PI + (a_bottom - std::f32::consts::PI) * k as f32 / SEG as f32;
            pts.push(egui::pos2(c.x + r * a.cos(), c.y + r * a.sin()));
        }
    } else {
        for k in 1..=SEG {
            let a = std::f32::consts::PI - std::f32::consts::FRAC_PI_2 * k as f32 / SEG as f32;
            pts.push(egui::pos2(c.x + r * a.cos(), c.y + r * a.sin()));
        }
        pts.push(egui::pos2(l + bw, b));
    }
    pts
}

/// 引用参考页 `::before` 的左侧 3px 竖条：按卡片内缘圆角裁切，
/// 并从顶部 `c0` 渐隐到底部 `c1`（`linear-gradient(180deg, ...)`）。
pub(super) fn left_bar_mesh(
    card_rect: Rect,
    radius: f32,
    border_w: f32,
    bar_w: f32,
    c0: Color32,
    c1: Color32,
) -> egui::Mesh {
    let inner = card_rect.shrink(border_w);
    let inner_radius = (radius - border_w).max(0.0);
    let pts = clipped_left_bar_polygon(inner, inner_radius, bar_w);
    let mut mesh = egui::Mesh::default();
    if pts.len() < 3 || inner.height() <= 0.0 {
        return mesh;
    }
    let h = inner.height().max(1.0);
    let color_at = |p: Pos2| {
        let v = ((p.y - inner.top()) / h).clamp(0.0, 1.0);
        mix(c0, c1, v)
    };
    // 质心作为三角扇中心；竖条中段的质心一定在轮廓内部。
    let sum = pts.iter().fold(Vec2::ZERO, |a, p| a + p.to_vec2());
    let center = egui::pos2(sum.x / pts.len() as f32, sum.y / pts.len() as f32);
    mesh.vertices
        .push(egui::epaint::Vertex::untextured(center, color_at(center)));
    for &p in &pts {
        mesh.vertices
            .push(egui::epaint::Vertex::untextured(p, color_at(p)));
    }
    let n = pts.len() as u32;
    for i in 0..n {
        mesh.indices.extend_from_slice(&[0, 1 + i, 1 + (i + 1) % n]);
    }
    mesh
}

#[derive(Clone, Copy, Debug)]
pub enum YfmIcon {
    Meta,
    Edit,
    Copy,
    Chev,
    X,
    Cal,
    User,
    Layout,
    Link,
    Tag,
    Folder,
    Alias,
    Sliders,
    Plus,
    Spark,
    Trash,
}

pub fn draw_yfm_icon(painter: &egui::Painter, kind: YfmIcon, rect: Rect, color: Color32) {
    let stroke = egui::Stroke::new((rect.width() * 0.085).clamp(1.1, 2.2), color);
    let c = rect.center();
    let s = rect.width() / 24.0;
    let pt = |x: f32, y: f32| egui::pos2(rect.left() + x * s, rect.top() + y * s);
    let seg = |a: (f32, f32), b: (f32, f32)| {
        painter.line_segment([pt(a.0, a.1), pt(b.0, b.1)], stroke);
    };
    let poly = |pts: &[(f32, f32)]| {
        painter.add(egui::Shape::line(
            pts.iter().map(|(x, y)| pt(*x, *y)).collect(),
            stroke,
        ));
    };
    match kind {
        YfmIcon::Meta => {
            painter.rect_stroke(
                Rect::from_min_max(pt(3.5, 3.0), pt(20.5, 21.0)),
                3.2 * s,
                stroke,
                egui::StrokeKind::Inside,
            );
            seg((3.5, 8.2), (20.5, 8.2));
            seg((6.8, 5.6), (9.2, 5.6));
            seg((12.0, 5.6), (17.2, 5.6));
            seg((7.2, 12.0), (9.8, 12.0));
            seg((12.6, 12.0), (16.8, 12.0));
            seg((7.2, 16.0), (10.6, 16.0));
            seg((14.6, 16.0), (16.8, 16.0));
        }
        YfmIcon::Edit => {
            seg((12.0, 20.0), (21.0, 20.0));
            poly(&[
                (16.5, 3.5),
                (20.0, 7.0),
                (8.0, 18.0),
                (4.0, 19.0),
                (5.0, 15.0),
                (16.5, 3.5),
            ]);
        }
        YfmIcon::Copy => {
            painter.rect_stroke(
                Rect::from_min_max(pt(9.0, 9.0), pt(20.0, 20.0)),
                2.0 * s,
                stroke,
                egui::StrokeKind::Inside,
            );
            poly(&[
                (5.0, 15.0),
                (4.0, 15.0),
                (4.0, 4.0),
                (15.0, 4.0),
                (15.0, 5.0),
            ]);
        }
        YfmIcon::Chev => {
            poly(&[(6.0, 9.0), (12.0, 15.0), (18.0, 9.0)]);
        }
        YfmIcon::X => {
            seg((6.0, 6.0), (18.0, 18.0));
            seg((18.0, 6.0), (6.0, 18.0));
        }
        YfmIcon::Cal => {
            painter.rect_stroke(
                Rect::from_min_max(pt(3.0, 5.0), pt(21.0, 21.0)),
                2.5 * s,
                stroke,
                egui::StrokeKind::Inside,
            );
            seg((8.0, 3.0), (8.0, 7.0));
            seg((16.0, 3.0), (16.0, 7.0));
            seg((3.0, 10.0), (21.0, 10.0));
        }
        YfmIcon::User => {
            painter.circle_stroke(pt(12.0, 8.0), 3.2 * s, stroke);
            let mut pts = Vec::new();
            for i in 0..=12 {
                let t = std::f32::consts::PI * (1.0 - i as f32 / 12.0);
                pts.push((12.0 + 7.0 * t.cos(), 20.0 - 7.0 * t.sin().abs()));
            }
            painter.add(egui::Shape::line(
                pts.into_iter().map(|(x, y)| pt(x, y)).collect(),
                stroke,
            ));
        }
        YfmIcon::Layout => {
            painter.rect_stroke(
                Rect::from_min_max(pt(3.0, 4.0), pt(21.0, 20.0)),
                2.5 * s,
                stroke,
                egui::StrokeKind::Inside,
            );
            seg((3.0, 9.0), (21.0, 9.0));
            seg((9.0, 9.0), (9.0, 20.0));
        }
        YfmIcon::Link => {
            poly(&[
                (10.0, 13.0),
                (12.4, 14.7),
                (15.4, 14.2),
                (17.5, 13.5),
                (20.5, 10.5),
                (20.5, 8.0),
                (18.7, 6.0),
                (13.5, 6.0),
                (12.0, 7.5),
            ]);
            poly(&[
                (14.0, 11.0),
                (11.6, 9.3),
                (8.6, 9.8),
                (6.5, 10.5),
                (3.5, 13.5),
                (3.5, 16.0),
                (5.3, 18.0),
                (10.5, 18.0),
                (12.0, 16.5),
            ]);
        }
        YfmIcon::Tag => {
            poly(&[
                (20.6, 13.4),
                (12.0, 22.0),
                (3.0, 13.0),
                (3.0, 4.0),
                (12.0, 4.0),
                (20.6, 12.6),
                (20.6, 13.4),
            ]);
            painter.circle_filled(pt(7.5, 8.5), 1.2 * s, color);
        }
        YfmIcon::Folder => {
            poly(&[
                (3.0, 7.0),
                (5.0, 5.0),
                (9.0, 5.0),
                (11.0, 7.5),
                (19.0, 7.5),
                (21.0, 9.5),
                (21.0, 18.0),
                (19.0, 20.0),
                (5.0, 20.0),
                (3.0, 18.0),
                (3.0, 7.0),
            ]);
        }
        YfmIcon::Alias => {
            seg((7.0, 17.0), (17.0, 7.0));
            poly(&[(9.0, 7.0), (17.0, 7.0), (17.0, 15.0)]);
        }
        YfmIcon::Sliders => {
            seg((4.0, 7.0), (13.0, 7.0));
            seg((17.0, 7.0), (20.0, 7.0));
            seg((4.0, 17.0), (7.0, 17.0));
            seg((11.0, 17.0), (20.0, 17.0));
            painter.circle_stroke(pt(15.0, 7.0), 2.0 * s, stroke);
            painter.circle_stroke(pt(9.0, 17.0), 2.0 * s, stroke);
        }
        YfmIcon::Plus => {
            seg((12.0, 5.0), (12.0, 19.0));
            seg((5.0, 12.0), (19.0, 12.0));
        }
        YfmIcon::Spark => {
            poly(&[
                (10.8, 3.4),
                (12.5, 8.4),
                (17.5, 10.1),
                (12.5, 11.8),
                (10.8, 16.8),
                (9.1, 11.8),
                (4.1, 10.1),
                (9.1, 8.4),
                (10.8, 3.4),
            ]);
            poly(&[
                (18.3, 14.7),
                (19.0, 17.0),
                (21.3, 17.7),
                (19.0, 18.4),
                (18.3, 20.7),
                (17.6, 18.4),
                (15.3, 17.7),
                (17.6, 17.0),
                (18.3, 14.7),
            ]);
        }
        YfmIcon::Trash => {
            seg((4.0, 7.0), (20.0, 7.0));
            poly(&[(9.0, 7.0), (9.0, 4.0), (15.0, 4.0), (15.0, 7.0)]);
            poly(&[(6.0, 7.0), (7.0, 20.0), (17.0, 20.0), (18.0, 7.0)]);
        }
    }
    let _ = c;
}

fn font(size: f32, bold: bool) -> FontId {
    if bold {
        FontId::new(size, egui::FontFamily::Name("markd-bold".into()))
    } else {
        FontId::proportional(size)
    }
}

fn mono(size: f32) -> FontId {
    FontId::new(size, egui::FontFamily::Monospace)
}

fn layout(
    painter: &egui::Painter,
    text: &str,
    f: FontId,
    color: Color32,
    max_w: f32,
    line_height: f32,
) -> Arc<egui::Galley> {
    let mut job = LayoutJob::default();
    job.wrap.max_width = max_w;
    // egui 的 `TextFormat.line_height` 单位是点而不是 CSS 倍率；直接传 1.38
    // 会把每行压成约 1.4pt，多行标题 / 摘要的行位置几乎重合、糊成一团。
    let font_size = f.size;
    let line_height_pt = (font_size * line_height).max(font_size);
    job.append(
        text,
        0.0,
        egui::text::TextFormat {
            font_id: f,
            color,
            line_height: Some(line_height_pt),
            ..Default::default()
        },
    );
    painter.layout_job(job)
}

#[derive(Clone)]
#[allow(dead_code)]
enum BodyOp {
    Text {
        pos: Pos2,
        galley: Arc<egui::Galley>,
    },
    ClipText {
        pos: Pos2,
        galley: Arc<egui::Galley>,
        clip: Rect,
    },
    Rect {
        rect: Rect,
        radius: f32,
        fill: Option<Color32>,
        stroke: Option<Color32>,
    },
    Gradient {
        rect: Rect,
        radius: f32,
        c0: Color32,
        c1: Color32,
    },
    Icon {
        kind: YfmIcon,
        rect: Rect,
        color: Color32,
    },
    Line {
        a: Pos2,
        b: Pos2,
        color: Color32,
        width: f32,
    },
    Circle {
        center: Pos2,
        radius: f32,
        fill: Color32,
    },
    DashedLine {
        a: Pos2,
        b: Pos2,
        color: Color32,
    },
}

struct BodyModel {
    ops: Vec<BodyOp>,
    size: Vec2,
}

impl BodyModel {
    fn new() -> Self {
        Self {
            ops: Vec::new(),
            size: Vec2::ZERO,
        }
    }
    fn text(&mut self, pos: Pos2, galley: Arc<egui::Galley>) {
        self.ops.push(BodyOp::Text { pos, galley });
    }
    fn rect(&mut self, rect: Rect, radius: f32, fill: Option<Color32>, stroke: Option<Color32>) {
        self.ops.push(BodyOp::Rect {
            rect,
            radius,
            fill,
            stroke,
        });
    }
    fn icon(&mut self, kind: YfmIcon, rect: Rect, color: Color32) {
        self.ops.push(BodyOp::Icon { kind, rect, color });
    }
    fn paint(&self, painter: &egui::Painter, origin: Pos2) {
        for op in &self.ops {
            match op {
                BodyOp::Text { pos, galley } => {
                    painter.galley(*pos + origin.to_vec2(), galley.clone(), Color32::WHITE);
                }
                BodyOp::ClipText { pos, galley, clip } => {
                    let p = painter.with_clip_rect(clip.translate(origin.to_vec2()));
                    p.galley(*pos + origin.to_vec2(), galley.clone(), Color32::WHITE);
                }
                BodyOp::Rect {
                    rect,
                    radius,
                    fill,
                    stroke,
                } => {
                    let r = rect.translate(origin.to_vec2());
                    if let Some(fill) = fill {
                        painter.rect_filled(r, *radius, *fill);
                    }
                    if let Some(stroke) = stroke {
                        painter.rect_stroke(
                            r,
                            *radius,
                            egui::Stroke::new(1.0, *stroke),
                            egui::StrokeKind::Inside,
                        );
                    }
                }
                BodyOp::Gradient {
                    rect,
                    radius,
                    c0,
                    c1,
                } => {
                    gradient_rounded(painter, rect.translate(origin.to_vec2()), *radius, *c0, *c1);
                }
                BodyOp::Icon { kind, rect, color } => {
                    draw_yfm_icon(painter, *kind, rect.translate(origin.to_vec2()), *color);
                }
                BodyOp::Line { a, b, color, width } => {
                    painter.line_segment(
                        [*a + origin.to_vec2(), *b + origin.to_vec2()],
                        egui::Stroke::new(*width, *color),
                    );
                }
                BodyOp::Circle {
                    center,
                    radius,
                    fill,
                } => {
                    painter.circle_filled(*center + origin.to_vec2(), *radius, *fill);
                }
                BodyOp::DashedLine { a, b, color } => {
                    let a = *a + origin.to_vec2();
                    let b = *b + origin.to_vec2();
                    let mut x = a.x;
                    while x < b.x {
                        let x2 = (x + 3.0).min(b.x);
                        painter.line_segment(
                            [egui::pos2(x, a.y), egui::pos2(x2, b.y)],
                            egui::Stroke::new(1.0, *color),
                        );
                        x += 6.0;
                    }
                }
            }
        }
    }
}

struct Pal {
    a: Color32,
    a2: Color32,
    ink: Color32,
    paper: Color32,
    ink_main: Color32,
    ink_soft: Color32,
    muted: Color32,
    line: Color32,
    dark: bool,
}

impl Pal {
    fn new(theme: &Theme) -> Self {
        let dark = theme.kind.is_dark();
        let a = if dark {
            Color32::from_rgb(139, 92, 246)
        } else {
            YFM_A
        };
        let a2 = if dark {
            Color32::from_rgb(196, 181, 253)
        } else {
            YFM_A2
        };
        let ink = if dark {
            Color32::from_rgb(216, 180, 254)
        } else {
            Color32::from_rgb(109, 40, 217)
        };
        let paper = theme.bg;
        Self {
            a,
            a2,
            ink,
            paper,
            ink_main: theme.text,
            ink_soft: mix(theme.text, theme.dim, 0.25),
            muted: theme.dim,
            line: theme.border,
            dark,
        }
    }
    fn border(&self) -> Color32 {
        mix(self.line, self.a, 0.16)
    }
    fn header_line(&self) -> Color32 {
        mix(self.line, self.a, 0.11)
    }
    fn card_bg(&self) -> Color32 {
        mix(self.paper, self.a, 0.035)
    }
}

fn build_body(
    ui: &egui::Ui,
    _theme: &Theme,
    pal: &Pal,
    st: &YfmState,
    w: f32,
    compact: bool,
) -> BodyModel {
    let painter = ui.painter().clone();
    let mut m = BodyModel::new();
    let inner_w = w.max(80.0);
    let mut y = 0.0f32;

    // 标题 + 发布状态
    let status_text = if st.is_draft() { "草稿" } else { "已发布" };
    let status_font = font(if compact { 8.5 } else { 9.0 }, true);
    let sg = painter.layout_no_wrap(status_text.to_string(), status_font, pal.ink);
    let pill_h = 21.0;
    let pill_w = sg.size().x + 12.0 + 11.0;
    let pill_x = inner_w - pill_w;
    let title_font = font(if compact { 14.5 } else { 18.0 }, true);
    let title = layout(
        &painter,
        st.display_title(),
        title_font,
        pal.ink_main,
        (inner_w - pill_w - 9.0).max(40.0),
        1.38,
    );
    let row_h = title.size().y.max(pill_h + 3.0);
    m.text(egui::pos2(0.0, 0.0), title);
    let pill_rect = Rect::from_min_size(egui::pos2(pill_x, 3.0), egui::vec2(pill_w, pill_h));
    let (pill_fill, pill_border, pill_fg) = if st.is_draft() {
        if pal.dark {
            (
                Color32::from_rgba_unmultiplied(255, 255, 255, 18),
                Color32::from_rgba_unmultiplied(255, 255, 255, 31),
                Color32::from_rgb(185, 192, 216),
            )
        } else {
            (
                Color32::from_rgba_unmultiplied(126, 114, 160, 28),
                Color32::from_rgba_unmultiplied(126, 114, 160, 51),
                Color32::from_rgb(111, 103, 138),
            )
        }
    } else if pal.dark {
        (
            Color32::from_rgba_unmultiplied(139, 92, 246, 43),
            Color32::from_rgba_unmultiplied(167, 139, 250, 64),
            Color32::from_rgb(216, 180, 254),
        )
    } else {
        (
            Color32::from_rgba_unmultiplied(124, 58, 237, 26),
            Color32::from_rgba_unmultiplied(124, 58, 237, 46),
            Color32::from_rgb(91, 33, 182),
        )
    };
    m.rect(pill_rect, 99.0, Some(pill_fill), Some(pill_border));
    m.ops.push(BodyOp::Circle {
        center: egui::pos2(pill_rect.left() + 10.5, pill_rect.center().y),
        radius: 2.5,
        fill: pill_fg,
    });
    let status_text_pos = egui::pos2(
        pill_rect.left() + 16.0,
        pill_rect.center().y - sg.size().y * 0.5,
    );
    m.text(status_text_pos, sg);
    y += row_h;

    // 摘要
    if !st.description.trim().is_empty() {
        y += 5.0;
        let desc = layout(
            &painter,
            st.description.trim(),
            FontId::proportional(if compact { 10.5 } else { 12.0 }),
            pal.ink_soft,
            inner_w,
            1.72,
        );
        let h = desc.size().y;
        m.text(egui::pos2(0.0, y), desc);
        y += h;
    }

    // 元信息：日期 / 作者 / 布局 / 永久链接
    let mut meta: Vec<(YfmIcon, String, bool)> = Vec::new();
    if !st.date.is_empty() {
        meta.push((YfmIcon::Cal, st.date.clone(), false));
    }
    if !st.author.is_empty() {
        meta.push((YfmIcon::User, st.author.clone(), false));
    }
    if !st.layout.is_empty() {
        meta.push((YfmIcon::Layout, st.layout.clone(), false));
    }
    if !st.permalink.is_empty() {
        meta.push((YfmIcon::Link, st.permalink.clone(), true));
    }
    if !meta.is_empty() {
        let base_y = y + if compact { 8.0 } else { 10.0 };
        let mut cy = base_y;
        let mut cx = 0.0f32;
        let icon = if compact { 9.5 } else { 11.0 };
        let text_size = if compact { 9.0 } else { 10.5 };
        let code_size = if compact { 8.5 } else { 9.5 };
        let row_gap = if compact { 10.0 } else { 14.0 };
        let f = FontId::proportional(text_size);
        let mf = mono(code_size);
        for (ic, txt, is_code) in meta {
            let g = if is_code {
                painter.layout_no_wrap(txt, mf.clone(), pal.ink_soft)
            } else {
                painter.layout_no_wrap(txt, f.clone(), pal.ink_soft)
            };
            let code_pad = if is_code { 10.0 } else { 0.0 };
            let item_w = icon + 4.0 + g.size().x + code_pad;
            if cx > 0.0 && cx + item_w > inner_w {
                cx = 0.0;
                cy += icon + 6.0;
            }
            let icon_color = mix(pal.muted, pal.ink, 0.68);
            m.icon(
                ic,
                Rect::from_min_size(
                    egui::pos2(cx, cy + (text_size - icon) * 0.5),
                    egui::vec2(icon, icon),
                ),
                icon_color,
            );
            let text_x = cx + icon + 4.0;
            if is_code {
                let cr = Rect::from_min_size(
                    egui::pos2(text_x - 5.0, cy - 1.0),
                    egui::vec2(g.size().x + 10.0, g.size().y + 2.0),
                );
                m.rect(cr, 5.0, Some(mix(pal.paper, pal.ink, 0.06)), None);
            }
            m.text(egui::pos2(text_x, cy + (text_size - g.size().y) * 0.5), g);
            cx += item_w + row_gap;
        }
        y = cy + icon;
    }

    // 标签 / 分类 / 别名 / 扩展 行
    let mut rows: Vec<(YfmIcon, &str, Vec<(String, u8)>)> = Vec::new();
    if !st.tags.is_empty() {
        rows.push((
            YfmIcon::Tag,
            "标签",
            st.tags.iter().map(|t| (t.clone(), 0u8)).collect(),
        ));
    }
    if !st.categories.is_empty() {
        rows.push((
            YfmIcon::Folder,
            "分类",
            st.categories.iter().map(|t| (t.clone(), 1u8)).collect(),
        ));
    }
    if !st.aliases.is_empty() {
        rows.push((
            YfmIcon::Alias,
            "别名",
            st.aliases.iter().map(|t| (t.clone(), 2u8)).collect(),
        ));
    }
    let custom: Vec<_> = st
        .custom
        .iter()
        .filter(|p| !p.key.trim().is_empty() || !p.value.trim().is_empty())
        .collect();
    if !custom.is_empty() {
        rows.push((
            YfmIcon::Sliders,
            "扩展",
            custom
                .iter()
                .map(|p| {
                    let k = if p.key.trim().is_empty() {
                        "key".to_string()
                    } else {
                        p.key.trim().to_string()
                    };
                    (format!("{}: {}", k, custom_value(&p.value)), 3u8)
                })
                .collect(),
        ));
    }
    if !rows.is_empty() {
        y += if compact { 8.0 } else { 10.0 };
        let top_line = y;
        m.ops.push(BodyOp::DashedLine {
            a: egui::pos2(0.0, y),
            b: egui::pos2(inner_w, y),
            color: mix(pal.line, pal.ink, 0.14),
        });
        y += if compact { 8.0 } else { 9.0 };
        let lab_w = if compact { 40.0 } else { 48.0 };
        let chip_h = if compact { 19.0 } else { 21.0 };
        let chip_size = if compact { 8.5 } else { 10.0 };
        let gap_y = if compact { 5.0 } else { 7.0 };
        let first_row_y = y;
        for (ri, (ic, label, chips)) in rows.iter().enumerate() {
            if ri > 0 {
                y += gap_y;
            }
            let row_top = y;
            let lab_color = pal.muted;
            let icon_color = mix(pal.muted, pal.ink, 0.55);
            let icon_sz = if compact { 8.5 } else { 10.0 };
            m.icon(
                *ic,
                Rect::from_min_size(egui::pos2(0.0, row_top + 3.0), egui::vec2(icon_sz, icon_sz)),
                icon_color,
            );
            let lg = painter.layout_no_wrap(
                label.to_string(),
                font(if compact { 8.0 } else { 9.0 }, true),
                lab_color,
            );
            m.text(egui::pos2(icon_sz + 4.0, row_top + 2.5), lg);
            let chips_x = lab_w + if compact { 6.0 } else { 8.0 };
            let chips_w = inner_w - chips_x;
            let mut cx = 0.0f32;
            let gap = 4.0f32;
            let mut chip_y = row_top;
            for (txt, kind) in chips {
                let chip_font = match kind {
                    3 => mono(if compact { 8.0 } else { 9.5 }),
                    _ => font(chip_size, *kind == 1),
                };
                let display = match kind {
                    0 => format!("# {}", txt),
                    2 => format!("↗ {}", txt),
                    _ => txt.clone(),
                };
                let color = match kind {
                    0 | 1 => mix(pal.ink_main, pal.ink, 0.62),
                    2 => pal.ink_soft,
                    _ => pal.ink_soft,
                };
                let cg = painter.layout_no_wrap(display, chip_font, color);
                let mut cw = cg.size().x + 14.0;
                if cw > chips_w.max(60.0) {
                    cw = chips_w.max(60.0);
                }
                if cx > 0.0 && cx + cw > chips_w + 0.5 {
                    cx = 0.0;
                    chip_y += chip_h + 4.0;
                }
                let cr =
                    Rect::from_min_size(egui::pos2(chips_x + cx, chip_y), egui::vec2(cw, chip_h));
                match kind {
                    0 => {
                        m.rect(
                            cr,
                            if compact { 5.5 } else { 6.0 },
                            Some(mix(pal.paper, pal.ink, 0.08)),
                            Some(mix(pal.paper, pal.ink, 0.11)),
                        );
                        m.text(
                            egui::pos2(cr.left() + 7.0, cr.center().y - cg.size().y * 0.5),
                            cg,
                        );
                    }
                    1 => {
                        m.rect(
                            cr,
                            if compact { 5.5 } else { 6.0 },
                            Some(mix(pal.paper, pal.ink, 0.11)),
                            Some(mix(pal.paper, pal.ink, 0.16)),
                        );
                        m.text(
                            egui::pos2(cr.left() + 7.0, cr.center().y - cg.size().y * 0.5),
                            cg,
                        );
                    }
                    2 => {
                        m.rect(
                            cr,
                            if compact { 5.5 } else { 6.0 },
                            Some(Color32::TRANSPARENT),
                            Some(mix(pal.line, pal.ink, 0.24)),
                        );
                        m.text(
                            egui::pos2(cr.left() + 7.0, cr.center().y - cg.size().y * 0.5),
                            cg,
                        );
                    }
                    _ => {
                        m.rect(
                            cr,
                            if compact { 5.5 } else { 6.0 },
                            Some(mix(pal.paper, pal.muted, 0.06)),
                            Some(pal.line),
                        );
                        let clip = cr.shrink2(egui::vec2(6.0, 0.0));
                        m.ops.push(BodyOp::ClipText {
                            pos: egui::pos2(cr.left() + 7.0, cr.center().y - cg.size().y * 0.5),
                            galley: cg,
                            clip,
                        });
                    }
                }
                cx += cw + gap;
            }
            let flow_h = chip_y - row_top + chip_h;
            y = row_top + flow_h;
        }
        y = first_row_y + (y - first_row_y);
        let _ = top_line;
    }

    m.size = Vec2::new(inner_w, y);
    m
}

/// 卡片的交互结果。
#[derive(Clone, Copy)]
pub struct YfmCardOut {
    pub rect: Rect,
    pub response_clicked: bool,
    pub edit: bool,
    pub copy: bool,
    pub toggle: bool,
    pub remove: bool,
}

impl Default for YfmCardOut {
    fn default() -> Self {
        Self {
            rect: Rect::NOTHING,
            response_clicked: false,
            edit: false,
            copy: false,
            toggle: false,
            remove: false,
        }
    }
}

/// 元数据卡片右上角四个工具按钮的统一尺寸：四个等大盒子，图标统一 12×12 居中。
pub const YFM_TOOL_BTN: f32 = 26.0;
pub const YFM_TOOL_GAP: f32 = 4.0;
const YFM_TOOL_ICON: f32 = 12.0;
/// 工具区右侧起始留白（按钮组离卡片右边缘的距离）。
pub const YFM_TOOL_RIGHT_PAD: f32 = 12.0;

fn header_tools(
    ui: &mut egui::Ui,
    card_w: f32,
    header_rect: Rect,
    pal: &Pal,
    collapsed: bool,
    out: &mut YfmCardOut,
) {
    let mut x = header_rect.right() - YFM_TOOL_RIGHT_PAD;
    let cy = header_rect.center().y;
    let mut button = |ui: &mut egui::Ui,
                      id: &str,
                      kind: YfmIcon,
                      tooltip: &str,
                      danger: bool,
                      rotate: Option<f32>,
                      _out: &mut YfmCardOut,
                      flag: &mut bool| {
        let rect = Rect::from_min_size(
            egui::pos2(x - YFM_TOOL_BTN, cy - YFM_TOOL_BTN * 0.5),
            Vec2::splat(YFM_TOOL_BTN),
        );
        x -= YFM_TOOL_BTN + YFM_TOOL_GAP;
        let resp = ui.interact(rect, ui.scope_id().with(("yfm_btn", id)), Sense::click());
        let hovered = resp.hovered();
        // 四个按钮各自一个等大的圆角盒子：静止态淡底细描边，悬停加强；
        // 删除按钮悬停时才用危险红，平时与其它三个保持一致。
        let (bg, bd) = if hovered {
            if danger {
                (
                    Color32::from_rgba_unmultiplied(244, 63, 94, 22),
                    Color32::from_rgba_unmultiplied(244, 63, 94, 46),
                )
            } else {
                (alpha(pal.ink, 0.09), alpha(pal.ink, 0.17))
            }
        } else {
            (alpha(pal.ink, 0.035), alpha(pal.ink, 0.09))
        };
        ui.painter().rect_filled(rect, 7.0, bg);
        ui.painter().rect_stroke(
            rect,
            7.0,
            egui::Stroke::new(1.0, bd),
            egui::StrokeKind::Inside,
        );
        if hovered {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if resp.clicked() {
            *flag = true;
        }
        let fg = if hovered {
            if danger {
                Color32::from_rgb(225, 29, 72)
            } else {
                pal.ink
            }
        } else {
            pal.ink_soft
        };
        let icon_rect = Rect::from_center_size(rect.center(), Vec2::splat(YFM_TOOL_ICON));
        if let Some(angle) = rotate {
            // 折叠箭头旋转过渡：-90° 表示已折叠；外接尺寸与其它 12px 图标对齐。
            let c = icon_rect.center();
            let s = 4.2f32;
            let pts = [(-s, -s * 0.45), (0.0, s * 0.55), (s, -s * 0.45)];
            let cos = angle.cos();
            let sin = angle.sin();
            let rot = |(px, py): (f32, f32)| {
                egui::pos2(c.x + px * cos - py * sin, c.y + px * sin + py * cos)
            };
            ui.painter().add(egui::Shape::line(
                pts.iter().map(|p| rot(*p)).collect(),
                egui::Stroke::new(1.5, fg),
            ));
        } else {
            draw_yfm_icon(ui.painter(), kind, icon_rect, fg);
        }
        let _ = tooltip;
    };

    let mut remove = false;
    let mut toggle = false;
    let mut copy = false;
    let mut edit = false;
    button(
        ui,
        "remove",
        YfmIcon::X,
        "移除元数据",
        true,
        None,
        out,
        &mut remove,
    );
    let anim =
        ui.ctx()
            .animate_bool_with_time(ui.scope_id().with("yfm_chev_anim"), !collapsed, 0.22);
    let angle = if anim >= 0.999 {
        0.0
    } else {
        -std::f32::consts::FRAC_PI_2 * (1.0 - anim)
    };
    button(
        ui,
        "collapse",
        YfmIcon::Chev,
        if collapsed {
            "展开元数据"
        } else {
            "折叠元数据"
        },
        false,
        Some(angle),
        out,
        &mut toggle,
    );
    button(
        ui,
        "copy",
        YfmIcon::Copy,
        "复制 YAML",
        false,
        None,
        out,
        &mut copy,
    );
    // 编辑：只保留铅笔图标，不再带「编辑」文字，和其余三个盒子等宽等高。
    button(
        ui,
        "edit",
        YfmIcon::Edit,
        "编辑元数据",
        false,
        None,
        out,
        &mut edit,
    );
    out.edit |= edit;
    out.copy |= copy;
    out.toggle |= toggle;
    out.remove |= remove;
    let _ = card_w;
}

/// 绘制卡片本体。`compact=true` 是弹窗里的预览卡（无工具按钮），
/// `compact=false` 是正文卡片。`collapsed` 只对正文卡片有效。
pub fn yfm_card_ui(
    ui: &mut egui::Ui,
    theme: &Theme,
    st: &YfmState,
    id_salt: egui::Id,
    compact: bool,
    collapsed: bool,
    interactive: bool,
) -> YfmCardOut {
    let st = st.clone().normalize();
    let pal = Pal::new(theme);
    let card_w = ui.available_width();
    let radius = if compact { 13.0 } else { 16.0 };
    let head_h = if compact { 38.0 } else { 46.0 };
    let pad_l = if compact { 12.0 } else { 16.0 };
    let pad_r = if compact { 11.0 } else { 15.0 };
    let pad_t = if compact { 10.0 } else { 13.0 };
    let pad_b = if compact { 11.0 } else { 14.0 };
    let inner_w = (card_w - pad_l - pad_r).max(40.0);
    let mut out = YfmCardOut::default();

    ui.scope(|ui| {
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        ui.set_width(card_w);
        let bg_slot = ui.painter().add(egui::Shape::Noop);
        let ppp = ui.ctx().pixels_per_point().max(1.0);
        let inner = ui.vertical(|ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            ui.set_width(card_w);
            let (head_rect, head_resp) =
                ui.allocate_exact_size(egui::vec2(card_w, head_h), Sense::hover());
            let p = ui.painter();
            let header_fill = mix(pal.card_bg(), pal.a, 0.025);
            let head_vis = snap_rect_to_pixels(head_rect, ppp);
            let head_bg = if collapsed {
                rounded_fill_mesh(head_vis, radius, header_fill, 20)
            } else {
                rounded_top_fill_mesh(head_vis, radius, header_fill, 20)
            };
            p.add(egui::Shape::mesh(head_bg));
            if !collapsed {
                p.line_segment(
                    [
                        egui::pos2(head_rect.left(), head_rect.bottom() - 0.5),
                        egui::pos2(head_rect.right(), head_rect.bottom() - 0.5),
                    ],
                    egui::Stroke::new(1.0, pal.header_line()),
                );
            }
            let ic_size = if compact { 23.0 } else { 28.0 };
            let ic_rect = Rect::from_min_size(
                egui::pos2(
                    head_rect.left() + if compact { 12.0 } else { 15.0 },
                    head_rect.center().y - ic_size * 0.5,
                ),
                egui::vec2(ic_size, ic_size),
            );
            gradient_rounded(p, ic_rect, if compact { 7.0 } else { 9.0 }, YFM_A, YFM_A2);
            let icon_rect = Rect::from_center_size(
                ic_rect.center(),
                egui::vec2(
                    if compact { 12.5 } else { 15.0 },
                    if compact { 12.5 } else { 15.0 },
                ),
            );
            draw_yfm_icon(p, YfmIcon::Meta, icon_rect, Color32::WHITE);

            let title_size = if compact { 11.0 } else { 12.5 };
            let tg = p.layout_no_wrap(
                "文档元数据".to_string(),
                font(title_size, true),
                pal.ink_main,
            );
            let title_x = ic_rect.right() + if compact { 7.0 } else { 9.0 };
            let title_y = head_rect.center().y - tg.size().y * 0.5;
            p.galley(egui::pos2(title_x, title_y), tg.clone(), pal.ink_main);
            if interactive && !compact {
                header_tools(ui, card_w, head_rect, &pal, collapsed, &mut out);
            }
            let clicked = if interactive && !compact {
                false
            } else {
                head_resp.clicked()
            };
            out.response_clicked |= clicked;

            if !collapsed {
                let model = build_body(ui, theme, &pal, &st, inner_w, compact);
                let body_h = model.size.y + pad_t + pad_b;
                let (body_rect, _) =
                    ui.allocate_exact_size(egui::vec2(card_w, body_h), Sense::hover());
                model.paint(
                    ui.painter(),
                    egui::pos2(body_rect.left() + pad_l, body_rect.top() + pad_t),
                );
            }
        });
        let rect = inner.response.rect;
        out.rect = rect;
        // 先把卡片矩形吸附到物理像素网格：1px 边框/圆角落在整像素上才清晰。
        let card_rect = snap_rect_to_pixels(rect, ppp);
        // 1pt 线宽按物理像素取整，避免半像素描边发虚。
        let stroke_w = (ppp.round().max(1.0)) / ppp;
        let bg = rounded_fill_mesh(card_rect, radius, pal.card_bg(), 20);
        ui.painter().set(bg_slot, egui::Shape::mesh(bg));
        // 左侧 3px 紫色渐变竖条：按圆角内缘裁切（对齐参考页 `overflow:hidden`），
        // 上下端沿左上/左下圆弧收口，不再从圆角外“露头”。
        let bar = left_bar_mesh(card_rect, radius, stroke_w, 3.0, pal.a, pal.a2);
        if !bar.indices.is_empty() {
            // 竖条画在内容之后、边框之前：盖住头部浅底色，又不压住外框。
            ui.painter().add(egui::Shape::mesh(bar));
        }
        // 边框最后画，并改用实心三角带而非 feathering 描边：
        // 直线与四角圆弧同宽、同色、同心，圆角曲线更利落。
        let border_slot = ui.painter().add(egui::Shape::Noop);
        let border = rounded_stroke_mesh(card_rect, radius, stroke_w, pal.border(), 20);
        ui.painter().set(border_slot, egui::Shape::mesh(border));
        let _ = id_salt;
    });
    out
}

/// 弹窗右侧的紧凑预览卡：无工具按钮、宽度跟随父容器。
pub fn yfm_preview_card(ui: &mut egui::Ui, theme: &Theme, st: &YfmState) {
    let _ = yfm_card_ui(
        ui,
        theme,
        st,
        ui.scope_id().with("yfm_preview"),
        true,
        false,
        false,
    );
}

/// 正文中的元数据块：解析 YAML 后画卡片，按钮通过 `Action` 回传给 app。
pub fn yfm_panel(
    ui: &mut egui::Ui,
    theme: &Theme,
    env: &mut RenderEnv<'_>,
    idx: usize,
    yaml: &str,
) -> egui::Response {
    let st = crate::yfm::parse_yaml(yaml);
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    yaml.hash(&mut h);
    let collapsed_id = ui.scope_id().with(("yfm_collapsed", idx, h.finish()));
    let collapsed = ui
        .ctx()
        .data(|d| d.get_temp::<bool>(collapsed_id).unwrap_or(false));
    let out = yfm_card_ui(ui, theme, &st, collapsed_id, false, collapsed, true);
    if out.edit {
        env.actions.push(Action::OpenYfmModal);
    }
    if out.copy {
        env.ctx.copy_text(st.to_yaml());
        env.actions.push(Action::Notify("已复制元数据".to_string()));
    }
    if out.toggle {
        ui.ctx()
            .data_mut(|d| d.insert_temp(collapsed_id, !collapsed));
        ui.ctx().request_repaint();
    }
    if out.remove {
        env.actions.push(Action::RemoveFrontMatter(idx));
    }
    ui.interact(
        out.rect,
        ui.scope_id().with(("yfm_panel", idx)),
        Sense::hover(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_card_rect() -> Rect {
        snap_rect_to_pixels(
            Rect::from_min_max(egui::pos2(10.3, 20.7), egui::pos2(410.2, 90.4)),
            2.0,
        )
    }

    /// 预览卡 / 正文卡里的标题与摘要都按倍率传行高（1.38 / 1.72），
    /// 换行后各行必须按「字号 × 倍率」的点数排开，不能重叠在一起。
    #[test]
    fn wrapped_title_rows_use_line_height_multiplier_as_points() {
        egui::__run_test_ui(|ui| {
            let title = "Postgres.app 在 macOS 上的下载、安装与配置完整指南 5";
            let font_size = 14.5;
            let g = layout(
                ui.painter(),
                title,
                FontId::proportional(font_size),
                Color32::BLACK,
                200.0,
                1.38,
            );
            assert!(
                g.rows.len() >= 2,
                "窄卡片里的长标题必须自动换行：{:?}",
                g.rows.len()
            );
            for pair in g.rows.windows(2) {
                let dy = pair[1].pos.y - pair[0].pos.y;
                assert!(
                    dy >= font_size * 1.38 - 1.0,
                    "换行后的行距应按字号 × 倍率换算为点，实际 dy={dy}"
                );
            }
            let expected_h = font_size * 1.38 * g.rows.len() as f32;
            assert!(
                g.size().y >= expected_h - g.rows.len() as f32,
                "多行标题的整体高度应覆盖全部行：size={:?}",
                g.size()
            );
        });
    }

    /// 左侧竖条必须沿卡片圆角裁切：上下端从圆弧收起，不能顶到卡片直边露出来。
    #[test]
    fn left_bar_follows_rounded_corners_instead_of_protruding() {
        let card = test_card_rect();
        let radius = 16.0;
        let border_w = 1.0;
        let bar_w = 3.0;
        let c0 = Color32::from_rgb(10, 20, 30);
        let c1 = Color32::from_rgb(200, 150, 100);
        let mesh = left_bar_mesh(card, radius, border_w, bar_w, c0, c1);
        assert!(!mesh.indices.is_empty(), "竖条应画出网格");
        let inner = card.shrink(border_w);
        let r = radius - border_w;
        // 圆弧与竖条右边（x = left + 3）的交点：y 相对顶边缩进
        // r - sqrt(r² - (r - bar_w)²)，r=15、bar_w=3 时恰为 6px。
        let corner_off = r - (r * r - (r - bar_w) * (r - bar_w)).max(0.0).sqrt();
        let min_y = mesh
            .vertices
            .iter()
            .map(|v| v.pos.y)
            .fold(f32::INFINITY, f32::min);
        let max_y = mesh
            .vertices
            .iter()
            .map(|v| v.pos.y)
            .fold(f32::NEG_INFINITY, f32::max);
        assert!(
            (min_y - (inner.top() + corner_off)).abs() < 0.05,
            "竖条上端应沿圆角收口：min_y={min_y}, 期望={}",
            inner.top() + corner_off
        );
        assert!(
            (max_y - (inner.bottom() - corner_off)).abs() < 0.05,
            "竖条下端应沿圆角收口：max_y={max_y}, 期望={}",
            inner.bottom() - corner_off
        );
        for v in &mesh.vertices {
            assert!(
                v.pos.x >= inner.left() - 0.01 && v.pos.x <= inner.left() + bar_w + 0.01,
                "竖条不应超出左侧 3px 范围：{:?}",
                v.pos
            );
            assert!(
                v.pos.y >= min_y - 0.01 && v.pos.y <= max_y + 0.01,
                "竖条顶点应全部落在裁切后的轮廓内：{:?}",
                v.pos
            );
        }
        let top = mesh
            .vertices
            .iter()
            .min_by(|a, b| a.pos.y.total_cmp(&b.pos.y))
            .unwrap();
        let bottom = mesh
            .vertices
            .iter()
            .max_by(|a, b| a.pos.y.total_cmp(&b.pos.y))
            .unwrap();
        let h = inner.height();
        assert_eq!(
            top.color,
            mix(c0, c1, (top.pos.y - inner.top()) / h),
            "竖条上端应按卡片全高取竖向渐变"
        );
        assert_eq!(
            bottom.color,
            mix(c0, c1, (bottom.pos.y - inner.top()) / h),
            "竖条下端应按卡片全高取竖向渐变"
        );
    }

    /// 边框使用实心同色圆角带并吸附到物理像素网格，切点处线宽严格一致。
    #[test]
    fn rounded_border_mesh_is_pixel_snapped_and_uniform() {
        let card = test_card_rect();
        for edge in [card.left(), card.top(), card.right(), card.bottom()] {
            let physical = edge * 2.0;
            assert!(
                (physical - physical.round()).abs() < 1e-4,
                "卡片边框应吸附到物理像素网格：{edge}"
            );
        }
        let color = Color32::from_rgb(100, 120, 200);
        let seg = 20;
        let mesh = rounded_stroke_mesh(card, 16.0, 1.0, color, seg);
        assert_eq!(
            mesh.vertices.len(),
            8 * (seg + 1),
            "外轮廓 + 内缩轮廓应各有 4*(seg+1) 个顶点"
        );
        assert!(!mesh.indices.is_empty(), "圆角描边环应有三角面");
        assert!(
            mesh.vertices.iter().all(|v| v.color == color),
            "描边环应为单色实心网格，不能出现 feathering 半透明顶点"
        );
        let has_point = |p: Pos2| mesh.vertices.iter().any(|v| (v.pos - p).length() < 0.01);
        // 左切点处外轮廓与内缩轮廓相距 1px。
        assert!(has_point(egui::pos2(card.left(), card.top() + 16.0)));
        assert!(has_point(egui::pos2(card.left() + 1.0, card.top() + 16.0)));
        // 顶切点处的直线段端点也应落在物理像素网格上。
        for p in [
            egui::pos2(card.left() + 16.0, card.top()),
            egui::pos2(card.right() - 16.0, card.top()),
        ] {
            assert!(has_point(p), "圆角与直边的切点应存在：{p:?}");
            assert!((p.x * 2.0 - (p.x * 2.0).round()).abs() < 1e-4);
        }
    }
}
