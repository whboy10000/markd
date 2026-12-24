//! Mermaid 工具条按钮。
//!
//! 按钮本体画编译期嵌入的 Mermaid 徽标与文字；点击后由 app 层打开独立的
//! Mermaid Studio 窗口（见 `studio.rs`），按钮本身不再承载弹窗。

use egui::{Align2, Color32, CornerRadius, FontId, Rect, Sense, Stroke, Ui, Vec2};
use markd_core_theme::theme::Theme;
use markd_ui_icons::icons::IconCache;

/// 按钮下半区的文字（与内容提示等下拉按钮同款，仅换图标与文案）。
pub const BUTTON_LABEL: &str = "Mermaid";
/// 按钮悬停提示。
pub const BUTTON_TOOLTIP: &str = "打开 Mermaid 工作室";
/// 按钮与工作室窗口共用的编译期嵌入图标（`assets/architecture-icons/favicon_bw.svg`）。
pub const MERMAID_ICON_KEY: &str = "arch:favicon-bw";

/// 按钮上半区徽标的绘制区域。
const BUTTON_LOGO_SIZE: Vec2 = Vec2::new(26.0, 22.0);

/// 点击 Mermaid 按钮后的结果。
///
/// 独立窗口的开关由 app 层的 `mermaid_dialog` 状态管理；这里只返回按钮自身
/// 的响应，调用方据 `response.clicked()` 打开窗口。
pub struct MermaidButtonResponse {
    pub response: egui::Response,
}

/// 画一个「图表」选项卡里的 Mermaid 按钮（无倒三角）。点击后由调用方打开独立窗口。
pub fn mermaid_button(
    ui: &mut Ui,
    _theme: &Theme,
    icons: &mut IconCache,
    button_size: Vec2,
) -> MermaidButtonResponse {
    let response = paint_button(ui, icons, button_size);
    MermaidButtonResponse { response }
}

