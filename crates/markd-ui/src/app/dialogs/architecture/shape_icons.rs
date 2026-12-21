use super::*;

pub(crate) fn draw_shape_icon(
    ui: &mut egui::Ui,
    rect: egui::Rect,
    icon: ShapeIcon,
    color: egui::Color32,
) {
    let painter = ui.painter();
    let r = rect.shrink(4.0);
    let stroke = egui::Stroke::new(1.4, color);
    let fill = egui::Color32::TRANSPARENT;
    let line = |a, b| painter.line_segment([a, b], stroke);
    let c = r.center();
    if let ShapeIcon::Glyph(glyph) = icon {
        markd_ui_architecture::paint_glyph(&painter, r, glyph, stroke, fill);
        return;
    }
    match icon {
        ShapeIcon::Text => {
            painter.text(
                c,
                egui::Align2::CENTER_CENTER,
                "T",
                egui::FontId::proportional(15.0),
                color,
            );
        }
        ShapeIcon::Note => {
            painter.rect_stroke(r, 2.0, stroke, egui::StrokeKind::Inside);
            let fold = egui::pos2(r.right() - 7.0, r.top());
            line(fold, egui::pos2(fold.x, fold.y + 7.0));
            line(fold, egui::pos2(fold.x + 7.0, fold.y));
        }
        ShapeIcon::Rounded => {
            painter.rect_stroke(r, 9.0, stroke, egui::StrokeKind::Inside);
        }
        ShapeIcon::Ellipse => {
            painter.add(egui::Shape::ellipse_stroke(c, r.size() * 0.5, stroke));
        }
        ShapeIcon::Rect | ShapeIcon::Cylinder | ShapeIcon::Braces | ShapeIcon::Code => {
            painter.rect_stroke(r, 1.0, stroke, egui::StrokeKind::Inside);
            if icon == ShapeIcon::Braces {
                painter.text(
                    c,
                    egui::Align2::CENTER_CENTER,
                    "{ }",
                    egui::FontId::proportional(12.0),
                    color,
                );
            } else if icon == ShapeIcon::Code {
                painter.text(
                    c,
                    egui::Align2::CENTER_CENTER,
                    "</>",
                    egui::FontId::proportional(10.0),
                    color,
                );
            } else if icon == ShapeIcon::Cylinder {
                line(
                    egui::pos2(r.left(), r.top() + 6.0),
                    egui::pos2(r.right(), r.top() + 6.0),
                );
                line(
                    egui::pos2(r.left(), r.bottom() - 6.0),
                    egui::pos2(r.right(), r.bottom() - 6.0),
                );
            }
        }
        ShapeIcon::Square => {
            let side = r.height().min(r.width());
            let sq = egui::Rect::from_center_size(c, egui::vec2(side, side));
            painter.rect_stroke(sq, 1.0, stroke, egui::StrokeKind::Inside);
        }
        ShapeIcon::Triangle
        | ShapeIcon::RightTriangle
        | ShapeIcon::Diamond
        | ShapeIcon::Pentagon
        | ShapeIcon::Hexagon
        | ShapeIcon::Octagon
        | ShapeIcon::Star => {
            let pts = match icon {
                ShapeIcon::Triangle => vec![
                    egui::pos2(c.x, r.top()),
                    egui::pos2(r.right(), r.bottom()),
                    egui::pos2(r.left(), r.bottom()),
                ],
                ShapeIcon::RightTriangle => vec![
                    egui::pos2(r.left(), r.top()),
                    egui::pos2(r.right(), r.top()),
                    egui::pos2(r.left(), r.bottom()),
                ],
                ShapeIcon::Diamond => vec![
                    egui::pos2(c.x, r.top()),
                    egui::pos2(r.right(), c.y),
                    egui::pos2(c.x, r.bottom()),
                    egui::pos2(r.left(), c.y),
                ],
                ShapeIcon::Pentagon => regular_polygon(c, r.size() * 0.48, 5, -90.0),
                ShapeIcon::Hexagon => regular_polygon(c, r.size() * 0.48, 6, 0.0),
                ShapeIcon::Octagon => regular_polygon(c, r.size() * 0.48, 8, 22.5),
                ShapeIcon::Star => star_polygon(c, r.size() * 0.48, 5),
                _ => Vec::new(),
            };
            if icon == ShapeIcon::Star {
                for (i, p) in pts.iter().enumerate() {
                    line(*p, pts[(i + 1) % pts.len()]);
                }
            } else {
                painter.add(egui::Shape::convex_polygon(pts, fill, stroke));
            }
        }
        ShapeIcon::Cloud => {
            let mut poly = regular_polygon(c + egui::vec2(0.0, 2.0), r.size() * 0.42, 8, 0.0);
            poly.push(egui::pos2(r.left() + 3.0, r.bottom() - 3.0));
            poly.push(egui::pos2(r.right() - 3.0, r.bottom() - 3.0));
            painter.add(egui::Shape::convex_polygon(poly, fill, stroke));
        }
        ShapeIcon::Database => {
            let top = egui::Rect::from_min_size(
                egui::pos2(r.left(), r.top()),
                egui::vec2(r.width(), 9.0),
            );
            let bottom = egui::Rect::from_min_size(
                egui::pos2(r.left(), r.bottom() - 9.0),
                egui::vec2(r.width(), 9.0),
            );
            painter.add(egui::Shape::ellipse_stroke(
                top.center(),
                top.size() * 0.5,
                stroke,
            ));
            painter.add(egui::Shape::ellipse_stroke(
                bottom.center(),
                bottom.size() * 0.5,
                stroke,
            ));
            line(
                egui::pos2(r.left(), top.center().y),
                egui::pos2(r.left(), bottom.center().y),
            );
            line(
                egui::pos2(r.right(), top.center().y),
                egui::pos2(r.right(), bottom.center().y),
            );
        }
        ShapeIcon::Plus => {
            painter.rect_stroke(r, 1.0, stroke, egui::StrokeKind::Inside);
            line(
                egui::pos2(c.x, r.top() + 5.0),
                egui::pos2(c.x, r.bottom() - 5.0),
            );
            line(
                egui::pos2(r.left() + 5.0, c.y),
                egui::pos2(r.right() - 5.0, c.y),
            );
        }
        ShapeIcon::Pyramid1
        | ShapeIcon::Pyramid2
        | ShapeIcon::Pyramid3
        | ShapeIcon::Pyramid4
        | ShapeIcon::Pyramid5
        | ShapeIcon::Pyramid6
        | ShapeIcon::Pyramid7
        | ShapeIcon::Pyramid8
        | ShapeIcon::Pyramid9 => {
            let index = match icon {
                ShapeIcon::Pyramid1 => 0,
                ShapeIcon::Pyramid2 => 1,
                ShapeIcon::Pyramid3 => 2,
                ShapeIcon::Pyramid4 => 3,
                ShapeIcon::Pyramid5 => 4,
                ShapeIcon::Pyramid6 => 5,
                ShapeIcon::Pyramid7 => 6,
                ShapeIcon::Pyramid8 => 7,
                _ => 8,
            };
            draw_pyramid_icon(painter, r, index, color);
        }
        // DatavizAtlas 走 dialog_insert 的专用多色 SVG 分支，不经此函数。
        ShapeIcon::Glyph(_) | ShapeIcon::BpmnAtlas | ShapeIcon::DatavizAtlas => {}
    }
}

