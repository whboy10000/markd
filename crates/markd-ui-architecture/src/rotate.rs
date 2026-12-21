//! 节点旋转：把 egui 的 Shape 绕一个中心点旋转。
//!
//! egui 0.37 的 `Shape::transform(TSTransform)` 只支持平移+缩放，不含旋转；
//! 但 RectShape / EllipseShape / BandShape / TextShape 自带 `angle` 字段，
//! 用它们各自的 `with_angle_and_pivot` 即可原生旋转，且不受 axis-aligned 外接框限制。
//! Path / LineSegment / Bezier / Mesh / Circle / QuadraticBezier 则逐点用 Rot2 旋转。

use egui::Pos2;
use egui::emath::Rot2;
use egui::epaint::Shape;

/// 把一个 Shape（含嵌套 Vec）绕 pivot 旋转 angle 弧度（顺时针，egui 约定）。
pub fn rotate_shape(shape: Shape, angle: f32, pivot: Pos2) -> Shape {
    if angle.abs() < 1e-6 {
        return shape;
    }
    match shape {
        Shape::Noop => Shape::Noop,
        Shape::Vec(shapes) => Shape::Vec(
            shapes
                .into_iter()
                .map(|s| rotate_shape(s, angle, pivot))
                .collect(),
        ),
        Shape::Rect(r) => {
            let new_angle = r.angle + angle;
            Shape::Rect(r.with_angle_and_pivot(new_angle, pivot))
        }
        Shape::Ellipse(mut e) => {
            e = e.with_angle_and_pivot(e.angle + angle, pivot);
            Shape::Ellipse(e)
        }
        Shape::Band(b) => {
            let new_angle = b.angle + angle;
            Shape::Band(b.with_angle_and_pivot(new_angle, pivot))
        }
        Shape::Text(mut t) => {
            // 文本以 pos 为轴心，先把 pos 绕 pivot 转，再设 angle。
            let rot = Rot2::from_angle(angle);
            t.pos = pivot + rot * (t.pos - pivot);
            t.angle += angle;
            Shape::Text(t)
        }
        Shape::Circle(mut c) => {
            let rot = Rot2::from_angle(angle);
            c.center = pivot + rot * (c.center - pivot);
            Shape::Circle(c)
        }
        Shape::LineSegment { mut points, stroke } => {
            let rot = Rot2::from_angle(angle);
            for p in &mut points {
                *p = pivot + rot * (*p - pivot);
            }
            Shape::LineSegment { points, stroke }
        }
        Shape::Path(mut p) => {
            let rot = Rot2::from_angle(angle);
            for v in &mut p.points {
                *v = pivot + rot * (*v - pivot);
            }
            Shape::Path(p)
        }
        Shape::QuadraticBezier(mut b) => {
            let rot = Rot2::from_angle(angle);
            for v in &mut b.points {
                *v = pivot + rot * (*v - pivot);
            }
            Shape::QuadraticBezier(b)
        }
        Shape::CubicBezier(mut b) => {
            let rot = Rot2::from_angle(angle);
            for v in &mut b.points {
                *v = pivot + rot * (*v - pivot);
            }
            Shape::CubicBezier(b)
        }
        Shape::Mesh(mesh) => {
            let mut m = (*mesh).clone();
            m.rotate(Rot2::from_angle(angle), pivot);
            Shape::Mesh(std::sync::Arc::new(m))
        }
        Shape::Callback(cb) => {
            let rot = Rot2::from_angle(angle);
            let mut c = cb;
            c.rect = egui::Rect::from_min_max(
                pivot + rot * (c.rect.min - pivot),
                pivot + rot * (c.rect.max - pivot),
            );
            Shape::Callback(c)
        }
    }
}

/// 把一个点绕 pivot 旋转（供命中检测/锚点逆变换复用）。
pub fn rotate_point(p: Pos2, angle: f32, pivot: Pos2) -> Pos2 {
    if angle.abs() < 1e-6 {
        return p;
    }
    pivot + Rot2::from_angle(angle) * (p - pivot)
}

/// 手柄命中用：angle 为 None/0 时原样返回，否则绕 pivot 旋转。
pub fn rotate_point_by(p: Pos2, angle: Option<f32>, pivot: Pos2) -> Pos2 {
    match angle {
        Some(a) if a.abs() > 1e-6 => rotate_point(p, a, pivot),
        _ => p,
    }
}

/// 把 painter 当前 layer 中 [start, end) 区间的 shape 全部绕 pivot 旋转。
/// 用于节点绘制完成后、整体旋转其已画出的形状（描边/文字/glyph/图标），
/// 无需改写每一处 painter 调用。选中框/手柄在 end 之后画，不受影响。
pub fn rotate_shape_range(
    ctx: &egui::Context,
    layer_id: egui::LayerId,
    start: usize,
    end: usize,
    angle: f32,
    pivot: Pos2,
) {
    if angle.abs() < 1e-6 || end <= start {
        return;
    }
    ctx.graphics_mut(|g| {
        let Some(list) = g.get_mut(layer_id) else {
            return;
        };
        for i in start..end {
            list.mutate_shape(egui::layers::ShapeIdx(i), |clipped| {
                let old = std::mem::replace(&mut clipped.shape, egui::epaint::Shape::Noop);
                clipped.shape = rotate_shape(old, angle, pivot);
            });
        }
    });
}