/// 按钮本体：和 markd-ui 工具条按钮共用同一套视觉网格——圆角 11、悬停上浮 2pt、
/// 20pt 图标 + 6pt 间距 + 11pt 标签整体居中；颜色对齐参考页最新调色板。
fn paint_button(ui: &mut Ui, icons: &mut IconCache, size: Vec2) -> egui::Response {
    let dark = ui.visuals().dark_mode;
    let rgba = Color32::from_rgba_unmultiplied;
    let (tool_ink, tool_label, primary, hover_bg, hover_ring, hover_shadow) = if dark {
        (
            rgba(213, 220, 242, 255),
            rgba(166, 176, 203, 255),
            rgba(139, 147, 255, 255),
            rgba(35, 43, 70, 255),
            rgba(139, 147, 255, 97),
            rgba(0, 0, 0, 153),
        )
    } else {
        (
            rgba(59, 69, 96, 255),
            rgba(91, 102, 128, 255),
            rgba(99, 102, 241, 255),
            rgba(255, 255, 255, 255),
            rgba(99, 102, 241, 77),
            rgba(99, 102, 241, 105),
        )
    };
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    if ui.is_rect_visible(rect) {
        let hover_t = ui
            .ctx()
            .animate_bool_with_time(resp.id.with("hover"), resp.hovered(), 0.16);
        let draw_rect = rect.translate(Vec2::new(0.0, -2.0 * hover_t));
        let painter = ui.painter().clone();

        if hover_t > 0.01 {
            let mut shadow = egui::epaint::RectShape::filled(
                draw_rect.translate(Vec2::new(0.0, 3.5)).shrink(2.5),
                CornerRadius::same(11),
                hover_shadow.gamma_multiply(hover_t),
            );
            shadow.blur_width = 9.0;
            painter.add(egui::Shape::Rect(shadow));
        }
        let fill = if hover_t <= 0.0 {
            Color32::TRANSPARENT
        } else {
            let mix = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * hover_t).round() as u8;
            rgba(
                mix(0, hover_bg.r()),
                mix(0, hover_bg.g()),
                mix(0, hover_bg.b()),
                (hover_bg.a() as f32 * hover_t).round() as u8,
            )
        };
        painter.rect_filled(draw_rect, CornerRadius::same(11), fill);
        if hover_t > 0.01 {
            painter.rect_stroke(
                draw_rect.shrink(0.5),
                CornerRadius::same(11),
                Stroke::new(1.0, hover_ring.gamma_multiply(hover_t)),
                egui::StrokeKind::Inside,
            );
        }

        // 内容整体居中：21pt 图标区 + 6pt 间距 + 11pt 标签（与 markd-ui app/paint.rs 一致）。
        let icon_height = 21.0_f32;
        let label_size = 11.0_f32;
        let gap = 6.0_f32;
        let total = icon_height + gap + label_size;
        let top = draw_rect.center().y - total * 0.5;
        let icon_center = egui::pos2(draw_rect.center().x, top + icon_height * 0.5);
        let label_center = egui::pos2(
            draw_rect.center().x,
            top + icon_height + gap + label_size * 0.5,
        );
        let fg = if hover_t <= 0.0 {
            tool_ink
        } else {
            let mix = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * hover_t).round() as u8;
            rgba(
                mix(tool_ink.r(), primary.r()),
                mix(tool_ink.g(), primary.g()),
                mix(tool_ink.b(), primary.b()),
                255,
            )
        };
        let label_color = if hover_t <= 0.0 {
            tool_label
        } else {
            let mix = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * hover_t).round() as u8;
            rgba(
                mix(tool_label.r(), primary.r()),
                mix(tool_label.g(), primary.g()),
                mix(tool_label.b(), primary.b()),
                255,
            )
        };
        let icon_rect = Rect::from_center_size(icon_center, BUTTON_LOGO_SIZE);
        paint_mermaid_mark(ui, icons, icon_rect, fg);

        // 按钮下半区只居中显示文字，不画右侧倒三角（点击整块按钮打开工作室）。
        painter.text(
            label_center,
            Align2::CENTER_CENTER,
            BUTTON_LABEL,
            FontId::proportional(label_size),
            label_color,
        );
    }
    // 悬停提示由 app 层统一接入自定义工具条浮层（避免这里退回 egui 默认提示框）。
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// 在给定矩形内绘制 Mermaid 徽标（按钮、工作室标题栏共用）。
pub fn paint_mermaid_mark(ui: &Ui, icons: &mut IconCache, rect: Rect, fg: Color32) {
    let size = rect.width().max(rect.height());
    icons.paint_ui(ui, rect, MERMAID_ICON_KEY, size, fg);
}

/// 分类主题色：与图表自绘配色保持同一套柔和色系。
pub(crate) fn group_color(theme: &Theme, gi: usize) -> Color32 {
    let dark = theme.kind.is_dark();
    match gi % 5 {
        0 => theme.accent,
        1 => theme.link,
        2 => {
            if dark {
                Color32::from_rgb(196, 148, 224)
            } else {
                Color32::from_rgb(150, 94, 190)
            }
        }
        3 => {
            if dark {
                Color32::from_rgb(218, 164, 108)
            } else {
                Color32::from_rgb(198, 124, 48)
            }
        }
        _ => {
            if dark {
                Color32::from_rgb(104, 186, 142)
            } else {
                Color32::from_rgb(58, 150, 104)
            }
        }
    }
}

