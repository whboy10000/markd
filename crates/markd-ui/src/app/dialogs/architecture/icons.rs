use super::*;

/// 按 Tabler Icons 的 24x24 线性图标语义，用 egui 线段重画 Ribbon 操作图标。
pub(crate) fn draw_ribbon_icon(
    painter: &egui::Painter,
    rect: egui::Rect,
    glyph: &str,
    color: egui::Color32,
) {
    let s = rect.width() / 24.0;
    let p = |x: f32, y: f32| egui::pos2(rect.left() + x * s, rect.top() + y * s);
    let stroke = egui::Stroke::new(1.8 * s / 1.6, color);
    let stroke_thin = egui::Stroke::new(1.4 * s / 1.6, color);
    let line = |x1: f32, y1: f32, x2: f32, y2: f32, st: egui::Stroke| {
        painter.line_segment([p(x1, y1), p(x2, y2)], st);
    };
    let path = |pts: &[(f32, f32)], st: egui::Stroke| {
        for pair in pts.windows(2) {
            painter.line_segment([p(pair[0].0, pair[0].1), p(pair[1].0, pair[1].1)], st);
        }
    };
    let rect_stroke = |x1: f32, y1: f32, x2: f32, y2: f32, st: egui::Stroke| {
        painter.rect_stroke(
            egui::Rect::from_two_pos(p(x1, y1), p(x2, y2)),
            2.0 * s,
            st,
            egui::StrokeKind::Inside,
        );
    };
    let circle = |x: f32, y: f32, r: f32, st: egui::Stroke| {
        painter.circle_stroke(p(x, y), r * s, st);
    };
    // 虚线矩形（选择类图标基底）：四边按短划分段画，角点始终保留。
    let dashed_rect = |x1: f32, y1: f32, x2: f32, y2: f32, st: egui::Stroke| {
        let seg = |ax: f32, ay: f32, bx: f32, by: f32| {
            let len = ((bx - ax).powi(2) + (by - ay).powi(2)).sqrt();
            let steps = (len / 4.0).ceil() as i32;
            for i in 0..steps {
                let t0 = i as f32 / steps as f32;
                let t1 = ((i as f32 + 0.6) / steps as f32).min(1.0);
                painter.line_segment(
                    [
                        p(ax + (bx - ax) * t0, ay + (by - ay) * t0),
                        p(ax + (bx - ax) * t1, ay + (by - ay) * t1),
                    ],
                    st,
                );
            }
        };
        seg(x1, y1, x2, y1);
        seg(x2, y1, x2, y2);
        seg(x2, y2, x1, y2);
        seg(x1, y2, x1, y1);
    };
    // 内部点阵：模拟截图里的方格点。
    let dots = |st: egui::Stroke| {
        for gx in [8.0_f32, 12.0, 16.0] {
            for gy in [8.0_f32, 12.0, 16.0] {
                painter.circle_filled(p(gx, gy), 0.9 * s, st.color);
            }
        }
    };

    match glyph {
        "↶" => {
            // RemixIcon arrow-go-back-line：左向箭头 + 回环折线。
            path(&[(8.4, 2.5), (2.0, 6.0), (8.4, 9.5)], stroke);
            path(&[(4.0, 7.0), (13.0, 7.0)], stroke);
            path(
                &[
                    (13.0, 7.0),
                    (16.3, 7.0),
                    (19.0, 9.7),
                    (19.0, 13.0),
                    (16.3, 16.0),
                    (13.0, 19.0),
                    (4.0, 19.0),
                ],
                stroke,
            );
        }
        "↷" => {
            // RemixIcon arrow-go-forward-line：右向箭头 + 反向回环折线。
            path(&[(15.6, 2.5), (22.0, 6.0), (15.6, 9.5)], stroke);
            path(&[(20.0, 7.0), (11.0, 7.0)], stroke);
            path(
                &[
                    (11.0, 7.0),
                    (7.7, 7.0),
                    (5.0, 9.7),
                    (5.0, 13.0),
                    (7.7, 16.0),
                    (11.0, 19.0),
                    (20.0, 19.0),
                ],
                stroke,
            );
        }
        "⧉" => {
            // Tabler copy。
            rect_stroke(7.0, 9.7, 20.7, 20.0, stroke);
            path(
                &[
                    (4.0, 16.7),
                    (3.0, 15.7),
                    (3.0, 6.0),
                    (4.0, 5.0),
                    (14.0, 5.0),
                    (15.0, 6.0),
                ],
                stroke,
            );
        }
        "▣" => {
            // Tabler copy-check。
            rect_stroke(7.0, 9.7, 20.7, 20.0, stroke);
            path(
                &[
                    (4.0, 16.7),
                    (3.0, 15.7),
                    (3.0, 6.0),
                    (4.0, 5.0),
                    (14.0, 5.0),
                    (15.0, 6.0),
                ],
                stroke,
            );
            path(&[(11.0, 14.0), (13.0, 16.0), (17.0, 12.0)], stroke);
        }
        "◫" => {
            rect_stroke(7.0, 5.0, 20.0, 17.0, stroke);
            rect_stroke(3.0, 9.0, 16.0, 21.0, stroke);
        }
        // 选择菜单图标：统一「虚线框 + 内部语义」风格，对齐参考图。
        "选全部" => {
            dashed_rect(5.0, 4.0, 19.0, 20.0, stroke_thin);
            dots(stroke);
        }
        "选连线" => {
            dashed_rect(5.0, 4.0, 19.0, 20.0, stroke_thin);
            path(&[(7.0, 15.0), (12.0, 9.0), (17.0, 15.0)], stroke);
            line(7.0, 15.0, 17.0, 15.0, stroke_thin);
        }
        "选形状" => {
            dashed_rect(5.0, 4.0, 19.0, 20.0, stroke_thin);
            rect_stroke(9.0, 9.0, 15.0, 15.0, stroke);
        }
        "选文本" => {
            dashed_rect(5.0, 4.0, 19.0, 20.0, stroke_thin);
            line(8.0, 9.0, 16.0, 9.0, stroke);
            line(12.0, 9.0, 12.0, 16.0, stroke);
            line(10.0, 16.0, 14.0, 16.0, stroke_thin);
        }
        // 形状菜单图标：对齐截图里的 24x24 线性图标。
        "形矩形" => {
            rect_stroke(6.0, 5.0, 18.0, 19.0, stroke);
        }
        "形椭圆" => {
            circle(12.0, 12.0, 7.0, stroke);
        }
        "形线条" => {
            path(&[(6.0, 18.0), (18.0, 6.0)], stroke);
            circle(6.0, 18.0, 1.2, stroke_thin);
            circle(18.0, 6.0, 1.2, stroke_thin);
        }
        "形贝塞尔" => {
            path(
                &[(5.0, 18.0), (9.0, 7.0), (15.0, 17.0), (19.0, 6.0)],
                stroke,
            );
            circle(5.0, 18.0, 1.4, stroke_thin);
            circle(19.0, 6.0, 1.4, stroke_thin);
        }
        // 文本菜单图标：虚线框 + 尺寸语义。
        // 固定尺寸：虚线框右下角保留一个实心调节手柄（框不随文字变）。
        "文本固定" => {
            dashed_rect(4.0, 4.0, 18.0, 18.0, stroke_thin);
            line(7.0, 9.0, 15.0, 9.0, stroke);
            line(7.0, 12.0, 13.0, 12.0, stroke);
            painter.rect_filled(
                egui::Rect::from_center_size(p(18.0, 18.0), egui::vec2(3.6 * s, 3.6 * s)),
                0.0,
                color,
            );
        }
        // 层级/位置图标：顶部横条 + 向上箭头 + 圆角矩形（对齐参考图手绘）。
        "位置" | "置于顶层" => {
            let bold = egui::Stroke::new(2.4 * s / 1.6, color);
            painter.line_segment([p(3.5, 4.0), p(20.5, 4.0)], bold);
            rect_stroke(5.5, 14.0, 18.5, 20.5, stroke);
            line(12.0, 14.0, 12.0, 7.5, stroke);
            path(&[(9.0, 10.5), (12.0, 7.5), (15.0, 10.5)], stroke);
        }
        // 置于底层：圆角矩形在上，向下箭头，底部横条。
        "置于底层" => {
            let bold = egui::Stroke::new(2.4 * s / 1.6, color);
            rect_stroke(5.5, 4.0, 18.5, 10.5, stroke);
            line(12.0, 10.5, 12.0, 16.8, stroke);
            path(&[(9.0, 13.8), (12.0, 16.8), (15.0, 13.8)], stroke);
            painter.line_segment([p(3.5, 20.5), p(20.5, 20.5)], bold);
        }
        // 上移一层：向上箭头 + 下方开口盒子。
        "上移一层" => {
            line(12.0, 13.5, 12.0, 4.8, stroke);
            path(&[(8.5, 8.3), (12.0, 4.8), (15.5, 8.3)], stroke);
            path(
                &[(5.0, 13.5), (5.0, 19.5), (19.0, 19.5), (19.0, 13.5)],
                stroke,
            );
        }
        // 下移一层：上方开口盒子 + 向下箭头。
        "下移一层" => {
            path(
                &[(5.0, 4.5), (5.0, 10.5), (19.0, 10.5), (19.0, 4.5)],
                stroke,
            );
            line(12.0, 10.5, 12.0, 19.2, stroke);
            path(&[(8.5, 15.7), (12.0, 19.2), (15.5, 15.7)], stroke);
        }
        // 菜单右上角图钉。
        "图钉" => {
            painter.circle_filled(p(15.8, 8.2), 2.9 * s, color);
            path(
                &[(13.7, 10.7), (8.2, 16.2), (9.8, 17.8), (15.3, 12.3)],
                stroke,
            );
            line(8.6, 16.6, 5.8, 19.4, stroke);
        }
        // 适应文字：虚线框 + 四边向内的收缩箭头（框贴合文字内容）。
        "文本适应" => {
            dashed_rect(3.0, 3.0, 21.0, 21.0, stroke_thin);
            path(&[(12.0, 6.0), (12.0, 10.0)], stroke);
            path(&[(10.0, 8.0), (12.0, 6.0), (14.0, 8.0)], stroke);
            path(&[(12.0, 18.0), (12.0, 14.0)], stroke);
            path(&[(10.0, 16.0), (12.0, 18.0), (14.0, 16.0)], stroke);
            path(&[(6.0, 12.0), (10.0, 12.0)], stroke);
            path(&[(8.0, 10.0), (6.0, 12.0), (8.0, 14.0)], stroke);
            path(&[(18.0, 12.0), (14.0, 12.0)], stroke);
            path(&[(16.0, 10.0), (18.0, 12.0), (16.0, 14.0)], stroke);
        }
        "⊘" => {
            rect_stroke(7.0, 5.0, 20.0, 17.0, stroke);
            rect_stroke(3.0, 9.0, 16.0, 21.0, stroke);
            line(4.0, 4.0, 20.0, 20.0, stroke);
        }
        "▢" => rect_stroke(4.0, 4.0, 20.0, 20.0, stroke),
        "▤" => {
            path(&[(13.0, 20.0), (20.0, 13.0)], stroke);
            path(
                &[
                    (13.0, 20.0),
                    (13.0, 14.0),
                    (14.0, 13.0),
                    (20.0, 13.0),
                    (20.0, 6.0),
                    (19.0, 5.0),
                    (7.0, 5.0),
                    (6.0, 6.0),
                    (6.0, 18.0),
                    (7.0, 19.0),
                    (13.0, 19.0),
                ],
                stroke,
            );
        }
        "树" => {
            rect_stroke(9.0, 3.0, 15.0, 8.0, stroke);
            rect_stroke(3.0, 17.0, 9.0, 22.0, stroke);
            rect_stroke(15.0, 17.0, 21.0, 22.0, stroke);
            path(&[(12.0, 8.0), (12.0, 13.0)], stroke);
            path(
                &[(6.0, 17.0), (6.0, 15.0), (18.0, 15.0), (18.0, 17.0)],
                stroke,
            );
            line(12.0, 13.0, 12.0, 15.0, stroke);
        }
        "力" => {
            rect_stroke(4.0, 4.0, 20.0, 20.0, stroke);
            path(
                &[
                    (7.0, 14.0),
                    (10.0, 11.0),
                    (12.0, 13.0),
                    (15.0, 10.0),
                    (17.0, 12.0),
                ],
                stroke,
            );
            circle(7.0, 14.0, 1.1, stroke_thin);
            circle(17.0, 12.0, 1.1, stroke_thin);
        }
        "▨" => {
            rect_stroke(4.0, 4.0, 20.0, 20.0, stroke);
            line(4.0, 10.0, 20.0, 10.0, stroke_thin);
            line(10.0, 4.0, 10.0, 20.0, stroke_thin);
        }
        "✓" => path(&[(4.0, 12.0), (10.0, 18.0), (20.0, 6.0)], stroke),
        "▦" => {
            for x in [4.0, 9.0, 14.0, 19.0] {
                line(x, 4.0, x, 20.0, stroke_thin);
            }
            for y in [4.0, 9.0, 14.0, 19.0] {
                line(4.0, y, 20.0, y, stroke_thin);
            }
        }
        "◉" => {
            rect_stroke(4.0, 5.0, 20.0, 19.0, stroke);
            rect_stroke(9.0, 9.0, 19.0, 17.0, stroke_thin);
            circle(16.0, 13.0, 1.2, stroke);
        }
        "取" => {
            circle(9.0, 9.0, 3.2, stroke);
            path(
                &[
                    (11.5, 11.5),
                    (19.0, 19.0),
                    (16.0, 19.0),
                    (16.0, 16.0),
                    (13.0, 16.0),
                    (13.0, 13.0),
                ],
                stroke,
            );
        }
        "刷" => {
            rect_stroke(5.0, 10.0, 14.0, 19.0, stroke);
            path(
                &[(14.0, 10.0), (18.0, 6.0), (20.0, 8.0), (16.0, 12.0)],
                stroke,
            );
            line(5.0, 19.0, 14.0, 19.0, stroke_thin);
        }
        "清" => {
            path(
                &[(4.0, 15.0), (12.0, 7.0), (20.0, 15.0), (12.0, 23.0)],
                stroke,
            );
            line(12.0, 7.0, 20.0, 15.0, stroke_thin);
        }
        "库" => {
            rect_stroke(4.0, 4.0, 9.0, 20.0, stroke);
            rect_stroke(10.0, 4.0, 15.0, 20.0, stroke);
            path(
                &[(16.0, 5.0), (20.0, 6.0), (18.0, 19.0), (15.0, 18.0)],
                stroke,
            );
        }
        "S" | "P" | "M" | "»" => {
            path(
                &[
                    (6.0, 3.0),
                    (15.0, 3.0),
                    (18.0, 6.0),
                    (18.0, 21.0),
                    (6.0, 21.0),
                    (6.0, 3.0),
                ],
                stroke,
            );
            painter.text(
                p(12.0, 13.0),
                egui::Align2::CENTER_CENTER,
                glyph,
                egui::FontId::proportional(10.0 * s),
                color,
            );
        }
        "</>" | "∑" | "链" | "模" | "▧" | "≋" | "▥" | "数" | "评" | "水" | "时" | "地" | "页" =>
        {
            painter.text(
                p(12.0, 12.0),
                egui::Align2::CENTER_CENTER,
                glyph,
                egui::FontId::proportional(12.0 * s),
                color,
            );
        }
        _ => circle(12.0, 12.0, 6.0, stroke),
    }
}
