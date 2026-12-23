//! 批注的渲染态支持：找出行内 `<span data-note="…" data-tag="…">` 正文在
//! galley 里的字符区间，画虚线下划线 + 小圆点；鼠标悬停时弹出气泡卡片。
//!
//! 样式对齐参考稿 `批注悬停显示版.html`：轻量虚线标记，悬停才展开 290px 卡片，
//! 顶部彩色小标签、正文、底部元信息，带一个指向触发词的小箭头。

use super::*;

/// 一条批注在 galley 字符坐标里的位置与内容。
#[derive(Clone, Debug, PartialEq)]
pub struct Annotation {
    pub start: usize,
    pub end: usize,
    /// 气泡顶部的小标签（如「设计要点」）。
    pub tag: String,
    /// 批注正文。
    pub note: String,
}

/// 沿 `append_inline` 的绘制顺序累计字符数，记录每个带 `data-note` 的 span
/// 正文区间。计数口径必须和 `collect_link_ranges` 完全一致，否则批注的下划线
/// 和后面的链接命中会整体错位。
pub fn collect_annotation_ranges(inlines: &[Inline], out: &mut Vec<Annotation>, pos: &mut usize) {
    for inl in inlines {
        match inl {
            Inline::Text(t) => *pos += t.chars().count(),
            Inline::Strong(v) | Inline::Emph(v) | Inline::Strike(v) | Inline::Highlight(v) => {
                collect_annotation_ranges(v, out, pos)
            }
            Inline::Underline { content, .. } => collect_annotation_ranges(content, out, pos),
            Inline::Code(t) => *pos += t.chars().count(),
            Inline::Link { label, .. } => collect_annotation_ranges(label, out, pos),
            Inline::Image { alt, url, .. } => {
                let txt = if alt.is_empty() { url } else { alt };
                *pos += format!("[图片: {}]", txt).chars().count();
            }
            Inline::Math(t) => *pos += math_pretty(t).chars().count(),
            Inline::Wiki(name) => *pos += crate::ast::wiki_content(name).chars().count(),
            Inline::Footnote(id) => *pos += format!("[{}]", id).chars().count(),
            Inline::Span { tag, content } => {
                let note = crate::html_style::tag_attr(tag, "data-note")
                    .map(|s| crate::html_style::unescape_attr(&s))
                    .filter(|s| !s.trim().is_empty());
                let label = crate::html_style::tag_attr(tag, "data-tag")
                    .map(|s| crate::html_style::unescape_attr(&s))
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| "批注".to_string());
                let start = *pos;
                collect_annotation_ranges(content, out, pos);
                if let Some(note) = note
                    && *pos > start
                {
                    out.push(Annotation {
                        start,
                        end: *pos,
                        tag: label,
                        note,
                    });
                }
            }
            Inline::Anchor(_) => {}
            Inline::Break => *pos += 1,
        }
    }
}

/// 字符下标 `idx` 落在哪条批注上（落在最后一个字的右半边也算命中，与链接同口径）。
pub fn annotation_at(inlines: &[Inline], idx: usize) -> Option<Annotation> {
    let mut ranges = Vec::new();
    let mut pos = 0usize;
    collect_annotation_ranges(inlines, &mut ranges, &mut pos);
    ranges
        .into_iter()
        .find(|a| idx >= a.start && idx <= a.end && a.end > a.start)
}

/// 批注正文覆盖的屏幕矩形；多行时取各行的并集，用于气泡定位。
pub fn annotation_rect(
    galley: &egui::Galley,
    origin: egui::Pos2,
    ann: &Annotation,
) -> Option<egui::Rect> {
    let mut rect: Option<egui::Rect> = None;
    let mut acc = 0usize;
    for row in &galley.rows {
        let n = row.char_count_including_newline().0;
        let (rs, re) = (acc, acc + n);
        acc = re;
        let lo = ann.start.max(rs);
        let hi = ann.end.min(re);
        if lo >= hi {
            continue;
        }
        let x0 = galley.pos_from_cursor(egui::text::CCursor::new(lo)).left();
        let x1 = galley.pos_from_cursor(egui::text::CCursor::new(hi)).right();
        let r = egui::Rect::from_min_max(
            egui::pos2(x0, row.pos.y + 1.0),
            egui::pos2(x1.max(x0 + 4.0), row.pos.y + row.row.height() - 1.0),
        )
        .translate(origin.to_vec2());
        rect = Some(match rect {
            Some(all) => all.union(r),
            None => r,
        });
    }
    rect
}

