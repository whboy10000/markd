//! 引用块表面绘制：四角圆角背景 + 沿左侧圆角收口的竖线。
//!
//! 编辑器实时视图、引用内代码块与偏好设置里的实时预览必须共用这一份几何，
//! 否则改「引用圆角」时总有某处仍画成直角。

use egui::{Color32, CornerRadius, Pos2, Rect, Shape, Stroke, StrokeKind};

/// 引用块背景 + 左侧竖线（先画背景，再画竖线）。
///
/// `radius` 是用户设置的四角圆角半径（0–24px），`bar_width` 是左侧竖线宽度。
/// 竖线按背景的左上 / 左下圆弧裁切；圆角为 0 时仍是贴边的直角矩形。
pub fn quote_surface_shapes(
    rect: Rect,
    radius: f32,
    bg: Color32,
    bar_color: Color32,
    bar_width: f32,
) -> Vec<Shape> {
    let r = radius.round().clamp(0.0, 24.0) as u8;
    let mut shapes = vec![Shape::Rect(egui::epaint::RectShape::new(
        rect,
        CornerRadius::same(r),
        bg,
        Stroke::NONE,
        StrokeKind::Inside,
    ))];
    if bar_width > 0.0 && rect.width() > 0.0 && rect.height() > 0.0 {
        let bw = bar_width.min(rect.width());
        shapes.push(if r == 0 {
            Shape::Rect(egui::epaint::RectShape::new(
                Rect::from_min_max(rect.left_top(), egui::pos2(rect.left() + bw, rect.bottom())),
                CornerRadius::ZERO,
                bar_color,
                Stroke::NONE,
                StrokeKind::Inside,
            ))
        } else {
            Shape::mesh(left_bar_mesh(rect, r as f32, bw, bar_color))
        });
    }
    shapes
}

/// 沿圆角轮廓裁切后的左侧竖条多边形（点按顺时针/逆时针顺序闭合）。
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

fn left_bar_mesh(rect: Rect, radius: f32, bar_w: f32, color: Color32) -> egui::Mesh {
    let pts = clipped_left_bar_polygon(rect, radius, bar_w);
    let mut mesh = egui::Mesh::default();
    if pts.len() < 3 {
        return mesh;
    }
    let sum = pts.iter().fold(egui::Vec2::ZERO, |a, p| a + p.to_vec2());
    let center = egui::pos2(sum.x / pts.len() as f32, sum.y / pts.len() as f32);
    mesh.vertices
        .push(egui::epaint::Vertex::untextured(center, color));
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quote_surface_rounds_all_four_corners() {
        let rect = Rect::from_min_max(egui::pos2(10.0, 20.0), egui::pos2(210.0, 80.0));
        let shapes = quote_surface_shapes(
            rect,
            12.0,
            Color32::from_rgb(246, 247, 255),
            Color32::from_rgb(99, 102, 241),
            3.5,
        );
        assert_eq!(shapes.len(), 2, "应先画背景再画左侧竖线");
        let Shape::Rect(bg) = &shapes[0] else {
            panic!("背景应是矩形");
        };
        assert_eq!(bg.rect, rect);
        assert_eq!(bg.corner_radius.nw, 12, "左上角必须跟随引用圆角");
        assert_eq!(bg.corner_radius.sw, 12, "左下角必须跟随引用圆角");
        assert_eq!(bg.corner_radius.ne, 12);
        assert_eq!(bg.corner_radius.se, 12);
    }

    #[test]
    fn quote_left_bar_is_clipped_by_left_rounded_corners() {
        let rect = Rect::from_min_max(egui::pos2(10.0, 20.0), egui::pos2(210.0, 80.0));
        let radius = 12.0f32;
        let bar_w = 3.5f32;
        let shapes = quote_surface_shapes(
            rect,
            radius,
            Color32::WHITE,
            Color32::from_rgb(99, 102, 241),
            bar_w,
        );
        let Shape::Mesh(mesh) = &shapes[1] else {
            panic!("圆角竖线应是按轮廓裁切的网格，而不是整高直角矩形");
        };
        assert!(!mesh.vertices.is_empty());
        let min_x = mesh
            .vertices
            .iter()
            .map(|v| v.pos.x)
            .fold(f32::INFINITY, f32::min);
        let max_x = mesh
            .vertices
            .iter()
            .map(|v| v.pos.x)
            .fold(f32::NEG_INFINITY, f32::max);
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
        assert!((min_x - rect.left()).abs() < 0.01);
        assert!((max_x - (rect.left() + bar_w)).abs() < 0.01);
        // 圆角处竖线应从圆弧起止，而不是顶到矩形直角边。
        let corner_off = radius - (radius * radius - (radius - bar_w) * (radius - bar_w)).sqrt();
        assert!(
            (min_y - (rect.top() + corner_off)).abs() < 0.05,
            "竖线顶端应沿左上圆角收口：min_y={min_y}, 期望={}",
            rect.top() + corner_off
        );
        assert!(
            (max_y - (rect.bottom() - corner_off)).abs() < 0.05,
            "竖线底端应沿左下圆角收口：max_y={max_y}, 期望={}",
            rect.bottom() - corner_off
        );
    }

    #[test]
    fn zero_radius_keeps_square_full_height_bar() {
        let rect = Rect::from_min_max(egui::pos2(10.0, 20.0), egui::pos2(210.0, 80.0));
        let shapes = quote_surface_shapes(
            rect,
            0.0,
            Color32::WHITE,
            Color32::from_rgb(99, 102, 241),
            3.5,
        );
        let Shape::Rect(bg) = &shapes[0] else {
            panic!("背景应是矩形");
        };
        assert_eq!(bg.corner_radius, CornerRadius::ZERO);
        let Shape::Rect(bar) = &shapes[1] else {
            panic!("0 圆角时竖线应是整高矩形");
        };
        assert_eq!(bar.rect.min.y, rect.top());
        assert_eq!(bar.rect.max.y, rect.bottom());
        assert_eq!(bar.rect.width(), 3.5);
    }
}
