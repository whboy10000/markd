//! 批注的渲染态支持：找出行内 `<span data-note="…" data-cid="…">` 正文在
//! galley 里的字符区间，画黄色高亮 + 底部实线；位置批注在插入点画黄色聊天气泡徽标。
//! 鼠标悬停时弹新版 318px 预览卡（顶部渐变条 / 类型胶囊 / 引文 / 正文 / 虚线底栏），
//! 样式与参考稿 `markdown-toolbar.html` 的 `.md-comment` / `.md-comment-pin` / `.cm-peek` 对齐。

use super::*;

/// 一条批注在 galley 字符坐标里的位置与内容。
///
/// 两种形态与参考页一一对应：
/// - 文字批注：`<span data-cid data-note data-tag>正文</span>`，覆盖一段可见文字；
/// - 位置批注：带 `data-pin="1"` 的空 span，`start == end`，在插入点画一枚徽标。
#[derive(Clone, Debug, PartialEq)]
pub struct Annotation {
    /// `data-cid`：管理弹窗靠它定位、编辑、删除同一条批注。
    pub id: String,
    pub start: usize,
    pub end: usize,
    /// 气泡顶部的小标签（如「批注」「设计要点」）。
    pub tag: String,
    /// 批注正文。
    pub note: String,
    /// 文字批注覆盖的原文（预览卡引文行用），位置批注为空。
    pub quote: String,
    /// 位置批注（光标处的批注徽标，不覆盖可见文字）。
    pub pin: bool,
}

fn rgb(r: u8, g: u8, b: u8) -> egui::Color32 {
    egui::Color32::from_rgb(r, g, b)
}

fn rgba(r: u8, g: u8, b: u8, a: u8) -> egui::Color32 {
    egui::Color32::from_rgba_unmultiplied(r, g, b, a)
}

fn mix(a: egui::Color32, b: egui::Color32, t: f32) -> egui::Color32 {
    let t = t.clamp(0.0, 1.0);
    let f = |x: u8, y: u8| -> u8 { (x as f32 * (1.0 - t) + y as f32 * t).round() as u8 };
    egui::Color32::from_rgba_unmultiplied(
        f(a.r(), b.r()),
        f(a.g(), b.g()),
        f(a.b(), b.b()),
        f(a.a(), b.a()),
    )
}

fn bold_font(size: f32) -> egui::FontId {
    egui::FontId::new(size, egui::FontFamily::Name("markd-bold".into()))
}

