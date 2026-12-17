use super::*;

pub(crate) fn draw_shape_icon(ui: &mut egui::Ui, rect: egui::Rect, icon: ShapeIcon, color: egui::Color32) {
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
        ShapeIcon::BpmnDocument
        | ShapeIcon::BpmnBracket
        | ShapeIcon::BpmnDashed
        | ShapeIcon::BpmnCylinder
        | ShapeIcon::BpmnHexagon
        | ShapeIcon::BpmnEnvelope
        | ShapeIcon::BpmnDocumentMark
        | ShapeIcon::BpmnDocumentGear
        | ShapeIcon::BpmnHexagonLock => draw_bpmn_icon(painter, r, icon, color),
        ShapeIcon::UmlClass
        | ShapeIcon::UmlInterface
        | ShapeIcon::UmlEnum
        | ShapeIcon::UmlPackage
        | ShapeIcon::SeqActor
        | ShapeIcon::SeqLifeline
        | ShapeIcon::SeqParticipant
        | ShapeIcon::SeqMessage
        | ShapeIcon::Lane
        | ShapeIcon::Pool
        | ShapeIcon::Phase
        | ShapeIcon::Gate => draw_structure_icon(painter, r, icon, color),
        ShapeIcon::Glyph(_) => {}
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

pub(crate) fn draw_bpmn_icon(
    painter: &egui::Painter,
    rect: egui::Rect,
    icon: ShapeIcon,
    color: egui::Color32,
) {
    let stroke = egui::Stroke::new(1.4, color);
    let c = rect.center();
    let line = |a, b| painter.line_segment([a, b], stroke);
    match icon {
        ShapeIcon::BpmnDocument | ShapeIcon::BpmnDocumentMark | ShapeIcon::BpmnDocumentGear => {
            painter.rect_stroke(rect, 1.0, stroke, egui::StrokeKind::Inside);
            let fold = egui::pos2(rect.right() - 7.0, rect.top());
            line(fold, egui::pos2(fold.x, fold.y + 7.0));
            line(fold, egui::pos2(fold.x + 7.0, fold.y));
            if icon == ShapeIcon::BpmnDocumentMark {
                painter.circle_filled(c + egui::vec2(0.0, 6.0), 2.5, color);
            } else if icon == ShapeIcon::BpmnDocumentGear {
                painter.circle_stroke(c + egui::vec2(0.0, 5.0), 3.5, stroke);
                line(c + egui::vec2(-5.0, 5.0), c + egui::vec2(5.0, 5.0));
                line(c + egui::vec2(0.0, 0.0), c + egui::vec2(0.0, 10.0));
            }
        }
        ShapeIcon::BpmnBracket => {
            line(egui::pos2(rect.left() + 6.0, rect.top()), rect.left_top());
            line(
                rect.left_top(),
                egui::pos2(rect.left() + 6.0, rect.bottom()),
            );
            line(egui::pos2(rect.right() - 6.0, rect.top()), rect.right_top());
            line(
                rect.right_top(),
                egui::pos2(rect.right() - 6.0, rect.bottom()),
            );
        }
        ShapeIcon::BpmnDashed => {
            for (a, b) in [
                (rect.left_top(), rect.right_top()),
                (rect.right_top(), rect.right_bottom()),
                (rect.right_bottom(), rect.left_bottom()),
                (rect.left_bottom(), rect.left_top()),
            ] {
                let len = (b - a).length();
                let dir = (b - a) / len.max(1e-6);
                let mut at = 0.0;
                while at < len {
                    line(a + dir * at, a + dir * (at + 5.0).min(len));
                    at += 8.0;
                }
            }
        }
        ShapeIcon::BpmnCylinder => {
            let top = egui::Rect::from_min_size(rect.min, egui::vec2(rect.width(), 8.0));
            let bottom = egui::Rect::from_min_size(
                egui::pos2(rect.left(), rect.bottom() - 8.0),
                egui::vec2(rect.width(), 8.0),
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
                egui::pos2(rect.left(), top.center().y),
                egui::pos2(rect.left(), bottom.center().y),
            );
            line(
                egui::pos2(rect.right(), top.center().y),
                egui::pos2(rect.right(), bottom.center().y),
            );
        }
        ShapeIcon::BpmnEnvelope => {
            painter.rect_stroke(rect, 1.0, stroke, egui::StrokeKind::Inside);
            line(rect.left_top(), c);
            line(rect.right_top(), c);
            line(rect.left_bottom(), c);
            line(rect.right_bottom(), c);
        }
        ShapeIcon::BpmnHexagon | ShapeIcon::BpmnHexagonLock => {
            let pts = regular_polygon(c, rect.size() * 0.48, 6, 0.0);
            painter.add(egui::Shape::convex_polygon(
                pts,
                egui::Color32::TRANSPARENT,
                stroke,
            ));
            if icon == ShapeIcon::BpmnHexagonLock {
                painter.rect_stroke(
                    egui::Rect::from_center_size(c + egui::vec2(0.0, 2.0), egui::vec2(9.0, 7.0)),
                    1.5,
                    stroke,
                    egui::StrokeKind::Inside,
                );
                painter.add(egui::Shape::ellipse_stroke(
                    c - egui::vec2(0.0, 3.0),
                    egui::vec2(3.0, 3.0),
                    stroke,
                ));
            }
        }
        _ => {}
    }
}

pub(crate) fn draw_structure_icon(
    painter: &egui::Painter,
    rect: egui::Rect,
    icon: ShapeIcon,
    color: egui::Color32,
) {
    let stroke = egui::Stroke::new(1.4, color);
    let c = rect.center();
    let line = |a, b| painter.line_segment([a, b], stroke);
    match icon {
        ShapeIcon::UmlClass | ShapeIcon::UmlInterface | ShapeIcon::UmlEnum => {
            painter.rect_stroke(rect, 1.0, stroke, egui::StrokeKind::Inside);
            for y in [
                rect.top() + rect.height() / 3.0,
                rect.top() + rect.height() * 2.0 / 3.0,
            ] {
                line(egui::pos2(rect.left(), y), egui::pos2(rect.right(), y));
            }
            if icon == ShapeIcon::UmlInterface {
                painter.text(
                    c,
                    egui::Align2::CENTER_CENTER,
                    "I",
                    egui::FontId::proportional(10.0),
                    color,
                );
            } else if icon == ShapeIcon::UmlEnum {
                painter.text(
                    c,
                    egui::Align2::CENTER_CENTER,
                    "E",
                    egui::FontId::proportional(10.0),
                    color,
                );
            }
        }
        ShapeIcon::UmlPackage => {
            painter.rect_stroke(rect, 1.0, stroke, egui::StrokeKind::Inside);
            let tab = egui::pos2(rect.left() + 10.0, rect.top());
            line(rect.left_top(), tab);
            line(tab, egui::pos2(tab.x, tab.y + 6.0));
        }
        ShapeIcon::SeqActor => {
            painter.add(egui::Shape::circle_stroke(
                c - egui::vec2(0.0, 9.0),
                4.5,
                stroke,
            ));
            line(c - egui::vec2(0.0, 4.0), c + egui::vec2(0.0, 9.0));
            line(c + egui::vec2(-8.0, 0.0), c + egui::vec2(8.0, 0.0));
            line(c + egui::vec2(0.0, 9.0), c + egui::vec2(-6.0, 15.0));
            line(c + egui::vec2(0.0, 9.0), c + egui::vec2(6.0, 15.0));
        }
        ShapeIcon::SeqLifeline => {
            painter.add(egui::Shape::circle_stroke(
                egui::pos2(c.x, rect.top() + 5.0),
                4.0,
                stroke,
            ));
            let mut y = rect.top() + 12.0;
            while y < rect.bottom() - 2.0 {
                line(
                    egui::pos2(c.x, y),
                    egui::pos2(c.x, (y + 4.0).min(rect.bottom())),
                );
                y += 8.0;
            }
        }
        ShapeIcon::SeqParticipant => {
            painter.rect_stroke(rect, 1.0, stroke, egui::StrokeKind::Inside);
            let y = rect.top() + 6.0;
            line(egui::pos2(rect.left(), y), egui::pos2(rect.right(), y));
        }
        ShapeIcon::SeqMessage => {
            let y = c.y;
            line(
                egui::pos2(rect.left() + 3.0, y),
                egui::pos2(rect.right() - 3.0, y),
            );
            let tip = egui::pos2(rect.right() - 3.0, y);
            line(tip, egui::pos2(tip.x - 6.0, tip.y - 4.0));
            line(tip, egui::pos2(tip.x - 6.0, tip.y + 4.0));
        }
        ShapeIcon::Lane => {
            painter.rect_stroke(rect, 1.0, stroke, egui::StrokeKind::Inside);
            let x = rect.left() + rect.width() * 0.32;
            let mut y = rect.top() + 3.0;
            while y < rect.bottom() - 2.0 {
                line(
                    egui::pos2(x, y),
                    egui::pos2(x, (y + 5.0).min(rect.bottom())),
                );
                y += 9.0;
            }
        }
        ShapeIcon::Pool => {
            painter.rect_stroke(rect, 1.0, stroke, egui::StrokeKind::Inside);
            let x = rect.left() + 11.0;
            line(egui::pos2(x, rect.top()), egui::pos2(x, rect.bottom()));
        }
        ShapeIcon::Phase => {
            painter.rect_stroke(rect, 1.0, stroke, egui::StrokeKind::Inside);
            let y = rect.top() + 6.0;
            line(egui::pos2(rect.left(), y), egui::pos2(rect.right(), y));
            line(egui::pos2(c.x, y), egui::pos2(c.x - 4.0, y + 5.0));
            line(egui::pos2(c.x, y), egui::pos2(c.x + 4.0, y + 5.0));
        }
        ShapeIcon::Gate => {
            let r = 10.0;
            let pts = vec![
                egui::pos2(c.x, c.y - r),
                egui::pos2(c.x + r, c.y),
                egui::pos2(c.x, c.y + r),
                egui::pos2(c.x - r, c.y),
            ];
            painter.add(egui::Shape::convex_polygon(
                pts,
                egui::Color32::TRANSPARENT,
                stroke,
            ));
        }
        ShapeIcon::Glyph(_) => {}
        _ => {}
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

pub(crate) fn star_polygon(center: egui::Pos2, radius: egui::Vec2, points: usize) -> Vec<egui::Pos2> {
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