/// 把批注区间按 galley 逐行拆成矩形，画虚线下划线与右上角小圆点。
/// 悬停时用主题强调色的实线 + 半透明底，默认用细虚线，和参考稿一致。
pub fn annotation_shapes(
    galley: &egui::Galley,
    origin: egui::Pos2,
    annotations: &[Annotation],
    theme: &Theme,
    hovered: Option<&Annotation>,
) -> Vec<egui::Shape> {
    if annotations.is_empty() {
        return Vec::new();
    }
    let mut shapes = Vec::new();
    let mut acc = 0usize;
    for row in &galley.rows {
        let n = row.char_count_including_newline().0;
        let (rs, re) = (acc, acc + n);
        acc = re;
        for ann in annotations {
            let lo = ann.start.max(rs);
            let hi = ann.end.min(re);
            if lo >= hi {
                continue;
            }
            let x0 = galley.pos_from_cursor(egui::text::CCursor::new(lo)).left();
            let x1 = galley.pos_from_cursor(egui::text::CCursor::new(hi)).right();
            if x1 <= x0 {
                continue;
            }
            let y = row.pos.y + row.row.height() - 1.5;
            let is_hover = hovered
                .is_some_and(|h| h.start == ann.start && h.end == ann.end && h.note == ann.note);
            // 悬停时铺一层极淡的底色，强化「触发词 ↔ 气泡」的对应感。
            if is_hover {
                let bg = egui::Rect::from_min_max(
                    egui::pos2(x0, row.pos.y + 1.0),
                    egui::pos2(x1, row.pos.y + row.row.height() - 1.0),
                )
                .translate(origin.to_vec2());
                shapes.push(egui::Shape::rect_filled(
                    bg,
                    3.0,
                    theme.accent.gamma_multiply(0.22),
                ));
            }
            // 虚线：4px 实 + 3px 空；悬停收成实线，暗示「已激活」。
            let stroke = egui::Stroke::new(if is_hover { 1.6 } else { 1.4 }, theme.accent);
            if is_hover {
                shapes.push(egui::Shape::line_segment(
                    [
                        egui::pos2(x0, y) + origin.to_vec2(),
                        egui::pos2(x1, y) + origin.to_vec2(),
                    ],
                    stroke,
                ));
            } else {
                let mut x = x0;
                while x < x1 {
                    let xe = (x + 4.0).min(x1);
                    shapes.push(egui::Shape::line_segment(
                        [
                            egui::pos2(x, y) + origin.to_vec2(),
                            egui::pos2(xe, y) + origin.to_vec2(),
                        ],
                        stroke,
                    ));
                    x += 7.0;
                }
            }
            // 右上角小圆点：只在该行的最后一段画一次，避免多行时每行都冒一个点。
            let is_last_row = hi == ann.end;
            if is_last_row {
                let dot = egui::pos2(x1 + 3.0, row.pos.y + 2.0) + origin.to_vec2();
                shapes.push(egui::Shape::circle_filled(
                    dot,
                    if is_hover { 3.2 } else { 2.6 },
                    theme
                        .accent
                        .gamma_multiply(if is_hover { 1.0 } else { 0.6 }),
                ));
            }
        }
    }
    shapes
}

