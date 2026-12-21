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
    // 对齐 / 分布图标共用的实心横条与竖条（截图里是粗短条 + 细基准线）。
    let bar_h = |x1: f32, x2: f32, yc: f32| {
        painter.rect_filled(
            egui::Rect::from_two_pos(p(x1, yc - 1.5), p(x2, yc + 1.5)),
            0.6 * s,
            color,
        );
    };
    let bar_v = |xc: f32, y1: f32, y2: f32| {
        painter.rect_filled(
            egui::Rect::from_two_pos(p(xc - 1.5, y1), p(xc + 1.5, y2)),
            0.6 * s,
            color,
        );
    };

    match glyph {
        "theme-color" => {
            // 颜色：色板 + 三个色点。
            circle(12.0, 12.0, 8.2, stroke);
            for (x, y) in [
                (8.2, 9.0),
                (12.0, 7.6),
                (15.8, 9.0),
                (9.2, 14.2),
                (14.8, 14.6),
            ] {
                painter.circle_filled(p(x, y), 1.5 * s, color);
            }
        }
        "theme-line" => {
            // 连接线：S 形曲线 + 箭头。
            path(
                &[
                    (4.4, 17.2),
                    (8.0, 17.2),
                    (9.8, 14.8),
                    (10.8, 11.6),
                    (12.6, 8.4),
                    (15.0, 6.8),
                    (19.4, 6.8),
                ],
                stroke,
            );
            path(&[(16.8, 4.2), (19.6, 6.8), (16.8, 9.4)], stroke_thin);
            painter.circle_filled(p(4.4, 17.2), 1.8 * s, color);
        }
        "theme-text" => {
            // 文本：带衬线的大写 T。
            line(5.0, 5.6, 19.0, 5.6, stroke);
            line(7.2, 5.6, 7.2, 8.4, stroke_thin);
            line(16.8, 5.6, 16.8, 8.4, stroke_thin);
            line(12.0, 5.6, 12.0, 18.4, stroke);
            line(8.6, 18.4, 15.4, 18.4, stroke_thin);
        }
        "jump" => {
            // 跳线样式：竖线穿过横线，横线在交点处拱起一个小弧跨过。
            line(12.0, 4.0, 12.0, 20.0, stroke_thin);
            line(3.0, 15.0, 8.6, 15.0, stroke);
            let mut prev = p(8.6, 15.0);
            for i in 1..=12 {
                let t = i as f32 / 12.0;
                let a = (1.0 - t) * (1.0 - t);
                let b = 2.0 * (1.0 - t) * t;
                let c = t * t;
                let x = a * 8.6 + b * 12.0 + c * 15.4;
                let y = a * 15.0 + b * 6.2 + c * 15.0;
                let cur = p(x, y);
                painter.line_segment([prev, cur], stroke);
                prev = cur;
            }
            line(15.4, 15.0, 21.0, 15.0, stroke);
        }
        "beautify" => {
            // 一键美化：斜向魔法棒 + 三颗四角星。
            path(
                &[
                    (6.2, 17.8),
                    (14.8, 6.8),
                    (18.0, 9.3),
                    (9.4, 20.3),
                    (6.2, 17.8),
                ],
                stroke,
            );
            line(9.6, 10.0, 15.0, 14.2, stroke_thin);
            line(16.4, 3.6, 16.4, 7.4, stroke_thin);
            line(14.5, 5.5, 18.3, 5.5, stroke_thin);
            line(20.0, 10.6, 20.0, 14.0, stroke_thin);
            line(18.3, 12.3, 21.7, 12.3, stroke_thin);
            line(4.2, 8.4, 4.2, 11.4, stroke_thin);
            line(2.7, 9.9, 5.7, 9.9, stroke_thin);
        }
        "quick-layout" => {
            // 一键调整布局：圆角方框内上下两支反向箭头。
            rect_stroke(3.2, 5.2, 20.8, 18.8, stroke);
            line(6.6, 9.4, 17.2, 9.4, stroke_thin);
            path(&[(8.8, 7.4), (6.6, 9.4), (8.8, 11.4)], stroke_thin);
            line(17.4, 14.6, 6.8, 14.6, stroke_thin);
            path(&[(15.2, 12.6), (17.4, 14.6), (15.2, 16.6)], stroke_thin);
        }
        "replace-color" => {
            // 批量替换颜色：两段循环箭头 + 中心 2×2 色点。
            let cx = 12.0_f32;
            let cy = 12.0_f32;
            let r = 6.8_f32;
            let arc = |a0: f32, a1: f32| -> Vec<egui::Pos2> {
                let mut pts = Vec::new();
                let steps = 14;
                for i in 0..=steps {
                    let t = i as f32 / steps as f32;
                    let a = a0 + (a1 - a0) * t;
                    pts.push(p(cx + r * a.cos(), cy + r * a.sin()));
                }
                pts
            };
            use std::f32::consts::PI;
            painter.add(egui::Shape::line(arc(-PI * 0.95, -PI * 0.10), stroke));
            painter.add(egui::Shape::line(arc(PI * 0.05, PI * 0.90), stroke));
            // 箭头：上弧右端朝下，下弧左端朝上。
            path(&[(16.8, 7.4), (19.3, 11.5), (15.2, 12.0)], stroke);
            path(&[(7.2, 16.6), (4.7, 12.5), (8.8, 12.0)], stroke);
            for (dx, dy) in [(-1.7_f32, -1.7_f32), (1.7, -1.7), (-1.7, 1.7), (1.7, 1.7)] {
                painter.circle_filled(p(cx + dx, cy + dy), 1.15 * s, color);
            }
        }
        "tidy" => {
            // 一键整理：外框 + 右下角魔法棒与小星。
            rect_stroke(3.4, 3.6, 17.2, 17.4, stroke);
            line(6.2, 16.4, 14.2, 8.4, stroke_thin);
            line(13.8, 12.0, 16.2, 14.2, stroke_thin);
            line(18.4, 5.2, 18.4, 8.6, stroke_thin);
            line(16.9, 6.9, 20.0, 6.9, stroke_thin);
            line(21.0, 12.0, 21.0, 14.6, stroke_thin);
            line(19.7, 13.3, 22.3, 13.3, stroke_thin);
        }
        "vertical-text" => {
            // 竖排文本：大写 T + 右侧向下箭头。
            line(5.2, 5.4, 13.4, 5.4, stroke);
            line(9.3, 5.4, 9.3, 17.8, stroke);
            line(7.2, 17.8, 11.4, 17.8, stroke_thin);
            line(17.4, 6.0, 17.4, 17.8, stroke);
            path(&[(15.1, 15.2), (17.4, 17.9), (19.7, 15.2)], stroke);
        }
        "annotation" => {
            // 注释：斜向铅笔（手绘轮廓）+ 右下短横线 + 底部通栏长横线。
            path(
                &[
                    (7.2, 15.4),
                    (15.0, 5.4),
                    (18.4, 8.2),
                    (10.6, 18.2),
                    (5.6, 19.2),
                    (7.2, 15.4),
                ],
                stroke,
            );
            line(9.0, 16.2, 16.4, 7.6, stroke_thin);
            line(13.0, 14.6, 19.2, 14.6, stroke);
            line(5.0, 19.6, 19.0, 19.6, stroke);
        }
        "vector-text" => {
            // 矢量文本：空心大写字母 A，笔画轮廓 + 内部三角孔，和截图一致。
            path(
                &[
                    (5.4, 20.0),
                    (10.1, 4.0),
                    (13.9, 4.0),
                    (18.6, 20.0),
                    (15.4, 20.0),
                    (14.5, 17.1),
                    (9.5, 17.1),
                    (8.6, 20.0),
                    (5.4, 20.0),
                ],
                stroke,
            );
            path(
                &[(10.5, 14.1), (13.5, 14.1), (12.0, 9.1), (10.5, 14.1)],
                stroke_thin,
            );
        }
        "timeline" => {
            // 时间线：左侧竖向时间轴 + 三枚菱形节点，右侧三条横向条目。
            // 坐标基于 24×24 画布，与截图里的「纵轴 + 三行」图标一致。
            line(7.0, 2.8, 7.0, 21.2, stroke_thin);
            for yc in [6.2_f32, 12.0, 17.8] {
                // 节点：上下尖的菱形，用四条短线手绘。
                path(
                    &[
                        (7.0, yc - 2.6),
                        (9.3, yc),
                        (7.0, yc + 2.6),
                        (4.7, yc),
                        (7.0, yc - 2.6),
                    ],
                    stroke_thin,
                );
                // 右侧横条：圆角感粗线，三条等长，与节点同一水平线。
                painter.line_segment(
                    [p(11.0, yc), p(20.5, yc)],
                    egui::Stroke::new(2.6 * s / 1.6, color),
                );
            }
        }
        "canvas-size" => {
            // 画布大小：页面矩形 + 对角缩放箭头 + 右下角尺寸角标。
            rect_stroke(4.0, 4.0, 20.0, 20.0, stroke_thin);
            line(4.0, 8.6, 20.0, 8.6, stroke_thin);
            line(9.4, 16.6, 15.6, 11.0, stroke);
            path(&[(12.0, 10.8), (15.6, 11.0), (15.4, 14.6)], stroke);
            path(&[(13.0, 16.8), (9.4, 16.6), (9.6, 13.0)], stroke);
        }
        "canvas-bg" => {
            // 背景颜色：圆角色板方块（半填充）+ 左上角小色滴。
            rect_stroke(4.0, 6.0, 20.0, 20.0, stroke);
            path(
                &[(4.0, 20.0), (11.0, 13.0), (16.4, 18.4), (14.8, 20.0)],
                stroke_thin,
            );
            painter.add(egui::Shape::convex_polygon(
                vec![p(5.6, 19.4), p(11.0, 14.2), p(15.0, 18.4), p(13.6, 19.4)],
                color.gamma_multiply(0.55),
                egui::Stroke::NONE,
            ));
            circle(8.0, 4.6, 2.2, stroke_thin);
        }
        "canvas-grid" => {
            // 显示网格：圆角外框 + 2×2 细网格线。
            rect_stroke(3.6, 3.6, 20.4, 20.4, stroke);
            line(9.2, 3.6, 9.2, 20.4, stroke_thin);
            line(14.8, 3.6, 14.8, 20.4, stroke_thin);
            line(3.6, 9.2, 20.4, 9.2, stroke_thin);
            line(3.6, 14.8, 20.4, 14.8, stroke_thin);
        }
        "canvas-grid-size" => {
            // 网格大小：外框里的网格 + 底部间距双向箭头。
            rect_stroke(3.6, 3.6, 20.4, 17.0, stroke_thin);
            line(3.6, 8.2, 20.4, 8.2, stroke_thin);
            line(3.6, 12.6, 20.4, 12.6, stroke_thin);
            line(9.4, 3.6, 9.4, 17.0, stroke_thin);
            line(14.6, 3.6, 14.6, 17.0, stroke_thin);
            line(6.4, 20.4, 17.6, 20.4, stroke);
            path(&[(8.6, 18.6), (6.2, 20.4), (8.6, 22.2)], stroke_thin);
            path(&[(15.4, 18.6), (17.8, 20.4), (15.4, 22.2)], stroke_thin);
        }
        "canvas-cross" => {
            // 显示跨线：横线在竖线处拱起跨过，左下角一枚小圆点。
            line(12.0, 4.2, 12.0, 19.6, stroke_thin);
            line(3.4, 15.4, 8.6, 15.4, stroke);
            let mut prev = p(8.6, 15.4);
            for i in 1..=12 {
                let t = i as f32 / 12.0;
                let a = (1.0 - t) * (1.0 - t);
                let b = 2.0 * (1.0 - t) * t;
                let c = t * t;
                let x = a * 8.6 + b * 12.0 + c * 15.4;
                let y = a * 15.4 + b * 6.6 + c * 15.4;
                let cur = p(x, y);
                painter.line_segment([prev, cur], stroke);
                prev = cur;
            }
            line(15.4, 15.4, 20.6, 15.4, stroke);
            painter.circle_filled(p(5.2, 9.6), 1.5 * s, color);
        }
        "canvas-print" => {
            // 显示打印分隔线：页面外框 + 纵横虚线分页。
            rect_stroke(3.6, 3.6, 20.4, 20.4, stroke);
            let dash_v = |x: f32| {
                let mut y = 4.4_f32;
                while y < 20.0 {
                    line(x, y, x, (y + 2.0).min(20.0), stroke_thin);
                    y += 3.4;
                }
            };
            let dash_h = |y: f32| {
                let mut x = 4.4_f32;
                while x < 20.0 {
                    line(x, y, (x + 2.0).min(20.0), y, stroke_thin);
                    x += 3.4;
                }
            };
            dash_v(12.0);
            dash_h(12.0);
        }
        "canvas-watermark" => {
            // 水印设置：外框里压着两道斜向水印条纹 + 一枚小菱形。
            rect_stroke(3.6, 3.6, 20.4, 20.4, stroke_thin);
            line(6.2, 17.2, 15.2, 8.2, stroke);
            line(10.6, 18.6, 18.6, 10.6, stroke_thin);
            path(
                &[
                    (13.4, 5.2),
                    (15.4, 7.2),
                    (13.4, 9.2),
                    (11.4, 7.2),
                    (13.4, 5.2),
                ],
                stroke_thin,
            );
        }
        "canvas-palette" => {
            // 风格配色：调色盘（带缺口的圆）+ 三枚颜色点。
            let cx = 12.0_f32;
            let cy = 12.0_f32;
            let r = 8.2_f32;
            let mut pts = Vec::new();
            let steps = 28;
            for i in 0..=steps {
                let t = i as f32 / steps as f32;
                let a = -0.55 + t * (std::f32::consts::TAU - 0.85);
                pts.push(p(cx + r * a.sin(), cy - r * a.cos()));
            }
            painter.add(egui::Shape::line(pts, stroke));
            for (dx, dy) in [(-3.4_f32, -2.0), (0.6, -3.8), (4.0, -0.6)] {
                painter.circle_filled(p(cx + dx, cy + dy), 1.5 * s, color);
            }
            circle(cx - 3.8, cy + 3.0, 1.5, stroke_thin);
        }
        "exp-image" | "exp-hd-image" => {
            // 图片类（PNG/JPG/高清PNG）：圆角相框 + 山形折线 + 太阳。
            rect_stroke(3.4, 4.2, 20.6, 19.8, stroke);
            path(
                &[
                    (4.6, 18.2),
                    (9.6, 12.6),
                    (13.2, 16.0),
                    (16.2, 13.0),
                    (19.6, 17.6),
                ],
                stroke_thin,
            );
            circle(15.6, 8.4, 1.8, stroke_thin);
            if glyph == "exp-hd-image" {
                line(6.0, 8.0, 6.0, 10.2, stroke_thin);
                line(6.0, 10.2, 8.0, 10.2, stroke_thin);
                line(8.0, 8.0, 8.0, 10.2, stroke_thin);
            }
        }
        "exp-pos" => {
            // POS 文件：圆角文件框 + 两个圆环。
            rect_stroke(3.6, 4.2, 20.4, 19.8, stroke);
            circle(9.0, 12.0, 2.2, stroke_thin);
            circle(15.0, 12.0, 2.2, stroke_thin);
        }
        "exp-visio" => {
            // VISIO 文件：文件框 + 大写 V。
            rect_stroke(3.6, 4.2, 20.4, 19.8, stroke);
            path(&[(8.0, 9.0), (12.0, 16.0), (16.0, 9.0)], stroke);
        }
        "exp-word" => {
            // Word：文件框 + 锯齿 W。
            rect_stroke(3.6, 4.2, 20.4, 19.8, stroke_thin);
            path(
                &[
                    (6.4, 9.4),
                    (8.4, 15.4),
                    (12.0, 10.2),
                    (15.6, 15.4),
                    (17.6, 9.4),
                ],
                stroke,
            );
        }
        "exp-ppt" => {
            // PPT：文件框 + 大写 P。
            rect_stroke(3.6, 4.2, 20.4, 19.8, stroke_thin);
            line(9.2, 16.4, 9.2, 7.8, stroke);
            path(
                &[
                    (9.2, 7.8),
                    (14.4, 7.8),
                    (15.8, 9.4),
                    (15.8, 11.2),
                    (14.4, 12.8),
                    (9.2, 12.8),
                ],
                stroke,
            );
        }
        "exp-html" => {
            // HTML：文件框 + 尖括号。
            rect_stroke(3.6, 4.2, 20.4, 19.8, stroke_thin);
            path(&[(10.0, 9.2), (6.6, 12.2), (10.0, 15.2)], stroke);
            path(&[(14.0, 9.2), (17.4, 12.2), (14.0, 15.2)], stroke);
        }
        "exp-pdf" => {
            // 高清 PDF：文件框 + 小三角 + 底座。
            rect_stroke(3.6, 4.2, 20.4, 19.8, stroke_thin);
            path(
                &[(12.4, 8.8), (15.0, 14.2), (9.8, 14.2), (12.4, 8.8)],
                stroke,
            );
            line(7.4, 16.6, 16.6, 16.6, stroke_thin);
        }
        "exp-svg" => {
            // SVG：圆角方框 + 贝塞尔曲线与控制点。
            rect_stroke(3.6, 4.2, 20.4, 19.8, stroke_thin);
            path(
                &[(6.2, 16.0), (9.4, 8.8), (14.6, 15.2), (17.8, 8.6)],
                stroke,
            );
            for (x, y) in [(6.2_f32, 16.0_f32), (17.8, 8.6)] {
                painter.circle_filled(p(x, y), 1.5 * s, color);
            }
        }
        "exp-selection" => {
            // 导出所选图形：虚线选框 + 内部小图片。
            dashed_rect(3.4, 4.2, 20.6, 19.8, stroke_thin);
            rect_stroke(7.2, 8.0, 16.8, 16.0, stroke);
            path(
                &[
                    (7.8, 15.2),
                    (10.8, 11.6),
                    (13.2, 14.0),
                    (15.0, 12.2),
                    (16.2, 14.6),
                ],
                stroke_thin,
            );
        }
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
        // 组合：四角带控制点的选中框 + 两个重叠的圆角方块。
        "组合" => {
            rect_stroke(4.0, 4.0, 20.0, 20.0, stroke_thin);
            for (hx, hy) in [(4.0, 4.0), (20.0, 4.0), (4.0, 20.0), (20.0, 20.0)] {
                painter.rect_filled(
                    egui::Rect::from_center_size(p(hx, hy), egui::vec2(2.4 * s, 2.4 * s)),
                    0.0,
                    color,
                );
            }
            rect_stroke(6.8, 6.8, 14.6, 14.6, stroke);
            rect_stroke(10.2, 10.2, 17.6, 17.6, stroke);
        }
        // 取消组合：四角控制点（虚线框式角标）+ 两个分离的方块。
        "取消组合" => {
            path(&[(4.5, 8.0), (4.5, 4.5), (8.0, 4.5)], stroke_thin);
            path(&[(16.0, 4.5), (19.5, 4.5), (19.5, 8.0)], stroke_thin);
            path(&[(19.5, 16.0), (19.5, 19.5), (16.0, 19.5)], stroke_thin);
            path(&[(8.0, 19.5), (4.5, 19.5), (4.5, 16.0)], stroke_thin);
            for (hx, hy) in [(4.5, 4.5), (19.5, 4.5), (4.5, 19.5), (19.5, 19.5)] {
                painter.rect_filled(
                    egui::Rect::from_center_size(p(hx, hy), egui::vec2(2.2 * s, 2.2 * s)),
                    0.0,
                    color,
                );
            }
            rect_stroke(7.0, 7.0, 11.4, 11.4, stroke);
            rect_stroke(12.8, 12.8, 17.2, 17.2, stroke);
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
        // 旋转 / 顺时针旋转：左下圆角方块 + 顶部向右绕下的顺时针弧形箭头。
        "旋转" | "顺时针旋转" => {
            rect_stroke(4.0, 8.0, 15.0, 20.0, stroke);
            path(
                &[
                    (8.8, 8.0),
                    (8.8, 6.0),
                    (10.6, 4.6),
                    (13.6, 4.2),
                    (16.5, 5.2),
                    (18.8, 7.2),
                    (20.2, 10.0),
                    (20.4, 12.4),
                ],
                stroke,
            );
            path(&[(18.4, 10.8), (20.4, 13.6), (22.0, 10.6)], stroke);
        }
        // 逆时针旋转：右下圆角方块 + 顶部向左绕下的逆时针弧形箭头。
        "逆时针旋转" => {
            let mx = |x: f32| 24.0 - x;
            rect_stroke(mx(15.0), 8.0, mx(4.0), 20.0, stroke);
            path(
                &[
                    (mx(8.8), 8.0),
                    (mx(8.8), 6.0),
                    (mx(10.6), 4.6),
                    (mx(13.6), 4.2),
                    (mx(16.5), 5.2),
                    (mx(18.8), 7.2),
                    (mx(20.2), 10.0),
                    (mx(20.4), 12.4),
                ],
                stroke,
            );
            path(
                &[(mx(18.4), 10.8), (mx(20.4), 13.6), (mx(22.0), 10.6)],
                stroke,
            );
        }
        // 回正：时钟圆环 + 指向 12 点方向的指针（表示回到 0°）。
        "回正" => {
            circle(12.0, 12.0, 8.0, stroke);
            line(12.0, 12.0, 12.0, 4.4, stroke);
        }
        // 自动调整角度：角尺弧线 + 自动吸附闪光。
        "自动调整角度" => {
            path(&[(4.0, 19.5), (20.0, 19.5)], stroke);
            path(&[(4.0, 19.5), (13.2, 6.5)], stroke);
            path(
                &[(13.6, 19.5), (12.6, 17.0), (11.0, 15.0), (9.4, 13.9)],
                stroke_thin,
            );
            let spark = |cx: f32, cy: f32, r: f32| {
                painter.line_segment([p(cx - r, cy), p(cx + r, cy)], stroke_thin);
                painter.line_segment([p(cx, cy - r), p(cx, cy + r)], stroke_thin);
            };
            spark(18.4, 7.2, 2.2);
            spark(21.2, 11.4, 1.3);
        }
        // 翻转 / 左右镜像：向上大三角形沿竖直中线分成左右两半（左深右浅）。
        "翻转" | "左右镜像" => {
            let soft = color.gamma_multiply(0.55);
            let tri = |pts: &[(f32, f32)], fill: egui::Color32| {
                painter.add(egui::Shape::convex_polygon(
                    pts.iter().map(|(x, y)| p(*x, *y)).collect(),
                    fill,
                    egui::Stroke::NONE,
                ));
            };
            tri(&[(11.1, 3.8), (3.2, 20.2), (11.1, 20.2)], color);
            tri(&[(12.9, 3.8), (12.9, 20.2), (20.8, 20.2)], soft);
        }
        // 上下镜像：向右大三角形沿水平中线分成上下两半（上深下浅）。
        "上下镜像" => {
            let soft = color.gamma_multiply(0.55);
            let tri = |pts: &[(f32, f32)], fill: egui::Color32| {
                painter.add(egui::Shape::convex_polygon(
                    pts.iter().map(|(x, y)| p(*x, *y)).collect(),
                    fill,
                    egui::Stroke::NONE,
                ));
            };
            tri(&[(4.0, 3.2), (20.5, 11.2), (4.0, 11.2)], color);
            tri(&[(4.0, 12.8), (20.5, 12.8), (4.0, 20.8)], soft);
        }
        // 对齐按钮 / 左对齐：左侧竖线 + 两条左对齐横条。
        "对齐" | "左对齐" => {
            bar_v(4.6, 3.6, 20.4);
            bar_h(7.2, 20.0, 7.6);
            bar_h(7.2, 15.8, 16.4);
        }
        // 垂直居中（CenterX）：中轴细线穿过两条水平居中横条。
        "垂直居中" => {
            line(12.0, 3.2, 12.0, 20.8, stroke_thin);
            bar_h(4.0, 20.0, 7.4);
            bar_h(7.2, 16.8, 16.6);
        }
        // 右对齐：两条横条右端贴齐右侧竖线。
        "右对齐" => {
            bar_v(19.4, 3.6, 20.4);
            bar_h(4.0, 16.8, 7.6);
            bar_h(8.2, 16.8, 16.4);
        }
        // 上对齐：顶部横线 + 两条上端贴齐的竖条。
        "上对齐" => {
            line(3.2, 4.4, 20.8, 4.4, stroke_thin);
            bar_v(8.0, 6.2, 20.0);
            bar_v(16.0, 6.2, 14.6);
        }
        // 水平居中（CenterY）：中轴细线穿过两条垂直居中竖条。
        "水平居中" => {
            line(3.2, 12.0, 20.8, 12.0, stroke_thin);
            bar_v(8.0, 4.0, 20.0);
            bar_v(16.0, 7.6, 16.4);
        }
        // 下对齐：底部横线 + 两条下端贴齐的竖条。
        "下对齐" => {
            line(3.2, 19.6, 20.8, 19.6, stroke_thin);
            bar_v(8.0, 4.0, 17.8);
            bar_v(16.0, 9.4, 17.8);
        }
        // —— 等距分布 8 个图标：粗条表示对象，细线表示等距基准 ——
        "等距-垂直-间隙" => {
            bar_h(5.0, 19.0, 5.6);
            line(4.0, 10.2, 20.0, 10.2, stroke_thin);
            line(4.0, 13.8, 20.0, 13.8, stroke_thin);
            bar_h(5.0, 19.0, 18.4);
        }
        "等距-垂直-上边" => {
            line(3.6, 4.8, 20.4, 4.8, stroke_thin);
            bar_h(5.0, 19.0, 7.4);
            line(3.6, 12.2, 20.4, 12.2, stroke_thin);
            bar_h(5.0, 19.0, 14.8);
        }
        "等距-垂直-中心" => {
            bar_h(5.0, 19.0, 7.0);
            line(3.4, 7.0, 20.6, 7.0, stroke_thin);
            bar_h(5.0, 19.0, 17.0);
            line(3.4, 17.0, 20.6, 17.0, stroke_thin);
        }
        "等距-垂直-下边" => {
            bar_h(5.0, 19.0, 5.8);
            line(3.6, 9.2, 20.4, 9.2, stroke_thin);
            bar_h(5.0, 19.0, 13.2);
            line(3.6, 16.6, 20.4, 16.6, stroke_thin);
        }
        "等距-水平-间隙" => {
            bar_v(5.6, 5.0, 19.0);
            line(10.2, 4.0, 10.2, 20.0, stroke_thin);
            line(13.8, 4.0, 13.8, 20.0, stroke_thin);
            bar_v(18.4, 5.0, 19.0);
        }
        "等距-水平-左边" => {
            line(4.8, 3.6, 4.8, 20.4, stroke_thin);
            bar_v(7.4, 5.0, 19.0);
            line(12.2, 3.6, 12.2, 20.4, stroke_thin);
            bar_v(14.8, 5.0, 19.0);
        }
        "等距-水平-中心" => {
            bar_v(7.0, 5.0, 19.0);
            line(7.0, 3.4, 7.0, 20.6, stroke_thin);
            bar_v(17.0, 5.0, 19.0);
            line(17.0, 3.4, 17.0, 20.6, stroke_thin);
        }
        "等距-水平-右边" => {
            bar_v(5.8, 5.0, 19.0);
            line(9.2, 3.6, 9.2, 20.4, stroke_thin);
            bar_v(13.2, 5.0, 19.0);
            line(16.6, 3.6, 16.6, 20.4, stroke_thin);
        }
        // 垂直间距：上下两个相向的括号 + 中间水平虚线。
        "垂直间距" => {
            path(
                &[(4.8, 9.6), (4.8, 7.0), (19.2, 7.0), (19.2, 9.6)],
                stroke_thin,
            );
            for (x1, x2) in [(8.0, 9.8), (11.1, 12.9), (14.2, 16.0)] {
                line(x1, 12.0, x2, 12.0, stroke_thin);
            }
            path(
                &[(4.8, 14.4), (4.8, 17.0), (19.2, 17.0), (19.2, 14.4)],
                stroke_thin,
            );
        }
        // 水平间距：左右两个相向的弧形括号 + 中间竖直虚线。
        "水平间距" => {
            path(
                &[(8.0, 4.2), (10.2, 6.4), (10.2, 17.6), (8.0, 19.8)],
                stroke_thin,
            );
            for (y1, y2) in [(8.0, 9.8), (11.1, 12.9), (14.2, 16.0)] {
                line(12.0, y1, 12.0, y2, stroke_thin);
            }
            path(
                &[(16.0, 4.2), (13.8, 6.4), (13.8, 17.6), (16.0, 19.8)],
                stroke_thin,
            );
        }
        // 大小按钮：矩形框 + 顶部横向尺寸线 + 右侧纵向尺寸线。
        "替换形状" => {
            // 左上小方框 + 右下小圆 + 两条弯箭头，表示互相替换形状。
            rect_stroke(4.0, 4.0, 11.5, 11.5, stroke_thin);
            circle(16.2, 16.2, 4.0, stroke_thin);
            path(&[(14.2, 4.4), (17.6, 4.8), (19.6, 7.4)], stroke_thin);
            line(17.4, 8.6, 19.6, 7.4, stroke_thin);
            line(20.8, 6.0, 19.6, 7.4, stroke_thin);
            path(&[(9.8, 19.6), (6.4, 19.2), (4.4, 16.6)], stroke_thin);
            line(6.6, 15.4, 4.4, 16.6, stroke_thin);
            line(3.2, 18.0, 4.4, 16.6, stroke_thin);
        }
        "锁定" => {
            // 手绘锁头：上方锁扣弧线 + 圆角矩形锁身 + 钥匙孔圆点。
            path(
                &[
                    (8.0, 11.0),
                    (8.0, 8.0),
                    (9.0, 6.2),
                    (12.0, 5.2),
                    (15.0, 6.2),
                    (16.0, 8.0),
                    (16.0, 11.0),
                ],
                stroke,
            );
            rect_stroke(5.0, 11.0, 19.0, 20.5, stroke);
            painter.circle_filled(p(12.0, 15.6), 1.2 * s, color);
            line(12.0, 16.4, 12.0, 18.0, stroke_thin);
        }
        "大小" => {
            let bold = egui::Stroke::new(2.2 * s / 1.6, color);
            rect_stroke(4.0, 8.0, 17.0, 20.5, stroke);
            painter.line_segment([p(4.0, 4.8), p(19.5, 4.8)], bold);
            painter.line_segment([p(19.8, 8.0), p(19.8, 20.5)], bold);
        }
        // 等宽：上下两个同宽矩形。
        "等宽" => {
            rect_stroke(4.5, 5.0, 19.5, 9.5, stroke_thin);
            rect_stroke(4.5, 14.5, 19.5, 19.5, stroke_thin);
        }
        // 等高：左右两个等高矩形。
        "等高" => {
            rect_stroke(4.0, 5.0, 10.0, 19.0, stroke_thin);
            rect_stroke(14.0, 5.0, 20.0, 19.0, stroke_thin);
        }
        // 等角度：一个角度符号（水平边 + 斜边 + 角度弧）。
        "等角度" => {
            path(&[(4.5, 19.5), (20.0, 19.5)], stroke_thin);
            path(&[(4.5, 19.5), (18.5, 5.5)], stroke_thin);
            path(
                &[(11.2, 19.5), (10.6, 16.3), (11.9, 14.2), (14.1, 12.9)],
                stroke_thin,
            );
        }
        // 等尺寸：左右两个同样大小的矩形。
        "等尺寸" => {
            rect_stroke(3.5, 6.5, 10.5, 17.5, stroke_thin);
            rect_stroke(13.5, 6.5, 20.5, 17.5, stroke_thin);
        }
        // 保持比例：两个相扣的链环。
        "保持比例" => {
            rect_stroke(3.0, 8.5, 13.5, 15.5, stroke_thin);
            rect_stroke(10.5, 8.5, 21.0, 15.5, stroke_thin);
            line(9.5, 12.0, 14.5, 12.0, stroke_thin);
        }
        // 解除比例：两个分开的链环。
        "解除比例" => {
            rect_stroke(2.5, 8.5, 10.5, 15.5, stroke_thin);
            rect_stroke(13.5, 8.5, 21.5, 15.5, stroke_thin);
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