/// 沿 `append_inline` 的绘制顺序累计字符数，记录每个带 `data-note` 的 span
/// 正文区间。计数口径必须和 `collect_link_ranges` 完全一致，否则批注的下划线
/// 和后面的链接命中会整体错位。
pub fn collect_annotation_ranges(inlines: &[Inline], out: &mut Vec<Annotation>, pos: &mut usize) {
    for inl in inlines {
        match inl {
            Inline::Text(t) => *pos += t.chars().count(),
            Inline::Strong(v)
            | Inline::Emph(v)
            | Inline::Strike(v)
            | Inline::Highlight(v)
            | Inline::Sup(v)
            | Inline::Sub(v) => collect_annotation_ranges(v, out, pos),
            Inline::Underline { content, .. } => collect_annotation_ranges(content, out, pos),
            Inline::Code(t) | Inline::CodeChip { text: t, .. } => *pos += t.chars().count(),
            Inline::Link { label, .. } => collect_annotation_ranges(label, out, pos),
            Inline::Image { alt, url, .. } => {
                let txt = if alt.is_empty() { url } else { alt };
                *pos += format!("[图片: {}]", txt).chars().count();
            }
            Inline::Math(t) => *pos += math_pretty(t).chars().count(),
            Inline::Wiki(name) => *pos += crate::ast::wiki_visible_len(name),
            Inline::Footnote(id) => *pos += format!("[{}]", id).chars().count(),
            Inline::Span { tag, content } => {
                let note = crate::html_style::tag_attr(tag, "data-note")
                    .map(|s| crate::html_style::unescape_attr(&s))
                    .filter(|s| !s.trim().is_empty());
                let label = crate::html_style::tag_attr(tag, "data-tag")
                    .map(|s| crate::html_style::unescape_attr(&s))
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| "批注".to_string());
                let id = crate::html_style::tag_attr(tag, "data-cid")
                    .map(|s| crate::html_style::unescape_attr(&s))
                    .unwrap_or_default();
                let pin = crate::html_style::tag_attr(tag, "data-pin").is_some();
                let start = *pos;
                if let Some(note) = note {
                    if pin {
                        // 位置批注不覆盖正文，占一个零宽字符位；徽标由 annotation_shapes 画在插入点。
                        out.push(Annotation {
                            id,
                            start,
                            end: start,
                            tag: label,
                            note,
                            quote: String::new(),
                            pin: true,
                        });
                    } else {
                        collect_annotation_ranges(content, out, pos);
                        if *pos > start {
                            let quote = crate::ast::inline_plain(content)
                                .split_whitespace()
                                .collect::<Vec<_>>()
                                .join(" ");
                            out.push(Annotation {
                                id,
                                start,
                                end: *pos,
                                tag: label,
                                note,
                                quote,
                                pin: false,
                            });
                        }
                    }
                } else {
                    collect_annotation_ranges(content, out, pos);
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
        .find(|a| !a.pin && idx >= a.start && idx <= a.end && a.end > a.start)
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
            egui::pos2(x0 - 2.0, row.pos.y + 1.0),
            egui::pos2(x1.max(x0 + 4.0) + 2.0, row.pos.y + row.row.height() - 1.0),
        )
        .translate(origin.to_vec2());
        rect = Some(match rect {
            Some(all) => all.union(r),
            None => r,
        });
    }
    rect
}

/// 位置批注徽标的命中矩形（18×18，贴在插入点右侧并略微上浮，模拟 `vertical-align:super`）。
pub fn annotation_pin_rect(
    galley: &egui::Galley,
    origin: egui::Pos2,
    ann: &Annotation,
) -> Option<egui::Rect> {
    if !ann.pin {
        return None;
    }
    let len = galley.text().chars().count();
    let c = galley.pos_from_cursor(egui::text::CCursor::new(ann.start.min(len)));
    let left = origin.x + c.left() + 2.0;
    let center = egui::pos2(left + 9.0, origin.y + c.top() + 6.0);
    Some(egui::Rect::from_center_size(center, egui::vec2(18.0, 18.0)))
}

/// 旧版文字批注右上角小圆点已经按新版参考页去掉；保留函数给命中逻辑（文字区间已覆盖）。
pub fn annotation_marker_rect(
    galley: &egui::Galley,
    origin: egui::Pos2,
    ann: &Annotation,
) -> Option<egui::Rect> {
    if ann.pin {
        return annotation_pin_rect(galley, origin, ann);
    }
    None
}

/// 11px 聊天气泡图标：由参考页 24×24 path 缩放，用折线描边保持矢量清晰。
fn paint_bubble_icon(
    painter: &egui::Painter,
    center: egui::Pos2,
    size: f32,
    color: egui::Color32,
    stroke_w: f32,
) {
    let s = size / 24.0;
    let p = |x: f32, y: f32| -> egui::Pos2 {
        egui::pos2(center.x + (x - 12.0) * s, center.y + (y - 12.0) * s)
    };
    let pts = vec![
        p(21.0, 15.0),
        p(19.0, 17.0),
        p(7.0, 17.0),
        p(3.0, 21.0),
        p(3.0, 5.0),
        p(5.0, 3.0),
        p(19.0, 3.0),
        p(21.0, 5.0),
        p(21.0, 15.0),
    ];
    painter.add(egui::Shape::line(pts, egui::Stroke::new(stroke_w, color)));
}

/// 位置批注的黄色聊天气泡徽标（参考页 `.md-comment-pin`）。
fn paint_pin_badge(shapes: &mut Vec<egui::Shape>, rect: egui::Rect, theme: &Theme, hovered: bool) {
    let dark = theme.kind.is_dark();
    let fill = match (hovered, dark) {
        (false, false) => rgba(250, 204, 21, 87),
        (true, false) => rgba(250, 204, 21, 158),
        (false, true) => rgba(250, 204, 21, 46),
        (true, true) => rgba(250, 204, 21, 87),
    };
    let border = if dark {
        rgba(250, 204, 21, 107)
    } else {
        rgba(217, 119, 6, 107)
    };
    let icon = if dark {
        rgb(250, 204, 21)
    } else {
        rgb(161, 98, 7)
    };

    let mut r = rect;
    if hovered {
        // transform: translateY(-2px) scale(1.06)
        r = egui::Rect::from_center_size(r.center() + egui::vec2(0.0, -2.0), r.size() * 1.06);
        // 外圈柔光：box-shadow 0 0 0 3px rgba(…,.16)
        let glow = if dark {
            rgba(250, 204, 21, 41)
        } else {
            rgba(234, 179, 8, 41)
        };
        shapes.push(egui::Shape::rect_stroke(
            r.expand(3.0),
            10.0,
            egui::Stroke::new(2.0, glow),
            egui::StrokeKind::Outside,
        ));
        // 投影近似：0 4px 11px rgba(161,98,7,.26) / 深色 0 4px 12px rgba(0,0,0,.5)
        let shadow = if dark {
            rgba(0, 0, 0, 110)
        } else {
            rgba(161, 98, 7, 44)
        };
        shapes.push(egui::Shape::rect_filled(
            r.translate(egui::vec2(0.0, 3.0)),
            6.0,
            shadow,
        ));
    }
    shapes.push(egui::Shape::rect_filled(r, 6.0, fill));
    shapes.push(egui::Shape::rect_stroke(
        r,
        6.0,
        egui::Stroke::new(1.0, border),
        egui::StrokeKind::Inside,
    ));
    // 徽标内图标不能在 shapes 之外用 painter；构造 Shape::Vec 画折线（坐标按 r 中心）。
    let s = 11.0 / 24.0;
    let p = |x: f32, y: f32| -> egui::Pos2 {
        egui::pos2(r.center().x + (x - 12.0) * s, r.center().y + (y - 12.0) * s)
    };
    let pts = vec![
        p(21.0, 15.0),
        p(19.0, 17.0),
        p(7.0, 17.0),
        p(3.0, 21.0),
        p(3.0, 5.0),
        p(5.0, 3.0),
        p(19.0, 3.0),
        p(21.0, 5.0),
        p(21.0, 15.0),
    ];
    shapes.push(egui::Shape::line(pts, egui::Stroke::new(1.35, icon)));
}

/// 把批注区间按 galley 逐行拆成矩形，画新版黄色高亮与底部实线。
/// 默认黄色半透明底 + 2px #eab308 底边；悬停加强底色、底边换 #d97706 并加外圈柔光。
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
    let dark = theme.kind.is_dark();
    let mut shapes = Vec::new();
    // 位置批注先画：不按行拆，只在插入点画一枚 18×18 黄色徽标。
    for ann in annotations.iter().filter(|a| a.pin) {
        let is_hover = hovered.is_some_and(|h| same_annotation(h, ann));
        if let Some(rect) = annotation_pin_rect(galley, origin, ann) {
            paint_pin_badge(&mut shapes, rect, theme, is_hover);
        }
    }
    let mut acc = 0usize;
    for row in &galley.rows {
        let n = row.char_count_including_newline().0;
        let (rs, re) = (acc, acc + n);
        acc = re;
        for ann in annotations.iter().filter(|a| !a.pin) {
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
            let is_hover = hovered.is_some_and(|h| same_annotation(h, ann));
            // 背景向左右各扩 2px，对齐参考页 `padding:0 2px; border-radius:4px`。
            let bg = egui::Rect::from_min_max(
                egui::pos2(x0 - 2.0, row.pos.y + 1.0),
                egui::pos2(x1 + 2.0, row.pos.y + row.row.height() - 1.0),
            )
            .translate(origin.to_vec2());
            let fill = match (is_hover, dark) {
                (false, false) => rgba(250, 204, 21, 96),
                (true, false) => rgba(250, 204, 21, 160),
                (false, true) => rgba(250, 204, 21, 41),
                (true, true) => rgba(250, 204, 21, 77),
            };
            if is_hover {
                // 悬停外圈柔光 `0 0 0 3px rgba(234,179,8,.18)`。
                let glow = if dark {
                    rgba(250, 204, 21, 41)
                } else {
                    rgba(234, 179, 8, 46)
                };
                shapes.push(egui::Shape::rect_stroke(
                    bg.expand(3.0),
                    6.0,
                    egui::Stroke::new(2.0, glow),
                    egui::StrokeKind::Outside,
                ));
            }
            shapes.push(egui::Shape::rect_filled(bg, 4.0, fill));
            // 2px 实线底边：默认 #eab308，悬停 #d97706（深色悬停 #fde047）。
            let border = match (is_hover, dark) {
                (false, false) => rgb(234, 179, 8),
                (true, false) => rgb(217, 119, 6),
                (false, true) => rgb(250, 204, 21),
                (true, true) => rgb(253, 224, 71),
            };
            let y = bg.bottom();
            shapes.push(egui::Shape::line_segment(
                [egui::pos2(bg.left(), y), egui::pos2(bg.right(), y)],
                egui::Stroke::new(2.0, border),
            ));
        }
    }
    shapes
}