pub(crate) fn draw_pyramid_icon(
    painter: &egui::Painter,
    rect: egui::Rect,
    index: usize,
    stroke_color: egui::Color32,
) {
    use egui::Color32;
    let palettes: [[Color32; 3]; 9] = [
        [
            Color32::from_rgb(251, 191, 36),
            Color32::from_rgb(239, 68, 68),
            Color32::from_rgb(37, 99, 235),
        ],
        [
            Color32::from_rgb(239, 68, 68),
            Color32::from_rgb(244, 114, 182),
            Color32::from_rgb(59, 130, 246),
        ],
        [
            Color32::from_rgb(125, 211, 252),
            Color32::from_rgb(96, 165, 250),
            Color32::from_rgb(37, 99, 235),
        ],
        [
            Color32::from_rgb(253, 224, 71),
            Color32::from_rgb(249, 115, 22),
            Color32::from_rgb(239, 68, 68),
        ],
        [
            Color32::from_rgb(167, 243, 208),
            Color32::from_rgb(52, 211, 153),
            Color32::from_rgb(16, 185, 129),
        ],
        [
            Color32::from_rgb(251, 146, 60),
            Color32::from_rgb(217, 70, 239),
            Color32::from_rgb(59, 130, 246),
        ],
        [
            Color32::from_rgb(74, 222, 128),
            Color32::from_rgb(14, 165, 233),
            Color32::from_rgb(124, 58, 237),
        ],
        [
            Color32::from_rgb(30, 64, 175),
            Color32::from_rgb(37, 99, 235),
            Color32::from_rgb(96, 165, 250),
        ],
        [
            Color32::from_rgb(52, 211, 153),
            Color32::from_rgb(14, 165, 233),
            Color32::from_rgb(139, 92, 246),
        ],
    ];
    let bands = markd_ui_architecture::pyramid_bands(rect);
    for (band, color) in bands.iter().zip(palettes[index]) {
        painter.add(egui::Shape::convex_polygon(
            band.clone(),
            color,
            egui::Stroke::NONE,
        ));
    }
    let mut outline = bands[2].clone();
    outline.insert(0, bands[0][0]);
    painter.add(egui::Shape::line(
        outline,
        egui::Stroke::new(1.0, stroke_color),
    ));
    if matches!(index, 2 | 5 | 6 | 8) {
        painter.line_segment(
            [
                egui::pos2(rect.left() - 1.0, rect.bottom() + 2.0),
                egui::pos2(rect.right() + 1.0, rect.bottom() + 2.0),
            ],
            egui::Stroke::new(1.0, stroke_color),
        );
    }
}