/// 取当前 layer 的 shape 数量（用作旋转区间的起点/终点）。
pub fn shape_count(ctx: &egui::Context, layer_id: egui::LayerId) -> usize {
    ctx.graphics(|g| g.get(layer_id).map(|l| l.next_idx().0).unwrap_or(0))
}

fn mirror_pos(p: Pos2, pivot: Pos2, flip_x: bool, flip_y: bool) -> Pos2 {
    let mut out = p;
    if flip_x {
        out.x = 2.0 * pivot.x - p.x;
    }
    if flip_y {
        out.y = 2.0 * pivot.y - p.y;
    }
    out
}

fn mirror_rect(rect: egui::Rect, pivot: Pos2, flip_x: bool, flip_y: bool) -> egui::Rect {
    let a = mirror_pos(rect.min, pivot, flip_x, flip_y);
    let b = mirror_pos(rect.max, pivot, flip_x, flip_y);
    egui::Rect::from_two_pos(a, b)
}

/// 把一个 Shape（含嵌套 Vec）绕 pivot 做水平/垂直镜像。
/// 文字保持正向可读，不参与镜像。
pub fn flip_shape(shape: Shape, pivot: Pos2, flip_x: bool, flip_y: bool) -> Shape {
    if !flip_x && !flip_y {
        return shape;
    }
    let negate_angle = flip_x ^ flip_y;
    let flip = |s: Shape| flip_shape(s, pivot, flip_x, flip_y);
    match shape {
        Shape::Noop => Shape::Noop,
        Shape::Vec(shapes) => Shape::Vec(shapes.into_iter().map(flip).collect()),
        Shape::Rect(mut r) => {
            r.rect = mirror_rect(r.rect, pivot, flip_x, flip_y);
            if negate_angle {
                r.angle = -r.angle;
            }
            Shape::Rect(r)
        }
        Shape::Ellipse(mut e) => {
            e.center = mirror_pos(e.center, pivot, flip_x, flip_y);
            if negate_angle {
                e.angle = -e.angle;
            }
            Shape::Ellipse(e)
        }
        Shape::Band(mut b) => {
            for pt in &mut b.points {
                if flip_x {
                    pt.x = 2.0 * pivot.x - pt.x;
                }
                if flip_y {
                    let min = pt.y.min;
                    let max = pt.y.max;
                    pt.y = egui::Rangef::new(2.0 * pivot.y - max, 2.0 * pivot.y - min);
                }
            }
            if negate_angle {
                b.angle = -b.angle;
            }
            Shape::Band(b)
        }
        Shape::Text(t) => Shape::Text(t),
        Shape::Circle(mut c) => {
            c.center = mirror_pos(c.center, pivot, flip_x, flip_y);
            Shape::Circle(c)
        }
        Shape::LineSegment { mut points, stroke } => {
            for p in &mut points {
                *p = mirror_pos(*p, pivot, flip_x, flip_y);
            }
            Shape::LineSegment { points, stroke }
        }
        Shape::Path(mut p) => {
            for v in &mut p.points {
                *v = mirror_pos(*v, pivot, flip_x, flip_y);
            }
            Shape::Path(p)
        }
        Shape::QuadraticBezier(mut b) => {
            for v in &mut b.points {
                *v = mirror_pos(*v, pivot, flip_x, flip_y);
            }
            Shape::QuadraticBezier(b)
        }
        Shape::CubicBezier(mut b) => {
            for v in &mut b.points {
                *v = mirror_pos(*v, pivot, flip_x, flip_y);
            }
            Shape::CubicBezier(b)
        }
        Shape::Mesh(mesh) => {
            let mut m = (*mesh).clone();
            for v in &mut m.vertices {
                v.pos = mirror_pos(v.pos, pivot, flip_x, flip_y);
            }
            Shape::Mesh(std::sync::Arc::new(m))
        }
        Shape::Callback(mut cb) => {
            cb.rect = mirror_rect(cb.rect, pivot, flip_x, flip_y);
            Shape::Callback(cb)
        }
    }
}

/// 把 painter 当前 layer 中 [start, end) 区间的 shape 全部绕 pivot 镜像。
/// 用于节点绘制完成后、选择框之前镜像其已画出的形状。
pub fn flip_shape_range(
    ctx: &egui::Context,
    layer_id: egui::LayerId,
    start: usize,
    end: usize,
    pivot: Pos2,
    flip_x: bool,
    flip_y: bool,
) {
    if (!flip_x && !flip_y) || end <= start {
        return;
    }
    ctx.graphics_mut(|g| {
        let Some(list) = g.get_mut(layer_id) else {
            return;
        };
        for i in start..end {
            list.mutate_shape(egui::layers::ShapeIdx(i), |clipped| {
                let old = std::mem::replace(&mut clipped.shape, egui::epaint::Shape::Noop);
                clipped.shape = flip_shape(old, pivot, flip_x, flip_y);
            });
        }
    });
}