/// 两条批注是不是同一条：优先比稳定 id，旧数据没 id 时退回区间 + 正文。
pub fn same_annotation(a: &Annotation, b: &Annotation) -> bool {
    if !a.id.is_empty() || !b.id.is_empty() {
        return a.id == b.id && a.start == b.start && a.end == b.end;
    }
    a.start == b.start && a.end == b.end && a.note == b.note
}

fn fit_line(
    ui: &egui::Ui,
    text: &str,
    font: egui::FontId,
    color: egui::Color32,
    max_w: f32,
) -> std::sync::Arc<egui::Galley> {
    let mut s: String = text.chars().take(48).collect();
    if text.chars().count() > 48 {
        s.push('…');
    }
    loop {
        let g = ui.fonts_mut(|f| f.layout_no_wrap(s.clone(), font.clone(), color));
        if g.size().x <= max_w || s.chars().count() <= 1 {
            return g;
        }
        let mut t: String = s
            .chars()
            .take(s.chars().count().saturating_sub(2))
            .collect();
        t.push('…');
        s = t;
    }
}

fn paint_dashed_line(painter: &egui::Painter, x0: f32, x1: f32, y: f32, color: egui::Color32) {
    let mut x = x0;
    while x < x1 {
        let xe = (x + 3.0).min(x1);
        painter.line_segment(
            [egui::pos2(x, y), egui::pos2(xe, y)],
            egui::Stroke::new(1.0, color),
        );
        x += 6.0;
    }
}