/// 气泡卡片：对齐参考稿的配色与布局——白/深色卡片、圆角 12、细边框、柔和阴影，
/// 顶部彩色小标签、正文、底部灰色元信息，箭头按可用空间自动翻转到四边之一。
pub fn show_annotation_tip(
    ctx: &egui::Context,
    theme: &Theme,
    ann: &Annotation,
    anchor: egui::Rect,
) {
    const WIDTH: f32 = 290.0;
    const GAP: f32 = 12.0;
    const EDGE: f32 = 8.0;

    // 估算卡片高度，用来决定往哪边弹。宁可估得略大，也别让气泡压住触发词。
    let lines = (ann.note.chars().count() / 22).clamp(1, 6);
    let height = 58.0 + lines as f32 * 20.0;
    let screen = ctx.viewport_rect();
    let (pivot, pos, side) = if anchor.right() + GAP + WIDTH <= screen.right() - EDGE {
        (
            egui::Align2::LEFT_CENTER,
            egui::pos2(anchor.right() + GAP, anchor.center().y - height * 0.5),
            "right",
        )
    } else if anchor.left() - GAP - WIDTH >= screen.left() + EDGE {
        (
            egui::Align2::RIGHT_CENTER,
            egui::pos2(anchor.left() - GAP, anchor.center().y - height * 0.5),
            "left",
        )
    } else if anchor.bottom() + GAP + height <= screen.bottom() - EDGE {
        (
            egui::Align2::CENTER_TOP,
            egui::pos2(anchor.center().x, anchor.bottom() + GAP),
            "bottom",
        )
    } else {
        (
            egui::Align2::CENTER_BOTTOM,
            egui::pos2(anchor.center().x, anchor.top() - GAP),
            "top",
        )
    };

    #[allow(deprecated)]
    egui::Area::new(egui::Id::new(("annotation_tip", ann.start, ann.end)))
        .order(egui::Order::Foreground)
        .fixed_pos(pos)
        .pivot(pivot)
        .constrain(true)
        .interactable(false)
        .show(ctx, |ui| {
            ui.set_width(WIDTH - 24.0);
            let frame = egui::Frame::new()
                .fill(theme.panel)
                .stroke(egui::Stroke::new(1.0, theme.border))
                .corner_radius(12.0)
                .inner_margin(egui::Margin::symmetric(16, 13))
                .shadow(egui::Shadow {
                    offset: [0, 8],
                    blur: 24,
                    spread: 0,
                    color: egui::Color32::from_rgba_unmultiplied(0, 0, 0, 38),
                });
            frame.show(ui, |ui| {
                ui.label(
                    egui::RichText::new(&ann.tag)
                        .size(12.0)
                        .strong()
                        .color(theme.accent),
                );
                ui.add_space(3.0);
                ui.label(egui::RichText::new(&ann.note).size(13.5).color(theme.text));
                ui.add_space(6.0);
                ui.label(
                    egui::RichText::new("📌 批注 · 悬停查看")
                        .size(11.0)
                        .color(theme.dim),
                );
                // 指向触发词的小三角：画在卡片外侧中点。Area 的 rect 就是卡片矩形。
                let r = ui.min_rect();
                let p = match side {
                    "right" => egui::pos2(r.left(), r.center().y),
                    "left" => egui::pos2(r.right(), r.center().y),
                    "bottom" => egui::pos2(r.center().x, r.top()),
                    _ => egui::pos2(r.center().x, r.bottom()),
                };
                let s = 5.0;
                let tri = match side {
                    "right" => vec![
                        p + egui::vec2(0.0, -s),
                        p + egui::vec2(-s, 0.0),
                        p + egui::vec2(0.0, s),
                    ],
                    "left" => vec![
                        p + egui::vec2(0.0, -s),
                        p + egui::vec2(s, 0.0),
                        p + egui::vec2(0.0, s),
                    ],
                    "bottom" => vec![
                        p + egui::vec2(-s, 0.0),
                        p + egui::vec2(0.0, -s),
                        p + egui::vec2(s, 0.0),
                    ],
                    _ => vec![
                        p + egui::vec2(-s, 0.0),
                        p + egui::vec2(0.0, s),
                        p + egui::vec2(s, 0.0),
                    ],
                };
                ui.painter().add(egui::Shape::convex_polygon(
                    tri,
                    theme.panel,
                    egui::Stroke::NONE,
                ));
            });
        });
}
