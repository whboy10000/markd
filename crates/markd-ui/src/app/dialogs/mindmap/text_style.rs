use super::*;

/// 参考图里的字体色板：首行灰阶，其余 5 行彩色，每行 8 个。
pub(crate) const MIND_TEXT_COLORS: [[u32; 8]; 6] = [
    [
        0xFFFFFF, 0xF2F2F2, 0xD9D9D9, 0xBFBFBF, 0x999999, 0x666666, 0x262626, 0x101010,
    ],
    [
        0xFFD400, 0xFF8A80, 0x66D97C, 0x47D7C2, 0x69C9F0, 0x4A90E2, 0x5B5BD6, 0xF7A8C9,
    ],
    [
        0xFF9F1A, 0xFF4D4D, 0x3DDC84, 0x26C6B3, 0x26A8E0, 0x2F80ED, 0x3F51B5, 0xAB47BC,
    ],
    [
        0xFF7A00, 0xE53935, 0x2E7D32, 0x00897B, 0x0288D1, 0x1565C0, 0x283593, 0x6A1B9A,
    ],
    [
        0xE65100, 0xC62828, 0x1B5E20, 0x00695C, 0x01579B, 0x0D47A1, 0x1A237E, 0x4A148C,
    ],
    [
        0xD84315, 0xB71C1C, 0x33691E, 0x004D40, 0x01376B, 0x0A2F6B, 0x0E1A5C, 0x38006B,
    ],
];

/// 文本工具条上的四个字形按钮。
#[derive(Clone, Copy, PartialEq)]
enum LetterMark {
    Bold,
    Italic,
    Strike,
    Underline,
}

fn paint_letter(ui: &egui::Ui, rect: egui::Rect, mark: LetterMark, color: egui::Color32) {
    let (text, size) = match mark {
        LetterMark::Bold => ("B", 18.0),
        LetterMark::Italic => ("I", 18.0),
        LetterMark::Strike => ("S", 18.0),
        LetterMark::Underline => ("U", 18.0),
    };
    if mark == LetterMark::Italic {
        // egui 的 text 不支持斜体，这里用 LayoutJob 的 italics 让字形倾斜。
        let mut job = egui::text::LayoutJob::default();
        job.append(
            text,
            0.0,
            egui::TextFormat {
                font_id: egui::FontId::proportional(size),
                color,
                italics: true,
                ..Default::default()
            },
        );
        let galley = ui.fonts_mut(|f| f.layout_job(job));
        ui.painter()
            .galley(rect.center() - galley.size() / 2.0, galley, color);
    } else {
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            text,
            egui::FontId::proportional(size),
            color,
        );
    }
    let c = rect.center();
    match mark {
        LetterMark::Strike => {
            ui.painter().line_segment(
                [
                    egui::pos2(c.x - 7.0, c.y + 1.0),
                    egui::pos2(c.x + 7.0, c.y + 1.0),
                ],
                egui::Stroke::new(1.4, color),
            );
        }
        LetterMark::Underline => {
            ui.painter().line_segment(
                [
                    egui::pos2(c.x - 7.0, c.y + 8.0),
                    egui::pos2(c.x + 7.0, c.y + 8.0),
                ],
                egui::Stroke::new(1.4, color),
            );
        }
        _ => {}
    }
}

fn text_toggle(
    ui: &mut egui::Ui,
    width: f32,
    mark: LetterMark,
    active: bool,
    theme: &Theme,
    tip: &str,
) -> bool {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, 30.0), egui::Sense::click());
    let bg = if active {
        theme.accent.gamma_multiply(0.16)
    } else if resp.hovered() {
        ui.visuals().widgets.hovered.weak_bg_fill
    } else {
        ui.visuals().widgets.inactive.weak_bg_fill
    };
    ui.painter().rect_filled(rect, 6.0, bg);
    if active {
        ui.painter().rect_stroke(
            rect,
            6.0,
            egui::Stroke::new(1.0, theme.accent),
            egui::StrokeKind::Inside,
        );
    }
    let color = if active {
        theme.accent
    } else {
        ui.visuals().text_color()
    };
    paint_letter(ui, rect, mark, color);
    resp.on_hover_text(tip).clicked()
}

/// 加粗 / 斜体 / 删除线 / 下划线四个切换按钮。
pub(crate) fn mind_text_style_bar(
    ui: &mut egui::Ui,
    style: &mut crate::render::MindStyle,
    theme: &Theme,
) {
    let gap = 6.0;
    let width = (ui.available_width() - gap * 3.0) / 4.0;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        if text_toggle(ui, width, LetterMark::Bold, style.bold, theme, "加粗") {
            style.bold = !style.bold;
        }
        if text_toggle(ui, width, LetterMark::Italic, style.italic, theme, "斜体") {
            style.italic = !style.italic;
        }
        if text_toggle(ui, width, LetterMark::Strike, style.strike, theme, "删除线") {
            style.strike = !style.strike;
        }
        if text_toggle(
            ui,
            width,
            LetterMark::Underline,
            style.underline,
            theme,
            "下划线",
        ) {
            style.underline = !style.underline;
        }
    });
}

fn paint_align_glyph(
    painter: &egui::Painter,
    center: egui::Pos2,
    align: crate::render::MindTextAlign,
    color: egui::Color32,
) {
    use crate::render::MindTextAlign;
    // 三根长度不同的横线，按对齐方式分别贴左 / 居中 / 贴右。
    let widths = [14.0, 9.0, 13.0];
    for (i, w) in widths.into_iter().enumerate() {
        let y = center.y - 5.0 + i as f32 * 5.0;
        let x = match align {
            MindTextAlign::Left => center.x - 7.0,
            MindTextAlign::Center => center.x - w / 2.0,
            MindTextAlign::Right => center.x + 7.0 - w,
        };
        painter.line_segment(
            [egui::pos2(x, y), egui::pos2(x + w, y)],
            egui::Stroke::new(1.5, color),
        );
    }
}

/// 左 / 中 / 右对齐的分段按钮。
pub(crate) fn mind_text_align_bar(
    ui: &mut egui::Ui,
    style: &mut crate::render::MindStyle,
    theme: &Theme,
) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, 32.0), egui::Sense::hover());
    let visuals = ui.visuals().widgets.inactive;
    ui.painter().rect(
        rect,
        8.0,
        visuals.weak_bg_fill,
        visuals.bg_stroke,
        egui::StrokeKind::Inside,
    );
    let seg_w = rect.width() / 3.0;
    for (i, align) in crate::render::MindTextAlign::ALL.iter().enumerate() {
        let seg = egui::Rect::from_min_size(
            egui::pos2(rect.left() + seg_w * i as f32, rect.top()),
            egui::vec2(seg_w, rect.height()),
        );
        let resp = ui.interact(
            seg,
            ui.scope_id().with(("mind_text_align", i)),
            egui::Sense::click(),
        );
        if i > 0 {
            ui.painter().line_segment(
                [
                    egui::pos2(seg.left(), rect.top() + 8.0),
                    egui::pos2(seg.left(), rect.bottom() - 8.0),
                ],
                egui::Stroke::new(1.0, theme.border),
            );
        }
        if *align == style.align {
            ui.painter()
                .rect_filled(seg.shrink(2.0), 6.0, theme.accent.gamma_multiply(0.16));
        }
        let color = if *align == style.align {
            theme.accent
        } else {
            ui.visuals().text_color()
        };
        paint_align_glyph(ui.painter(), seg.center(), *align, color);
        if resp.clicked() {
            style.align = *align;
        }
        resp.on_hover_text(align.label());
    }
}