/// 新版预览卡：对齐参考页 `.cm-peek`（宽 318、圆角 16、顶部渐变条、27×27 黄色徽标、
/// 标题 + 类型胶囊、文字批注引文、可滚动正文、虚线底栏黄点 + 箭头按钮）。
/// 返回卡片矩形与是否被点击（点击打开批注管理弹窗）。
pub fn show_annotation_tip(
    ctx: &egui::Context,
    theme: &Theme,
    ann: &Annotation,
    anchor: egui::Rect,
) -> (egui::Rect, bool) {
    const GAP: f32 = 10.0;
    const EDGE: f32 = 12.0;

    let dark = theme.kind.is_dark();
    let screen = ctx.viewport_rect();
    let width = 318.0_f32.min(screen.width() - 24.0).max(240.0);

    let quote_src = ann.quote.trim();
    let has_quote = !ann.pin && !quote_src.is_empty();
    let quote_text = if has_quote {
        let mut chars = quote_src.chars();
        let taken: String = chars.by_ref().take(48).collect();
        if chars.next().is_some() {
            format!("“{}…”", taken)
        } else {
            format!("“{}”", taken)
        }
    } else {
        String::new()
    };

    // 估算高度决定上下翻转与定位，宁可估得略大。
    let note_chars = ann.note.chars().count().max(1);
    let body_lines = note_chars.div_ceil(23).clamp(1, 6) as f32;
    let body_h = (body_lines * 22.36).min(132.0);
    let est_h =
        24.0 + 27.0 + 9.0 + if has_quote { 30.0 + 9.0 } else { 0.0 } + body_h + 10.0 + 8.0 + 20.0;

    let above = anchor.top() - screen.top() - GAP - EDGE;
    let below = screen.bottom() - anchor.bottom() - GAP - EDGE;
    let side = if above >= est_h || above >= below {
        "top"
    } else {
        "bottom"
    };
    let pivot = if side == "top" {
        egui::Align2::CENTER_BOTTOM
    } else {
        egui::Align2::CENTER_TOP
    };
    let pos = if side == "top" {
        egui::pos2(anchor.center().x, anchor.top() - GAP)
    } else {
        egui::pos2(anchor.center().x, anchor.bottom() + GAP)
    };

    let mut clicked = false;
    let popup = egui::Area::new(egui::Id::unique((
        "annotation_tip",
        ann.id.as_str(),
        ann.start,
        ann.end,
    )))
    .order(egui::Order::Foreground)
    .fixed_pos(pos)
    .pivot(pivot)
    .constrain(true)
    .interactable(true)
    .show(ctx, |ui| {
        ui.set_width(width - 28.0);
        let card_stroke = if dark {
            rgba(255, 255, 255, 31)
        } else {
            theme.border
        };
        let frame = egui::Frame::new()
            .fill(theme.panel)
            .stroke(egui::Stroke::new(1.0, card_stroke))
            .corner_radius(16.0)
            .inner_margin(egui::Margin {
                left: 14,
                right: 14,
                top: 13,
                bottom: 11,
            })
            .shadow(egui::Shadow {
                offset: [0, 22],
                blur: 48,
                spread: 0,
                color: if dark {
                    rgba(0, 0, 0, 170)
                } else {
                    rgba(24, 34, 66, 90)
                },
            });
        let inner = frame.show(ui, |ui| {
            let body_w = ui.available_width();
            // —— 头部：27 徽标 + 「批注」+ 类型胶囊 ——
            let (hdr, _) = ui.allocate_exact_size(egui::vec2(body_w, 27.0), egui::Sense::hover());
            let painter = ui.painter().clone();
            let badge = egui::Rect::from_min_size(hdr.min, egui::vec2(27.0, 27.0));
            let badge_fill = if dark {
                rgba(250, 204, 21, 46)
            } else {
                rgb(253, 230, 138)
            };
            let badge_border = if dark {
                rgba(250, 204, 21, 92)
            } else {
                rgba(217, 119, 6, 71)
            };
            let badge_icon = if dark {
                rgb(253, 224, 71)
            } else {
                rgb(180, 83, 9)
            };
            painter.rect_filled(badge, 9.0, badge_fill);
            painter.rect_stroke(
                badge,
                9.0,
                egui::Stroke::new(1.0, badge_border),
                egui::StrokeKind::Inside,
            );
            paint_bubble_icon(&painter, badge.center(), 14.0, badge_icon, 1.6);

            let title_galley =
                ui.fonts_mut(|f| f.layout_no_wrap("批注".to_string(), bold_font(12.5), theme.text));
            let tx = badge.right() + 8.0;
            painter.galley(
                egui::pos2(tx, hdr.center().y - title_galley.size().y * 0.5),
                title_galley.clone(),
                theme.text,
            );

            let kind_text = if ann.pin {
                "位置批注"
            } else {
                "文字批注"
            };
            let kind_fg = if dark {
                rgb(250, 204, 21)
            } else {
                rgb(161, 98, 7)
            };
            let kind_bg = if dark {
                rgba(250, 204, 21, 26)
            } else {
                rgba(250, 204, 21, 41)
            };
            let kind_border = if dark {
                rgba(250, 204, 21, 61)
            } else {
                rgba(217, 119, 6, 56)
            };
            let kind_galley =
                ui.fonts_mut(|f| f.layout_no_wrap(kind_text.to_string(), bold_font(9.5), kind_fg));
            let pill_w = kind_galley.size().x + 14.0;
            let pill = egui::Rect::from_min_size(
                egui::pos2(tx + title_galley.size().x + 7.0, hdr.center().y - 9.5),
                egui::vec2(pill_w, 19.0),
            );
            painter.rect_filled(pill, 20.0, kind_bg);
            painter.rect_stroke(
                pill,
                20.0,
                egui::Stroke::new(1.0, kind_border),
                egui::StrokeKind::Inside,
            );
            painter.galley(
                egui::pos2(
                    pill.left() + 7.0,
                    pill.center().y - kind_galley.size().y * 0.5,
                ),
                kind_galley.clone(),
                kind_fg,
            );

            ui.add_space(9.0);
            // —— 引文行（仅文字批注且原文非空）——
            if has_quote {
                let (qr, _) =
                    ui.allocate_exact_size(egui::vec2(body_w, 30.0), egui::Sense::hover());
                let qbg = if dark {
                    rgba(250, 204, 21, 18)
                } else {
                    rgba(250, 204, 21, 26)
                };
                let p = ui.painter().clone();
                p.rect_filled(qr, 7.0, qbg);
                p.rect_filled(
                    egui::Rect::from_min_size(qr.min, egui::vec2(2.0, qr.height())),
                    0.0,
                    rgb(234, 179, 8),
                );
                let qcolor = mix(theme.text, theme.panel, 0.25);
                let qg = fit_line(
                    ui,
                    &quote_text,
                    egui::FontId::proportional(11.5),
                    qcolor,
                    qr.width() - 18.0,
                );
                p.with_clip_rect(qr.shrink2(egui::vec2(9.0, 0.0))).galley(
                    egui::pos2(qr.left() + 9.0, qr.center().y - qg.size().y * 0.5),
                    qg,
                    qcolor,
                );
                ui.add_space(9.0);
            }

            // —— 正文：13px / 行高 1.72 / 最大高 132 可滚动 ——
            let empty = ann.note.trim().is_empty();
            let body_text = if empty {
                "这条批注还没有内容，点击卡片补充。".to_string()
            } else {
                ann.note.clone()
            };
            let body_color = if empty {
                mix(theme.dim, theme.panel, 0.15)
            } else {
                theme.text
            };
            let mut job = egui::text::LayoutJob::default();
            job.wrap.max_width = body_w - 4.0;
            job.append(
                &body_text,
                0.0,
                egui::TextFormat {
                    font_id: egui::FontId::proportional(13.0),
                    color: body_color,
                    line_height: Some(13.0 * 1.72),
                    ..Default::default()
                },
            );
            let body_galley = ui.fonts_mut(|f| f.layout_job(job));
            if body_galley.size().y <= 132.0 {
                let (br, _) = ui.allocate_exact_size(
                    egui::vec2(body_w, body_galley.size().y.max(1.0)),
                    egui::Sense::hover(),
                );
                ui.painter().galley(br.min, body_galley, body_color);
            } else {
                egui::ScrollArea::vertical()
                    .id_salt(("ann_peek_body", ann.start, ann.end))
                    .max_height(132.0)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.set_width(body_w);
                        let (br, _) =
                            ui.allocate_exact_size(body_galley.size(), egui::Sense::hover());
                        ui.painter().galley(br.min, body_galley, body_color);
                    });
            }

            // —— 底栏：虚线上边框 + 黄点 + 提示 + 右侧箭头 ——
            ui.add_space(10.0);
            let (fr, _) = ui.allocate_exact_size(egui::vec2(body_w, 28.0), egui::Sense::hover());
            let p = ui.painter().clone();
            paint_dashed_line(&p, fr.left(), fr.right(), fr.top(), theme.border);
            let cy = fr.top() + 8.0 + 10.0;
            p.circle_filled(egui::pos2(fr.left() + 2.5, cy), 5.0, rgba(234, 179, 8, 41));
            p.circle_filled(egui::pos2(fr.left() + 2.5, cy), 2.5, rgb(234, 179, 8));
            let foot_color = theme.dim;
            let foot_galley = ui.fonts_mut(|f| {
                f.layout_no_wrap("点击打开批注管理".to_string(), bold_font(10.5), foot_color)
            });
            p.galley(
                egui::pos2(fr.left() + 11.5, cy - foot_galley.size().y * 0.5),
                foot_galley.clone(),
                foot_color,
            );
            let go = egui::Rect::from_min_size(
                egui::pos2(fr.right() - 20.0, fr.top() + 8.0),
                egui::vec2(20.0, 20.0),
            );
            p.rect_filled(go, 7.0, theme.code_bg);
            p.rect_stroke(
                go,
                7.0,
                egui::Stroke::new(1.0, theme.border),
                egui::StrokeKind::Inside,
            );
            let ac = go.center();
            p.add(egui::Shape::line(
                vec![
                    ac + egui::vec2(-2.2, -3.4),
                    ac + egui::vec2(1.4, 0.0),
                    ac + egui::vec2(-2.2, 3.4),
                ],
                egui::Stroke::new(1.5, theme.dim),
            ));
        });
        let card = inner.response.rect;
        // 顶部 2px 渐变条：从黄橙过渡到透明，避开圆角从左侧 14px 起画。
        let p = ui.painter().clone();
        let strip_y = card.top() + 1.0;
        let strip_x = card.left() + 14.0;
        let strip_w = 118.0_f32.min(card.width() - 28.0);
        let segs = [
            (0.0, 0.25, rgb(245, 158, 11), rgba(250, 204, 21, 255)),
            (0.25, 0.55, rgb(250, 204, 21), rgba(250, 204, 21, 200)),
            (0.55, 0.80, rgb(250, 204, 21), rgba(250, 204, 21, 90)),
            (0.80, 1.0, rgb(250, 204, 21), rgba(250, 204, 21, 0)),
        ];
        for (a, b, c0, c1) in segs {
            let r = egui::Rect::from_min_size(
                egui::pos2(strip_x + strip_w * a, strip_y),
                egui::vec2(strip_w * (b - a), 2.0),
            );
            p.rect_filled(r, 0.0, mix(c0, c1, 0.5));
        }
        // 指向触发词的小菱形箭头（参考页 11px 旋转 45° 方块，仅描外侧两条边）。
        let ax = anchor
            .center()
            .x
            .clamp(card.left() + 18.0, card.right() - 18.0);
        let edge_y = if side == "top" {
            card.bottom()
        } else {
            card.top()
        };
        let dir = if side == "top" { 1.0 } else { -1.0 };
        let tip = egui::pos2(ax, edge_y + dir * 5.5);
        let left = egui::pos2(ax - 5.5, edge_y);
        let right = egui::pos2(ax + 5.5, edge_y);
        p.add(egui::Shape::convex_polygon(
            vec![tip, right, left],
            theme.panel,
            egui::Stroke::NONE,
        ));
        let arrow_stroke = egui::Stroke::new(1.0, card_stroke);
        p.line_segment([tip, left], arrow_stroke);
        p.line_segment([tip, right], arrow_stroke);

        let hovered = ui
            .ctx()
            .pointer_hover_pos()
            .is_some_and(|ptr| card.contains(ptr));
        if hovered {
            let hover_border = if dark {
                mix(theme.accent, rgba(255, 255, 255, 36), 0.42)
            } else {
                mix(theme.accent, card_stroke, 0.30)
            };
            p.rect_stroke(
                card,
                16.0,
                egui::Stroke::new(1.0, hover_border),
                egui::StrokeKind::Inside,
            );
        }
        let click_resp = ui.interact(
            card,
            ui.make_persistent_id(("annotation_tip_card", ann.start, ann.end, ann.id.as_str())),
            egui::Sense::click(),
        );
        if click_resp.clicked() {
            clicked = true;
        }
        let _ = click_resp.on_hover_cursor(egui::CursorIcon::PointingHand);
        card
    });
    (popup.inner, clicked)
}