pub(crate) fn regular_polygon(
    center: egui::Pos2,
    radius: egui::Vec2,
    sides: usize,
    offset_deg: f32,
) -> Vec<egui::Pos2> {
    (0..sides)
        .map(|i| {
            let angle = (offset_deg + i as f32 * 360.0 / sides as f32).to_radians();
            egui::pos2(
                center.x + angle.cos() * radius.x,
                center.y + angle.sin() * radius.y,
            )
        })
        .collect()
}

pub(crate) fn star_polygon(
    center: egui::Pos2,
    radius: egui::Vec2,
    points: usize,
) -> Vec<egui::Pos2> {
    (0..points * 2)
        .map(|i| {
            let angle = (-90.0 + i as f32 * 180.0 / points as f32).to_radians();
            let k = if i % 2 == 0 { 1.0 } else { 0.45 };
            egui::pos2(
                center.x + angle.cos() * radius.x * k,
                center.y + angle.sin() * radius.y * k,
            )
        })
        .collect()
}

/// 「替换形状」下拉里 24 个基本图形的手绘图标（24×24 坐标，纯线段/圆弧/椭圆）。
pub(crate) fn draw_basic_shape_icon(
    painter: &egui::Painter,
    rect: egui::Rect,
    icon: &str,
    color: egui::Color32,
) {
    use std::f32::consts::PI;
    let s = rect.width() / 24.0;
    let p = |x: f32, y: f32| egui::pos2(rect.left() + x * s, rect.top() + y * s);
    let stroke = egui::Stroke::new(1.4 * s / 1.6 * 1.25, color);
    let line = |a: (f32, f32), b: (f32, f32)| {
        painter.line_segment([p(a.0, a.1), p(b.0, b.1)], stroke);
    };
    let poly = |pts: &[(f32, f32)]| {
        if pts.is_empty() {
            return;
        }
        let pts: Vec<egui::Pos2> = pts.iter().map(|(x, y)| p(*x, *y)).collect();
        painter.add(egui::Shape::closed_line(pts, stroke));
    };
    let ellipse = |cx: f32, cy: f32, rx: f32, ry: f32| {
        painter.add(egui::Shape::ellipse_stroke(
            p(cx, cy),
            egui::vec2(rx * s, ry * s),
            stroke,
        ));
    };
    let round_rect = |x1: f32, y1: f32, x2: f32, y2: f32, radius: f32| {
        painter.rect_stroke(
            egui::Rect::from_two_pos(p(x1, y1), p(x2, y2)),
            radius * s,
            stroke,
            egui::StrokeKind::Inside,
        );
    };
    // 平滑圆弧采样：角度为度，0° 在右，顺时针为正。
    let arc = |cx: f32, cy: f32, r: f32, a0: f32, a1: f32, steps: usize| -> Vec<(f32, f32)> {
        (0..=steps)
            .map(|i| {
                let t = a0 + (a1 - a0) * (i as f32 / steps as f32);
                let rad = t * PI / 180.0;
                (cx + r * rad.cos(), cy + r * rad.sin())
            })
            .collect()
    };
    let regular = |sides: usize, rot_deg: f32, radius: f32| -> Vec<(f32, f32)> {
        let start = (rot_deg - 90.0) * PI / 180.0;
        (0..sides)
            .map(|i| {
                let a = start + i as f32 * 2.0 * PI / sides as f32;
                (12.0 + radius * a.cos(), 12.0 + radius * a.sin())
            })
            .collect()
    };
    match icon {
        "正方形" => round_rect(5.0, 5.0, 19.0, 19.0, 0.0),
        "矩形" => round_rect(3.5, 7.0, 20.5, 17.0, 0.0),
        "圆形" => ellipse(12.0, 12.0, 8.0, 8.0),
        "椭圆" | "椭圆形" => ellipse(12.0, 12.0, 9.0, 6.4),
        "圆角正方形" => round_rect(5.0, 5.0, 19.0, 19.0, 4.0),
        "圆角矩形" => round_rect(3.5, 7.0, 20.5, 17.0, 3.6),
        "小圆角矩形" => round_rect(3.5, 8.2, 20.5, 15.8, 2.2),
        "单角圆角矩形" => {
            // 右上角为圆角，其余为直角。
            let mut pts = vec![(3.5, 17.0), (3.5, 7.0), (16.4, 7.0)];
            pts.extend(arc(16.4, 11.0, 4.0, -90.0, 0.0, 6));
            pts.push((20.5, 17.0));
            poly(&pts);
        }
        "顶部圆角矩形" => {
            // 上方两角为圆角，底部平直。
            let mut pts = vec![(3.5, 17.0), (3.5, 11.6)];
            pts.extend(arc(7.5, 11.6, 4.0, 180.0, 270.0, 6));
            pts.extend(arc(16.5, 11.6, 4.0, 270.0, 360.0, 6));
            pts.push((20.5, 17.0));
            poly(&pts);
        }
        "对角圆角矩形" => {
            // 左上、右下为圆角，另两角为直角。
            let mut pts = vec![(3.5, 13.0)];
            pts.extend(arc(7.5, 13.0, 4.0, 180.0, 270.0, 6));
            pts.push((16.5, 7.0));
            pts.extend(arc(16.5, 11.0, 4.0, -90.0, 0.0, 6));
            pts.push((20.5, 17.0));
            poly(&pts);
        }
        "双线矩形" => {
            round_rect(3.5, 5.5, 20.5, 18.5, 0.0);
            round_rect(6.8, 8.8, 17.2, 15.2, 0.0);
        }
        "三角形" | "等腰三角形" | "圆角三角形" => {
            poly(&[(12.0, 5.0), (20.5, 19.5), (3.5, 19.5)]);
        }
        "锐角三角形" => poly(&[(4.0, 19.5), (15.8, 5.0), (20.0, 19.5)]),
        "八边形" => poly(&regular(8, 22.5, 8.6)),
        "五边形" => poly(&regular(5, 0.0, 8.8)),
        "菱形" => poly(&[(12.0, 4.0), (20.0, 12.0), (12.0, 20.0), (4.0, 12.0)]),
        "圆环" => {
            ellipse(12.0, 12.0, 8.5, 8.5);
            ellipse(12.0, 12.0, 3.2, 3.2);
        }
        "同心圆" => {
            ellipse(12.0, 12.0, 8.5, 8.5);
            ellipse(12.0, 12.0, 6.6, 6.6);
        }
        "平行四边形" => poly(&[(4.0, 18.0), (9.5, 6.0), (20.0, 6.0), (14.5, 18.0)]),
        "梯形" => poly(&[(6.0, 18.0), (9.0, 6.0), (15.0, 6.0), (18.0, 18.0)]),
        "直角三角形" => poly(&[(5.0, 5.0), (19.5, 19.5), (5.0, 19.5)]),
        _ => line((5.0, 5.0), (19.0, 19.0)),
    }
}