/// 分类图标：五组各一枚简洁线稿（流程节点 / 花括号 / 柱状图 / 看板列 / 语法树）。
pub(crate) fn paint_group_glyph(p: &egui::Painter, r: Rect, gi: usize, color: Color32) {
    let s = Stroke::new(1.5, color);
    let c = r.center();
    let w = r.width();
    let h = r.height();
    match gi % 5 {
        0 => {
            // 两个节点 + 箭头。
            let a = Rect::from_center_size(
                egui::pos2(c.x - w * 0.26, c.y - h * 0.24),
                Vec2::new(w * 0.30, h * 0.26),
            );
            let b = Rect::from_center_size(
                egui::pos2(c.x + w * 0.26, c.y + h * 0.26),
                Vec2::new(w * 0.30, h * 0.26),
            );
            p.rect_stroke(a, 2.0, s, egui::StrokeKind::Inside);
            p.rect_stroke(b, 2.0, s, egui::StrokeKind::Inside);
            p.line_segment(
                [
                    egui::pos2(a.right(), a.bottom()),
                    egui::pos2(b.left(), b.top()),
                ],
                s,
            );
        }
        1 => {
            // 花括号 { } + 中间横线。
            let lx = r.left() + w * 0.24;
            let rx = r.right() - w * 0.24;
            p.add(egui::Shape::line(
                vec![
                    egui::pos2(lx + 2.5, r.top()),
                    egui::pos2(lx, r.top() + 2.5),
                    egui::pos2(lx, c.y - 2.0),
                    egui::pos2(lx - 2.0, c.y),
                    egui::pos2(lx, c.y + 2.0),
                    egui::pos2(lx, r.bottom() - 2.5),
                    egui::pos2(lx + 2.5, r.bottom()),
                ],
                s,
            ));
            p.add(egui::Shape::line(
                vec![
                    egui::pos2(rx - 2.5, r.top()),
                    egui::pos2(rx, r.top() + 2.5),
                    egui::pos2(rx, c.y - 2.0),
                    egui::pos2(rx + 2.0, c.y),
                    egui::pos2(rx, c.y + 2.0),
                    egui::pos2(rx, r.bottom() - 2.5),
                    egui::pos2(rx - 2.5, r.bottom()),
                ],
                s,
            ));
            p.line_segment([egui::pos2(c.x - 2.5, c.y), egui::pos2(c.x + 2.5, c.y)], s);
        }
        2 => {
            // 三根柱子 + 基线。
            p.line_segment(
                [
                    egui::pos2(r.left(), r.bottom()),
                    egui::pos2(r.right(), r.bottom()),
                ],
                s,
            );
            for (i, k) in [0.42_f32, 0.72, 0.56].into_iter().enumerate() {
                let x = r.left() + w * (0.2 + i as f32 * 0.28);
                let top = r.bottom() - h * k;
                p.line_segment([egui::pos2(x, r.bottom()), egui::pos2(x, top)], s);
            }
        }
        3 => {
            // 三列看板 + 卡片。
            for i in 0..3 {
                let x = r.left() + i as f32 * w * 0.36;
                let col = Rect::from_min_size(egui::pos2(x, r.top()), Vec2::new(w * 0.28, h));
                p.rect_stroke(col, 2.0, s, egui::StrokeKind::Inside);
                let cy = r.top() + h * 0.28 + (i % 2) as f32 * h * 0.1;
                p.line_segment(
                    [egui::pos2(x + 2.0, cy), egui::pos2(x + w * 0.28 - 2.0, cy)],
                    s,
                );
            }
        }
        _ => {
            // 语法树：根 + 两条分支 + 三个叶节点。
            p.line_segment(
                [
                    egui::pos2(c.x, r.top()),
                    egui::pos2(c.x, r.top() + h * 0.35),
                ],
                s,
            );
            let y = r.top() + h * 0.35;
            p.line_segment(
                [
                    egui::pos2(r.left() + 2.0, y),
                    egui::pos2(r.right() - 2.0, y),
                ],
                s,
            );
            for x in [r.left() + 2.0, c.x, r.right() - 2.0] {
                p.line_segment([egui::pos2(x, y), egui::pos2(x, r.bottom() - 1.0)], s);
            }
        }
    }
}

/// 搜索框左侧的小放大镜 / 空状态图标。
pub(crate) fn paint_search_icon(p: &egui::Painter, r: Rect, color: Color32) {
    let c = r.center() + Vec2::new(-1.0, -1.0);
    let s = Stroke::new(1.4, color);
    p.circle_stroke(c, r.width() * 0.27, s);
    let a = c + Vec2::new(r.width() * 0.20, r.height() * 0.20);
    p.line_segment([a, a + Vec2::new(r.width() * 0.22, r.height() * 0.22)], s);
}
