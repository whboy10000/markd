//! 行内文本控件：标签排版、表格单元格对齐、双击选词。

use super::annotation::Annotation;
use super::*;

/// 用显式宽度排版成 galley 再交给 Label，并把 galley 一并返回供点击命中测试。
/// `Label` 默认按 Ui 的 wrap 模式决定宽度，横向布局（引用/列表）里会退化成
/// 无限宽导致长段落不换行；这里直接给定宽度，任何布局下都会换行。
pub fn layout_label(
    ui: &mut egui::Ui,
    mut job: LayoutJob,
    max_w: f32,
    sense: Sense,
) -> (egui::Response, std::sync::Arc<egui::Galley>) {
    let avail = ui.available_width();
    let w = if avail.is_finite() {
        avail.min(max_w)
    } else {
        max_w
    };
    job.wrap.max_width = w.max(80.0);
    job.wrap.break_anywhere = true;
    let galley = ui.fonts_mut(|f| f.layout_job(job));
    let resp = ui.add(egui::Label::new(egui::WidgetText::Galley(galley.clone())).sense(sense));
    (resp, galley)
}

pub fn wrapped_label(
    ui: &mut egui::Ui,
    job: LayoutJob,
    max_w: f32,
    sense: Sense,
) -> egui::Response {
    layout_label(ui, job, max_w, sense).0
}

/// 单元格内按列对齐方式放置文字：左=默认；居中=vertical_centered；
/// 右=right_to_left 贴右。修复对齐按钮无效的 bug：此前渲染态完全没
/// 使用 align 数组，点了「居中/右对齐」源码变了但显示仍是左对齐。
pub fn align_cell_label(
    ui: &mut egui::Ui,
    job: LayoutJob,
    max_w: f32,
    a: crate::ast::Align,
    theme: &Theme,
) -> egui::Response {
    // 单元格里的行内代码也要有圆角代码片：占一个绘制槽，排版后填进去。
    let label = |ui: &mut egui::Ui, job: LayoutJob| -> egui::Response {
        let slot = ui.painter().add(egui::Shape::Noop);
        let (resp, galley) = layout_label(ui, job, max_w, Sense::hover());
        let hover = ui.input(|i| i.pointer.hover_pos());
        let mut shapes = inline_code_bg_shapes(&galley, resp.rect.min, theme);
        shapes.extend(tag_bg_shapes(&galley, resp.rect.min, theme, hover));
        if !shapes.is_empty() {
            ui.painter().set(slot, egui::Shape::Vec(shapes));
        }
        resp
    };
    match a {
        crate::ast::Align::Left => label(ui, job),
        crate::ast::Align::Center => ui.vertical_centered(|ui| label(ui, job)).inner,
        crate::ast::Align::Right => {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                label(ui, job)
            })
            .inner
        }
    }
}

/// 行内代码的字符区间（基于 galley 文本的字符下标）：
/// 等宽字体 + 行内代码文字色 + 透明背景的 section 就是代码片。
fn inline_code_ranges(galley: &egui::Galley, theme: &Theme) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut pos = 0usize;
    for sec in &galley.job.sections {
        let bytes = sec.byte_range.start.0..sec.byte_range.end.0;
        let n = galley.job.text[bytes].chars().count();
        let f = &sec.format;
        if f.font_id.family == FontFamily::Monospace
            && f.color == theme.inline_code_fg()
            && f.background == Color32::TRANSPARENT
        {
            out.push((pos, pos + n));
        }
        pos += n;
    }
    out
}

/// 行内代码片：按字符区间映射到每行的矩形，画圆角底色。
///
/// 内边距按实测定：16px 正文里源文的空格推进 4.1px，等宽字符单元 8.5px 而字母
/// 实际墨迹只有约 3–7px（左右各有 ~2.7px 字距）。之前横向各放 3.0px，芯片边框
/// 距相邻汉字只剩 0.3px，等于把空格吞掉、方框直接贴上正文，而代码自己的字离
/// 边框还有 5.7px 空底——看着就是「空盒子挨着正文，字飘在中间」。收到 1.5px 后
/// 两侧各自留出 2.6px 可见空白，芯片也不再吞掉源文空格。
pub const PAD_X: f32 = 1.5;
/// 竖向贴着等宽字形自己的字身框再放 2px：撑满整行会让标题里的代码片变成大方框。
pub const PAD_Y: f32 = 2.0;

/// 行内代码片：按字符区间映射到每行的矩形，画圆角底色。
/// 浅色方案 B 额外描一圈 1px 冷灰边，深色方案 C 不描边。
pub fn inline_code_bg_shapes(
    galley: &egui::Galley,
    origin: egui::Pos2,
    theme: &Theme,
) -> Vec<egui::Shape> {
    let ranges = inline_code_ranges(galley, theme);
    if ranges.is_empty() {
        return Vec::new();
    }
    let bg = theme.inline_code_bg();
    let border = theme.inline_code_border();
    let mut shapes = Vec::new();
    let mut acc = 0usize;
    for row in &galley.rows {
        let n = row.char_count_including_newline().0;
        let (rs, re) = (acc, acc + n);
        acc = re;
        for &(cs, ce) in &ranges {
            let lo = cs.max(rs);
            let hi = ce.min(re);
            if lo >= hi {
                continue;
            }
            let x0 = galley.pos_from_cursor(egui::text::CCursor::new(lo)).left();
            let x1 = galley.pos_from_cursor(egui::text::CCursor::new(hi)).left();
            // 内边距不能越过相邻字形的边界：中文正文里 `文字\`code\`文字` 不留空格
            // 很常见，源文没有空格就没有可放色块的余地，硬放 1.5px 会压到相邻汉字
            // 的墨迹上（实测重叠 1.2–1.5px，看着像错字）。跳过空格找最近的非空白
            // 邻居，用它与代码区间之间的实际空隙钳住内边距。
            let prev_edge = row.glyphs[..lo.saturating_sub(rs).min(row.glyphs.len())]
                .iter()
                .rev()
                .find(|g| !g.chr.is_whitespace())
                .map(|g| g.pos.x + g.advance_width);
            let next_edge = row.glyphs[hi.saturating_sub(rs).min(row.glyphs.len())..]
                .iter()
                .find(|g| !g.chr.is_whitespace())
                .map(|g| g.pos.x);
            let pad_l = PAD_X.min(prev_edge.map(|e| (x0 - e).max(0.0)).unwrap_or(PAD_X));
            let pad_r = PAD_X.min(next_edge.map(|e| (e - x1).max(0.0)).unwrap_or(PAD_X));
            // 竖向贴着等宽字形自己的字身框（基线 ± 该字号的上伸/下延），不再撑满整行。
            // 之前用整行行高（16px 正文那行是 22px），芯片比代码字形本身高出约 4px，
            // 上下各空一截，看起来就是「一个大方框里飘着几个小字母」。
            let mut top = f32::INFINITY;
            let mut bottom = f32::NEG_INFINITY;
            for (gi, gl) in row.glyphs.iter().enumerate() {
                let k = rs + gi;
                if k < lo || k >= hi {
                    continue;
                }
                let desc = (gl.font_height - gl.font_ascent).max(0.0);
                top = top.min(gl.pos.y - gl.font_ascent);
                bottom = bottom.max(gl.pos.y + desc);
            }
            let (ty, by) = if bottom > top {
                (top - PAD_Y, bottom + PAD_Y)
            } else {
                // 区间里一个字形都没有（被折断到别的行等极端情况）：退回行框。
                (1.0, row.row.size.y - 1.0)
            };
            let rect = Rect::from_min_max(
                Pos2::new(x0 - pad_l, row.pos.y + ty),
                Pos2::new(x1.max(x0) + pad_r, row.pos.y + by),
            )
            .translate(origin.to_vec2());
            shapes.push(egui::Shape::rect_filled(rect, 3.0, bg));
            if let Some(c) = border {
                shapes.push(egui::Shape::rect_stroke(
                    rect,
                    3.0,
                    Stroke::new(1.0, c),
                    egui::StrokeKind::Inside,
                ));
            }
        }
    }
    shapes
}

/// 把 RaTeX 图片画到占位字符的位置上。
///
/// 两种竖向摆法：
///
/// - 普通短公式（`tall == false`）：用 `run.baseline` 反推图片顶部，让公式内部
///   基线与周围文字的基线重合，读起来才像「在句子里」；
/// - 撑高了行高的多行公式（行列式、分段函数）：在整行里垂直居中。它的行高是
///   专门为它腾出来的，贴基线会把下半截甩到下一行上去。
///
/// 水平方向按 `ink_dx` 摆：占位段就是按真实墨迹宽度留的，墨迹左缘落在段内。
pub fn math_image_shapes(
    galley: &egui::Galley,
    origin: egui::Pos2,
    runs: &[super::job::InlineMathRun],
    tint: Color32,
    ppp: f32,
) -> Vec<egui::Shape> {
    let mut shapes = Vec::new();
    for run in runs {
        let Some(math) = &run.math else { continue };
        'rows: for row in &galley.rows {
            let Some(glyph) = row.glyphs.iter().find(|g| g.chr == run.marker) else {
                continue;
            };
            let row_top = origin.y + row.pos.y;
            let band = row.row.size.y;
            let x = origin.x + row.pos.x + glyph.pos.x + run.ink_dx;
            let top = if run.tall {
                row_top + (band - run.size.y) * 0.5
            } else {
                // 占位字符的基线 = 行顶 + 字形 y 偏移；公式顶部 = 基线 − 基线高。
                row_top + glyph.pos.y - run.baseline
            };
            let top_left = Pos2::new(x, top);
            for s in markd_ui_shared::math::transform_shapes(
                &math.shapes,
                top_left,
                run.scale,
                tint,
                ppp,
            ) {
                shapes.push(s);
            }
            break 'rows;
        }
    }
    shapes
}

#[allow(clippy::too_many_arguments)]
/// 渲染态按 `inlines` 的遍历顺序收集书签 id，与 `append_inline` 放下的
/// 透明占位字符一一对应。
pub fn bookmark_ids_in_inlines(inlines: &[Inline]) -> Vec<String> {
    fn walk(inlines: &[Inline], out: &mut Vec<String>) {
        for inl in inlines {
            match inl {
                Inline::Anchor(tag) => {
                    for id in crate::anchor::explicit_ids(tag) {
                        if crate::anchor::is_bookmark_id(&id) {
                            out.push(id);
                        }
                    }
                }
                Inline::Strong(v)
                | Inline::Emph(v)
                | Inline::Strike(v)
                | Inline::Highlight(v)
                | Inline::Sup(v)
                | Inline::Sub(v) => walk(v, out),
                Inline::Underline { content, .. } => walk(content, out),
                Inline::Link { label, .. } => walk(label, out),
                Inline::Span { content, .. } => walk(content, out),
                _ => {}
            }
        }
    }
    let mut out = Vec::new();
    walk(inlines, &mut out);
    out
}

/// 计算 galley 里每段字符区间对应的书签标记屏幕矩形（18×18，居中于槽位）。
/// `ids` 非空 = 渲染态（占位字符按顺序与 id 对应）；为空 = 编辑态（直接扫
/// galley 文本里的 `<a id="markd-bookmark-…"></a>` 标签）。
pub fn bookmark_marker_rects(
    galley: &egui::Galley,
    origin: egui::Pos2,
    ids: &[String],
) -> Vec<(String, egui::Rect)> {
    let mut out = Vec::new();
    if !ids.is_empty() {
        // 渲染态：直接按占位字形的实际位置算槽位中心。不能用 `pos_from_cursor`：
        // epaint 把 `extra_letter_spacing` 加在字形之前，游标位置会吞掉前一个槽位
        // 的字距，两个相邻书签的矩形会一宽一窄、负 4px 叠在一起（本机实测）。
        // 槽位 = 上一个字形右缘 → 当前占位字形右缘（含前置字距），总宽 24px。
        let mut idx = 0usize;
        for row in &galley.rows {
            let mut prev_end: Option<f32> = None;
            for g in &row.glyphs {
                let gx0 = row.pos.x + g.pos.x;
                if g.chr == crate::render::BOOKMARK_SLOT_CHAR {
                    if let Some(id) = ids.get(idx) {
                        let x0 = prev_end.unwrap_or(gx0);
                        let x1 = gx0 + g.advance_width;
                        let cx = (x0 + x1) * 0.5;
                        let cy = row.pos.y + row.row.height() * 0.5;
                        out.push((
                            id.clone(),
                            egui::Rect::from_center_size(
                                egui::pos2(origin.x + cx, origin.y + cy),
                                egui::vec2(18.0, 18.0),
                            ),
                        ));
                    }
                    idx += 1;
                }
                prev_end = Some(gx0 + g.advance_width);
            }
        }
        return out;
    }

    // 编辑态：galley 文本里保留 `<a id="markd-bookmark-…"></a>` 标签源码，
    // 标签段被负字距压进 24px 槽位。这里不能再用 `pos_from_cursor` 估算槽位：
    // epaint 把 `extra_letter_spacing` 记在字形前，游标落点和隐藏标签的真实
    // 占位会差出一个字距甚至一个汉字宽度，导致 18px 图标压到前一个字上。
    // 改为直接看标签两侧的真实字形：槽位就是「前一字形右缘 → 后一字形左缘」
    // 之间的空白，图标居中放进去；行首/行尾没有邻居时按 24px 槽位外推。
    const MARKER: f32 = 18.0;
    const SLOT: f32 = crate::render::BOOKMARK_SLOT_WIDTH;
    let slots: Vec<(String, usize, usize)> = crate::anchor::bookmark_tag_spans(galley.text())
        .into_iter()
        .map(|s| (s.id, s.char_start, s.char_end))
        .collect();
    for (id, start, end) in slots {
        let mut acc = 0usize;
        for row in &galley.rows {
            let n = row.char_count_including_newline().0;
            let (rs, re) = (acc, acc + n);
            acc = re;
            if start < re && end > rs {
                let lo = start.saturating_sub(rs);
                let hi = end.saturating_sub(rs).max(lo + 1);
                let glyphs = &row.glyphs;
                let lo_g = lo.min(glyphs.len());
                let hi_g = hi.min(glyphs.len());
                let prev_right = lo_g
                    .checked_sub(1)
                    .and_then(|i| glyphs.get(i))
                    .map(|g| row.pos.x + g.pos.x + g.advance_width);
                let next_left = glyphs.get(hi_g).map(|g| row.pos.x + g.pos.x);
                let (x0, x1) = match (prev_right, next_left) {
                    // 两侧都有字形：图标放进两者之间的真实空隙，确保不压字。
                    (Some(p), Some(n)) if n > p => (p, n),
                    // 行尾标签：从最后一个字形右缘向右留出完整 24px 槽位。
                    (Some(p), None) => (p, p + SLOT),
                    // 行首标签：向左留出 24px 槽位，右缘贴第一个字形。
                    (None, Some(n)) => (n - SLOT, n),
                    // 整行只有标签（或异常空行）：退回标签段自身的字形范围。
                    _ => {
                        let tx0 = glyphs
                            .get(lo_g)
                            .map(|g| row.pos.x + g.pos.x)
                            .unwrap_or(row.pos.x);
                        let tx1 = glyphs
                            .last()
                            .map(|g| row.pos.x + g.pos.x + g.advance_width)
                            .unwrap_or(tx0 + SLOT);
                        (tx0, tx1.max(tx0 + SLOT))
                    }
                };
                let cx = (x0 + x1) * 0.5;
                let cy = row.pos.y + row.row.height() * 0.5;
                out.push((
                    id,
                    egui::Rect::from_center_size(
                        egui::pos2(origin.x + cx, origin.y + cy),
                        egui::vec2(MARKER, MARKER),
                    ),
                ));
                break;
            }
        }
    }
    out
}

/// 记录一次书签 flash（新增 / 跳转后标记外扩光环动画 1.3s）。
pub fn trigger_bookmark_flash(ctx: &egui::Context, id: &str) {
    let now = ctx.input(|i| i.time);
    ctx.memory_mut(|m| {
        m.data
            .insert_temp(egui::Id::unique(("bookmark_flash", id.to_string())), now);
    });
    ctx.request_repaint();
}

/// 书签标记本帧的交互结果：左键点击打开书签弹窗，右键弹删除菜单。
#[derive(Default)]
pub struct BookmarkMarkerEvents {
    pub clicked: Option<String>,
    pub context: Option<(String, egui::Pos2)>,
}

/// 叠画书签标记并处理悬停 / 左键点击 / 右键菜单。
///
/// 标记样式：18×18 紫色圆角方块 + 白色实心书签图标（紫色取自
/// `theme.bookmark_color()`，与书签弹窗及紫色 UI 主题一致），悬停上移 2px、
/// 放大 8% 并加深阴影；新增/跳转后播放 1.3s 外扩光环与轻微脉冲。
pub fn draw_bookmark_markers(
    ui: &egui::Ui,
    theme: &Theme,
    galley: &egui::Galley,
    origin: egui::Pos2,
    block_idx: usize,
    ids: &[String],
) -> BookmarkMarkerEvents {
    let markers = bookmark_marker_rects(galley, origin, ids);
    if markers.is_empty() {
        return BookmarkMarkerEvents::default();
    }
    let now = ui.input(|i| i.time);
    let mut events = BookmarkMarkerEvents::default();
    let mix = |a: Color32, b: Color32, t: f32| {
        let ch = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
        Color32::from_rgba_unmultiplied(
            ch(a.r(), b.r()),
            ch(a.g(), b.g()),
            ch(a.b(), b.b()),
            ch(a.a(), b.a()),
        )
    };
    let bm_color = theme.bookmark_color();
    let bm_hover = if theme.kind.is_dark() {
        mix(bm_color, Color32::WHITE, 0.14)
    } else {
        mix(bm_color, Color32::BLACK, 0.12)
    };
    for (id, base_rect) in markers {
        let resp = ui
            .interact(
                base_rect.expand(2.0),
                egui::Id::unique(("bookmark_marker", block_idx, id.clone())),
                Sense::click(),
            )
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text("点击管理书签 · 右键删除");
        let hovered = resp.hovered();
        let t = ui.ctx().animate_bool_with_time(
            egui::Id::unique(("bookmark_hover", block_idx, id.clone())),
            hovered,
            0.16,
        );
        let flash_start: Option<f64> = ui.ctx().memory(|m| {
            m.data
                .get_temp(egui::Id::unique(("bookmark_flash", id.clone())))
        });
        let flash_p = flash_start
            .map(|s| ((now - s) as f32 / 1.3).clamp(0.0, 1.0))
            .filter(|p| *p < 1.0);
        if flash_p.is_some() {
            ui.ctx().request_repaint();
        }
        // 起始的轻微脉冲（0.35s 内一次正弦放大），之后只剩外扩光环。
        let pulse = flash_p
            .map(|p| {
                if p < 0.35 {
                    (p / 0.35 * std::f32::consts::PI).sin() * 0.12
                } else {
                    0.0
                }
            })
            .unwrap_or(0.0);
        // 悬停只做小幅上移 + 轻微放大（8%），避免放大后的图标和阴影
        // 越过 24px 槽位压到左右相邻文字上。
        let scale = 1.0 + 0.08 * t + pulse;
        let center = base_rect.center() - egui::vec2(0.0, 1.5 * t);
        let r = egui::Rect::from_center_size(center, egui::vec2(18.0 * scale, 18.0 * scale));
        let painter = ui.painter();

        // 阴影：两层层叠模拟模糊，悬停时更远更深，色调跟随主题强调色。
        // 外扩收窄到 1.2px，给槽位两侧留出不被阴影糊到字上的余量。
        let sh = (10.0 + 12.0 * t) as u8;
        painter.rect_filled(
            r.translate(egui::vec2(0.0, 1.8 + 1.6 * t)).expand(1.2),
            egui::CornerRadius::same(8),
            Color32::from_rgba_unmultiplied(bm_color.r(), bm_color.g(), bm_color.b(), sh),
        );
        painter.rect_filled(
            r.translate(egui::vec2(0.0, 1.5 + 1.5 * t)).expand(0.8),
            egui::CornerRadius::same(7),
            Color32::from_rgba_unmultiplied(
                bm_color.r(),
                bm_color.g(),
                bm_color.b(),
                (18.0 + 16.0 * t) as u8 + 10,
            ),
        );

        // flash：外扩光环（前 15% 淡入，之后随扩散淡出）。
        if let Some(p) = flash_p {
            let alpha = if p < 0.15 {
                p / 0.15
            } else {
                (1.0 - (p - 0.15) / 0.85).max(0.0)
            };
            let ring = r.expand(2.0 + 7.0 * p + 2.0 * t);
            painter.rect_stroke(
                ring,
                egui::CornerRadius::same(9),
                egui::Stroke::new(
                    2.0,
                    Color32::from_rgba_unmultiplied(
                        bm_color.r(),
                        bm_color.g(),
                        bm_color.b(),
                        (alpha * 0.5 * 255.0) as u8,
                    ),
                ),
                egui::StrokeKind::Outside,
            );
        }

        // 主体圆角方块 + 白色实心书签图标（矩形上半 + 两片下摆三角形）。
        painter.rect_filled(r, egui::CornerRadius::same(6), mix(bm_color, bm_hover, t));
        let sz = r.width();
        let cx = center.x;
        let hw = sz * 0.29;
        let top = center.y - sz * 0.30;
        let notch = center.y + sz * 0.13;
        let bottom = center.y + sz * 0.32;
        let white = Color32::WHITE;
        painter.rect_filled(
            egui::Rect::from_min_max(egui::pos2(cx - hw, top), egui::pos2(cx + hw, notch)),
            egui::CornerRadius::same(1),
            white,
        );
        painter.add(egui::Shape::convex_polygon(
            vec![
                egui::pos2(cx - hw, notch),
                egui::pos2(cx, notch),
                egui::pos2(cx - hw, bottom),
            ],
            white,
            egui::Stroke::NONE,
        ));
        painter.add(egui::Shape::convex_polygon(
            vec![
                egui::pos2(cx + hw, notch),
                egui::pos2(cx, notch),
                egui::pos2(cx + hw, bottom),
            ],
            white,
            egui::Stroke::NONE,
        ));

        // 右键优先：部分平台/自动化输入右键时也会带上主键标记，先判断
        // secondary 可避免右键误弹「管理书签」弹窗盖住删除菜单。
        if resp.secondary_clicked() {
            let pos = ui
                .input(|i| i.pointer.interact_pos())
                .unwrap_or_else(|| base_rect.center());
            events.context = Some((id.clone(), pos));
        } else if resp.clicked() {
            events.clicked = Some(id);
        }
    }
    events
}

/// 把标题用户样式应用到已排好的行内布局：组合字族、字号、行高、
/// 下划线（主题强调色与文字色混合 58%）、以及整块对齐。
fn apply_heading_style(
    job: &mut LayoutJob,
    style: &crate::theme::HeadingStyle,
    theme: &Theme,
    color: Color32,
) {
    let mix = |a: Color32, b: Color32, t: f32| {
        let f = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
        Color32::from_rgba_unmultiplied(
            f(a.r(), b.r()),
            f(a.g(), b.g()),
            f(a.b(), b.b()),
            f(a.a(), b.a()),
        )
    };
    let underline = mix(theme.accent, color, 0.58);
    for sec in &mut job.sections {
        let f = &mut sec.format;
        let fam = &f.font_id.family;
        if *fam == FontFamily::Monospace {
            // 行内代码保留等宽字族，但继承标题字号与下划线。
            f.font_id.size = style.size * 0.88;
        } else {
            let was_bold =
                style.bold || matches!(fam, FontFamily::Name(n) if n.as_ref() == "markd-bold");
            f.font_id.family = FontFamily::Name(
                crate::theme::heading_family_name(&style.cjk, &style.latin, was_bold).into(),
            );
            f.font_id.size = style.size;
        }
        f.line_height = Some(style.size * style.lh);
        if style.underline && f.underline == egui::Stroke::NONE {
            f.underline = egui::Stroke::new(1.0, underline);
        }
    }
    job.halign = style.align.egui_align();
}

/// 文本块级用户样式：标题或普通正文段落。其余块（引用 / 列表 / 提示框等）
/// 传 `None`，保持主题默认排版。
#[derive(Clone, Copy)]
pub enum TextBlockStyle<'a> {
    Heading(&'a crate::theme::HeadingStyle),
    Paragraph(&'a crate::theme::ParagraphStyle),
}

/// 把「设置 → 段落」的普通正文样式应用到行内布局：中英组合字族、字号、
/// 行高、加粗 / 斜体 / 下划线、对齐、首行缩进（`LayoutSection.leading_space`
/// 只作用于段落第一行，自动换行不缩进）。编辑态与渲染态共用同一口径。
pub fn apply_paragraph_layout(
    job: &mut LayoutJob,
    style: &crate::theme::ParagraphStyle,
    color: Color32,
) {
    for sec in &mut job.sections {
        let f = &mut sec.format;
        // 公式 / 书签这些透明占位段按自身宽度算好了 `extra_letter_spacing`，
        // 改字族或字号会把预留宽度和真实推进量对不上（公式两侧被撑出大段空白）。
        // 占位段的行高已由公式构建器按需设置，这里原样保留。
        if f.color.a() == 0 || f.extra_letter_spacing != 0.0 {
            continue;
        }
        let fam = &f.font_id.family;
        if *fam == FontFamily::Monospace {
            f.font_id.size = style.size * 0.88;
        } else {
            let was_bold =
                style.bold || matches!(fam, FontFamily::Name(n) if n.as_ref() == "markd-bold");
            f.font_id.family = FontFamily::Name(
                crate::theme::heading_family_name(&style.cjk, &style.latin, was_bold).into(),
            );
            f.font_id.size = style.size;
        }
        if style.italic {
            f.italics = true;
        }
        f.line_height = Some(style.size * style.lh);
        if style.underline && f.underline == egui::Stroke::NONE {
            f.underline = egui::Stroke::new(1.0, color);
        }
    }
    if let Some(first) = job.sections.first_mut() {
        first.leading_space += style.indent * style.size;
    }
    job.halign = style.align.egui_align();
}

pub fn text_response(
    ui: &mut egui::Ui,
    inlines: &[Inline],
    theme: &Theme,
    size: f32,
    color: Color32,
    bold: bool,
    env: &mut RenderEnv<'_>,
    idx: usize,
    heading: Option<TextBlockStyle<'_>>,
) -> egui::Response {
    let mut math = MathBuild {
        ctx: env.ctx,
        images: &mut *env.images,
        max_width: ui.available_width().min(env.max_width),
        runs: Vec::new(),
        unit: None,
    };
    let mut job = build_layout_with_math(inlines, theme, size, color, bold, &mut math);
    let math_runs = std::mem::take(&mut math.runs);
    drop(math);
    if let Some(style) = heading {
        match style {
            TextBlockStyle::Heading(style) => apply_heading_style(&mut job, style, theme, color),
            TextBlockStyle::Paragraph(style) => apply_paragraph_layout(&mut job, style, color),
        }
    }
    // 先占一个绘制槽：行内代码片与跨块选区底色都要垫在文字下层
    // （在 Label 之前画），否则会盖住文字。
    let bg_slot = ui.painter().add(egui::Shape::Noop);
    let (resp, galley) = layout_label(ui, job, env.max_width, Sense::click_and_drag());
    // galley 的原点：文字真正开始的位置。行带向左扩到圆点/缩进后，
    // resp.rect.min 不再等于它，所有字符下标换算与底色绘制都必须用这个。
    let text_origin = resp.rect.min;
    // 公式图片画在文字上层；占位字符本身是透明的。
    let math_slot = ui.painter().add(egui::Shape::Noop);
    let math_shapes = math_image_shapes(
        &galley,
        resp.rect.min,
        &math_runs,
        color,
        ui.ctx().pixels_per_point(),
    );
    if !math_shapes.is_empty() {
        ui.painter().set(math_slot, egui::Shape::Vec(math_shapes));
    }
    // 行带（line band）：命中与高亮的横向范围。左端取本行所在内容列的左缘——
    // 列表圆点、任务复选框、有序标记、引用缩进都排在文字左边，指针落在那片
    // 空白时用户认为自己在「这一行」上，必须能锚定/延伸选区，高亮也要铺过去；
    // 右端取可用宽度右缘，行尾空白同样属于这一行。
    // galley 原点（resp.rect.min）单独保留给 cursor_from_pos 与高亮换算，
    // 不能跟着行带左移，否则字符下标整体错位。
    let band_left = ui.min_rect().left().min(resp.rect.min.x);
    let band_right = ui.max_rect().right().max(resp.rect.max.x);
    // 行带交互热区：只管「文字右侧到行带右缘」这一段（行尾空白，Typora 行为）。
    // 两个方向都不能扩大：
    // - 不能压住文字本身。egui 命中测试里后注册的控件抢走前一个的点击，一条盖在
    //   文字上的热区（哪怕只 sense 拖动）会让文字 Label 的 clicked 恒为 false，
    //   实测表现是「点正文毫无反应，只有点行尾空白才进编辑」。文字自己的点击与
    //   拖动由 Label 的 resp 负责。
    // - 不能压住左边的列表圆点 / 任务复选框 / 有序标记，否则一次点击点不到复选框。
    //   那一片的拖选命中不靠控件，走下面的 band_hit 判定。
    // 不能用 rect.top 参与 Id：悬停/按下时布局可能上下浮动 1–2px，
    // Id 一变 egui 就认为按下和松开不是同一个控件，clicked 永远为 false，
    // 表现就是「第一次点击只让块动一下、第二次才进入编辑」。
    let row_rect = Rect::from_min_max(
        Pos2::new(resp.rect.max.x, resp.rect.min.y),
        Pos2::new(band_right, resp.rect.bottom()),
    );
    let ext = ui
        .interact(
            row_rect,
            egui::Id::unique(("row_ext", idx)),
            Sense::click_and_drag(),
        )
        .on_hover_cursor(egui::CursorIcon::Text);
    let resp = resp.union(ext);
    // 跨块拖选：在渲染态块上按住拖动，锚定/更新全局选区（show_editor 帧末聚合）。
    // 锚定必须在按下帧立即做（button_pressed）：egui 的 drag_started 晚一帧
    // 触发，那时指针已移到终点，起点字符就丢了。拖进别的块时由
    // 「选区进行中 + 指针压在本块上」的判定接棒上报，选区才能跨块延伸。
    //
    // 终点只由「指针当前压在哪个块上」决定，不能用 resp.dragged()：
    // egui 把 drag 归给按下的起始块，拖动期间它每帧都上报；块按 idx 升序渲染，
    // 向上拖时起始块的上报晚于指针所在块，聚合时会把终点覆盖回起始块——
    // 表现为选区漏掉指针上方的段落（看上去没选中、也复制不到）。
    let raw_pointer = ui.input(|i| i.pointer.interact_pos());
    // 拖选时把越界指针钳进视口：鼠标甩到可视区域外时，越界点往往落在块与块
    // 之间的空档（或文档末尾之后），没有块能命中，选区就不再延伸。钳到视口
    // 边缘后，配合 show_editor 的越界自动滚动，滚到哪儿就选到哪儿。
    //
    // 但「按下」不能钳：点工具条/菜单时指针在视口上方，钳下来会落到最上面的
    // 块上，凭空建立 (0, 7) 这种零长度选区，把用户真正的拖选覆盖掉——表现就是
    // 拖选好文字再点「引用/列表」等按钮，格式加到了错误的位置。
    let clip = ui.clip_rect();
    let in_viewport = raw_pointer.is_some_and(|p| clip.contains(p));
    let pointer = raw_pointer.map(|p| {
        if in_viewport {
            p
        } else {
            // 子 Ui 在折叠/展开动画途中可能被临时裁成不足 2px 高：钳制区间取非退化值，避免 min > max。
            let lo = clip.top();
            let hi = clip.bottom().max(lo);
            Pos2::new(p.x, p.y.clamp(lo, hi))
        }
    });
    let pointer_down = ui.input(|i| i.pointer.primary_down());
    let pressed_now = ui.input(|i| i.pointer.button_pressed(egui::PointerButton::Primary));
    // 按下点必须在编辑区里：鼠标按在工具条 / 菜单上时，即使指针被钳进视口、
    // 又恰好压在某一行上，也不能修改正文选区。否则点「引用」等按钮时，
    // 选区终点会被改成工具条正下方那一行的字符，看起来选区突然变大/移位。
    // 视口边缘的块可能只露出一半，按在它上面时 press_origin 会落在 clip
    // 之外。这里给编辑区留一点容差，否则从贴着视口顶部的标题起拖会完全
    // 建立不了选区（用户反馈的「有时候怎么拖都选不中」）。
    let press_area = clip.expand2(egui::vec2(48.0, 8.0));
    let press_origin = ui.input(|i| i.pointer.press_origin());
    let press_in_viewport = press_origin.is_some_and(|p| press_area.contains(p));
    // 「指针压在本行上」横向按行带算，含左边那片圆点/复选框空白：那里没有控件
    // 热区（见上），但指针停在那儿用户就是在拖这一行，端点得跟过来
    // （cursor_from_pos 会把 x 钳到行首，即第 0 个字符）。只用 resp.rect 判定的话
    // 会漏给「按 y 取整块块尾」的兜底，表现为拖到某一行行首却选不上。
    let over_this = pointer.is_some_and(|p| {
        p.y >= resp.rect.top() && p.y <= resp.rect.bottom() && p.x >= band_left && p.x <= band_right
    });
    // 锚定必须用「锁定的按下点」press_origin，而不是当前 pointer：按下帧当前指针
    // 常因事件批处理已微移、或落在块间距/视口边缘，导致 over_this 判定失败——
    // 那一帧一旦没锚定，后面就只能用上一次点击的 last_cursor 兜底，选区就跑到
    // 别的块去了（用户反馈的「时出现时不出现、选区乱跑」）。
    // 竖直方向按 ±3px 容差命中（正好铺满块间 6px 空档、彼此不重叠），横向按
    // 行带来：从内容列左缘（列表圆点、任务复选框、缩进）一直铺到可用宽度右缘。
    // 之前横向起点取文字 galley 的左缘，嵌套列表越深、圆点与缩进那片空白越宽，
    // 按在那儿就一个块都不命中，选区既不锚定也不延伸（用户截图的「有些拖不动」）。
    let press_hit = press_origin.is_some_and(|p| {
        p.y >= resp.rect.top() - 3.0
            && p.y <= resp.rect.bottom() + 3.0
            && p.x >= band_left
            && p.x <= band_right
    });
    let press_on_ui_layer = press_origin.is_some_and(|p| pointer_on_ui_layer(ui, p));
    if pressed_now && press_in_viewport && press_hit && press_on_ui_layer {
        if let Some(p) = press_origin {
            let local = p - text_origin;
            let (cell, caret) = press_cells(&galley, local);
            // 先把「按下点落在哪个字」报给编辑器，锚点按拖动方向取左界/右界；
            // 只报插入点的话，按在字符右半边会把按下那个字漏掉。
            env.actions.push(Action::PressCell(idx, cell, caret));
            env.actions.push(Action::CrossDrag(idx, caret, true));
        }
    } else if !pressed_now
        && press_in_viewport
        && env.cross_sel.is_some()
        && pointer_down
        && over_this
        && pointer.is_some_and(|p| pointer_on_ui_layer(ui, p))
    {
        if let Some(p) = pointer {
            let local = p - text_origin;
            let c = galley.cursor_from_pos(local).index.0;
            env.actions.push(Action::CrossDrag(idx, c, false));
        }
    } else if !pressed_now
        && press_in_viewport
        && pointer_down
        && in_viewport
        && over_this
        && pointer.is_some_and(|p| pointer_on_ui_layer(ui, p))
    {
        // 拖动起点不在渲染态块上（最常见：起点在活动块的 TextEdit 里，被它
        // 吃掉了按下事件），拖到本块时才建立跨块选区：以活动块的光标为锚点。
        // 没有这条，从编辑态段落往下拖就完全选不中（用户反馈的"断断续续"）。
        if let Some(p) = pointer {
            let local = p - text_origin;
            let c = galley.cursor_from_pos(local).index.0;
            env.actions.push(Action::ShiftClick(idx, c));
        }
    }
    // 跨块选区底色：本块被选区覆盖时，按选中字符区间收集高亮矩形，
    // 最后填进前面预留的槽位（垫在文字下层）。
    let mut sel_shapes: Vec<egui::Shape> = Vec::new();
    let text_len = galley.text().chars().count();
    if let Some((s0, e0)) = cross_sel_chars(env.cross_sel, idx, text_len) {
        sel_shapes = selection_shapes(
            &galley,
            text_origin,
            (s0, e0),
            theme.selection,
            Some((band_left, band_right)),
        );
    }
    // 批注：新版黄色高亮 + 2px 底边，位置批注画黄色聊天气泡徽标；悬停弹 318px
    // 新版预览卡。预览卡本身可交互——鼠标从批注移到卡片上时用短暂的上下文状态
    // 保持同一条批注的预览（对齐参考页 130ms 显示 / 160ms 隐藏的悬停接力），
    // 点预览卡直接打开管理弹窗。
    let mut annotations = Vec::new();
    let mut ann_pos = 0usize;
    collect_annotation_ranges(inlines, &mut annotations, &mut ann_pos);
    let peek_key = egui::Id::unique("markd_annotation_peek_state");
    // 命中口径：鼠标压在文字批注的正文上，或压在位置批注的聊天气泡徽标上。
    let ann_hit_at = |p: egui::Pos2| -> Option<&Annotation> {
        let idx = galley.cursor_from_pos(p - text_origin).index.0;
        annotations.iter().find(|a| {
            let marker_hit = annotation_marker_rect(&galley, text_origin, a)
                .is_some_and(|r| r.expand(3.0).contains(p));
            let text_hit = !a.pin && a.end > a.start && idx >= a.start && idx <= a.end;
            marker_hit || text_hit
        })
    };
    let hovered_ann = if annotations.is_empty() || pointer_down || env.cross_sel.is_some() {
        None
    } else {
        let direct = pointer
            .filter(|p| resp.rect.contains(*p))
            .filter(|p| pointer_on_ui_layer(ui, *p))
            .and_then(ann_hit_at)
            .cloned();
        if direct.is_some() {
            direct
        } else {
            pointer.and_then(|p| {
                let state = ui
                    .ctx()
                    .data(|d| d.get_temp::<(Annotation, egui::Rect, f64)>(peek_key));
                state.and_then(|(ann, rect, t)| {
                    let now = ui.ctx().input(|i| i.time);
                    if now - t <= 0.28 && rect.contains(p) {
                        annotations
                            .iter()
                            .find(|a| same_annotation(a, &ann))
                            .cloned()
                    } else {
                        None
                    }
                })
            })
        }
    };
    let mut bg_shapes = annotation_shapes(
        &galley,
        text_origin,
        &annotations,
        theme,
        hovered_ann.as_ref(),
    );
    // 代码片 / 标签胶囊垫底、选区叠在上面（同一槽位里后画的在上层）。
    bg_shapes.extend(inline_code_bg_shapes(&galley, text_origin, theme));
    let tag_hover = if pointer_down || env.cross_sel.is_some() {
        None
    } else {
        pointer
            .filter(|p| resp.rect.contains(*p))
            .filter(|p| pointer_on_ui_layer(ui, *p))
    };
    bg_shapes.extend(tag_bg_shapes(&galley, text_origin, theme, tag_hover));
    bg_shapes.extend(sel_shapes);
    if !bg_shapes.is_empty() {
        ui.painter().set(bg_slot, egui::Shape::Vec(bg_shapes));
    }
    if let Some(ann) = &hovered_ann {
        let rect = if ann.pin {
            annotation_pin_rect(&galley, text_origin, ann)
        } else {
            annotation_rect(&galley, text_origin, ann)
        };
        if let Some(rect) = rect {
            let now = ui.ctx().input(|i| i.time);
            let (tip_rect, tip_clicked) = show_annotation_tip(ui.ctx(), theme, ann, rect);
            ui.ctx()
                .data_mut(|d| d.insert_temp(peek_key, (ann.clone(), tip_rect, now)));
            if tip_clicked {
                env.actions.push(Action::CommentClick(ann.id.clone()));
                return resp;
            }
        }
    }
    // 点击批注正文/标记：打开批注管理弹窗并聚焦这条批注（对齐参考页
    // `cmNormalizeComments(); commentManager(cm.dataset.cid)`）。必须在普通
    // 点击进入编辑态之前处理，否则点批注会直接把块切成 TextEdit。
    let ann_clicked = if annotations.is_empty()
        || pointer_down
        || env.cross_sel.is_some()
        || !ui.input(|i| i.pointer.primary_clicked())
    {
        None
    } else {
        pointer
            .filter(|p| resp.rect.contains(*p))
            .filter(|p| pointer_on_ui_layer(ui, *p))
            .and_then(ann_hit_at)
            .filter(|a| !a.note.trim().is_empty())
            .cloned()
    };
    if let Some(ann) = ann_clicked {
        env.actions.push(Action::CommentClick(ann.id.clone()));
        return resp;
    }
    // 书签标记：叠在文字上层并独立感应点击；命中后直接打开书签弹窗，
    // 不再把这次点击当成「激活块 / 放光标」。
    let bookmark_ids = bookmark_ids_in_inlines(inlines);
    let bookmark_hit = draw_bookmark_markers(ui, theme, &galley, text_origin, idx, &bookmark_ids);
    if let Some((id, pos)) = bookmark_hit.context {
        env.actions.push(Action::BookmarkContextMenu(id, pos));
        return resp;
    }
    if let Some(id) = bookmark_hit.clicked {
        env.actions.push(Action::BookmarkClick(id));
        return resp;
    }
    // 双击选词 / 三击选整段 / Shift+点击扩选。必须在普通 clicked 之前处理：
    // egui 里双击的第二击也会触发 clicked，命中后直接 return，避免叠加 Caret。
    if let Some(p) = ui.input(|i| i.pointer.interact_pos()) {
        let local = p - text_origin;
        let char_idx = galley.cursor_from_pos(local).index.0;
        let text: Vec<char> = galley.text().chars().collect();
        if resp.triple_clicked() {
            // 三击：选中整个块（整行/整段）
            env.actions.push(Action::BlockSel(idx));
            return resp;
        }
        if resp.double_clicked() {
            // 双击：选中点击处的词（连续字母/数字/汉字；标点只选该字符）
            let (a, z) = word_bounds(&text, char_idx);
            env.actions.push(Action::WordSel(idx, a, z));
            return resp;
        }
        if resp.clicked() && ui.input(|i| i.modifiers.shift) {
            // Shift+点击：从光标位置到点击位置之间全部选中（不用按住拖动）
            env.actions.push(Action::ShiftClick(idx, char_idx));
            return resp;
        }
    }
    if resp.clicked() {
        if let Some(p) = ui.input(|i| i.pointer.interact_pos()) {
            let local = p - text_origin;
            let cursor = galley.cursor_from_pos(local);
            let char_idx = cursor.index.0;
            // 行内标签：点击胶囊任意位置（含左右内边距）都把光标放进标签中间，
            // 进入编辑态保持井号胶囊样式，并通知 app 打开标签背景色弹窗。
            if let Some(wr) = wiki_at(inlines, char_idx) {
                let rows = tag_content_rows(&galley, text_origin, wr.start, wr.end);
                let hit = rows
                    .iter()
                    .any(|(r, _)| r.expand2(Vec2::new(8.0, 3.0)).contains(p));
                if hit && !rows.is_empty() {
                    let mut union = rows[0].0;
                    for (r, _) in &rows[1..] {
                        union = union.union(*r);
                    }
                    let mid = rows[0].1;
                    env.actions.push(Action::Caret(idx, mid - text_origin));
                    env.actions.push(Action::OpenTagPop {
                        block: idx,
                        ordinal: wr.ordinal,
                        spec: wr.spec.clone(),
                        rect: union.expand2(Vec2::new(7.0, 2.0)),
                    });
                    return resp;
                }
            }
            // 链接：Cmd/Ctrl+点击才跳转；普通点击只激活编辑并露出该链接的
            // Markdown 源码（见 inline_job），方便直接改地址。
            if let Some(url) = link_at(inlines, char_idx)
                && ui.input(|i| i.modifiers.command || i.modifiers.ctrl)
            {
                env.actions.push(Action::OpenLink(url));
                return resp;
            }
            env.actions.push(Action::Caret(idx, local));
        }
    }
    let _ = idx;
    resp
}

/// 跨块选区在某个块上的字符区间 [start, end)（相对该块的所见文本）。
/// 块不在选区范围内返回 None。
pub fn cross_sel_chars(
    sel: Option<(usize, usize, usize, usize)>,
    idx: usize,
    text_len: usize,
) -> Option<(usize, usize)> {
    let (a, ac, b, bc) = sel?;
    let (start_b, start_c, end_b, end_c) = if (a, ac) <= (b, bc) {
        (a, ac, b, bc)
    } else {
        (b, bc, a, ac)
    };
    if idx < start_b || idx > end_b {
        return None;
    }
    let s0 = if idx == start_b {
        start_c.min(text_len)
    } else {
        0
    };
    let e0 = if idx == end_b {
        end_c.min(text_len)
    } else {
        text_len
    };
    (s0 < e0).then_some((s0, e0))
}

/// 按字符区间 [start, end) 收集 galley 每一行的选区矩形。
/// 渲染态 text_response 与编辑态活动块（自己画选区高亮）共用。
///
/// `band = Some((左, 右))` 时按「行带」铺色：某行的开头被选中就从行带左缘画起
/// （覆盖列表圆点、任务复选框、缩进那片空白）；只有当该行末尾的显式换行符本身
/// 也在选区内（`row.ends_with_newline`）时，右缘才铺到行带右缘。软折行和段落
/// 最后一行即使文字全选中，也只铺到该行最后一个字的右缘——否则选区右边会甩出
/// 一条几百像素宽的纯空白蓝带，看起来像多选了一整片空白。不传 `band` 时只按字形宽度画。
pub fn selection_shapes(
    galley: &egui::Galley,
    origin: Pos2,
    (start, end): (usize, usize),
    color: Color32,
    band: Option<(f32, f32)>,
) -> Vec<egui::Shape> {
    let text_len = galley.text().chars().count();
    let s0 = start.min(text_len);
    let e0 = end.min(text_len);
    if s0 >= e0 {
        return Vec::new();
    }
    // 行带坐标换到 galley 局部系（下面所有矩形都按 origin 平移）。
    let band_local = band.map(|(l, r)| (l - origin.x, r - origin.x));
    let mut shapes = Vec::new();
    let mut acc = 0usize;
    for row in &galley.rows {
        let n = row.char_count_including_newline().0;
        let (rs, re) = (acc, acc + n);
        acc = re;
        let lo = s0.clamp(rs, re);
        let hi = e0.clamp(rs, re);
        if hi <= lo {
            // 整行被跨过的空行（只有换行符）：有行带就铺满整带，否则画一小段行首。
            if s0 <= rs && e0 >= re {
                let (x0, x1) = match band_local {
                    Some((l, r)) => (l, r),
                    None => (0.0, 6.0),
                };
                let rect = Rect::from_min_max(
                    Pos2::new(x0, row.pos.y),
                    Pos2::new(x1, row.pos.y + row.row.size.y.max(1.0)),
                )
                .translate(origin.to_vec2());
                shapes.push(egui::Shape::rect_filled(rect, 0.0, color));
            }
            continue;
        }
        // egui 的 pos_from_cursor 是「插入点」矩形（零宽）：索引 i
        // 的 x 是第 i 个字符的左边界。所以选中延伸到行末时要用
        // 边界 re（最后一字之后的插入点），不能用 re-1 的右缘——
        // 那样每行最后一个字永远少一截、不被高亮覆盖。
        let x0 = if lo == rs {
            band_local.map(|(l, _)| l)
        } else {
            None
        }
        .unwrap_or_else(|| galley.pos_from_cursor(egui::text::CCursor::new(lo)).left());
        let x1 = if e0 >= re && row.ends_with_newline {
            band_local.map(|(_, r)| r)
        } else {
            None
        }
        .unwrap_or_else(|| galley.pos_from_cursor(egui::text::CCursor::new(hi)).left());
        let rect = Rect::from_min_max(
            Pos2::new(x0, row.pos.y),
            Pos2::new(x1.max(x0), row.pos.y + row.row.size.y),
        )
        .translate(origin.to_vec2());
        shapes.push(egui::Shape::rect_filled(rect, 0.0, color));
    }
    shapes
}

/// 原生 TextEdit 选区里被完整选中的空白行，补一条整行宽的选区底色。
///
/// egui 自己的选区绘制对空行只按换行符宽度画半行高的一小条（`newline_size =
/// row.height() * 0.5`），全选文档或代码块时看起来像左侧凭空多了一根竖条，
/// 用户看不出这一行也被选中了。这里只针对「整行被选中且没有可见字符」的行，
/// 在 TextEdit 绘制之后叠一条整行宽底色（空行没有文字，不会盖住内容）。
pub fn selected_empty_row_bands(
    galley: &egui::Galley,
    origin: Pos2,
    (start, end): (usize, usize),
    band_x0: f32,
    band_x1: f32,
    color: Color32,
) -> Vec<egui::Shape> {
    let (s0, e0) = if start <= end {
        (start, end)
    } else {
        (end, start)
    };
    if s0 >= e0 || band_x1 <= band_x0 {
        return Vec::new();
    }
    let mut shapes = Vec::new();
    let mut acc = 0usize;
    for row in &galley.rows {
        let n = row.char_count_including_newline().0;
        let (rs, re) = (acc, acc + n);
        acc = re;
        if n == 0 || s0 > rs || e0 < re {
            continue;
        }
        if !row.glyphs.iter().all(|g| g.chr.is_whitespace()) {
            continue;
        }
        let rect = Rect::from_min_max(
            Pos2::new(band_x0, origin.y + row.pos.y),
            Pos2::new(band_x1, origin.y + row.pos.y + row.row.size.y.max(1.0)),
        );
        shapes.push(egui::Shape::rect_filled(rect, 0.0, color));
    }
    shapes
}

/// 编辑态 galley 的逐字符标记：(是否不算所见文本, 字符)。
///
/// 两条判据，任一成立就算标记：
/// 1. inline_job 用 0.1px 透明字藏起来了（字号 ≤ 0.5）；
/// 2. 这个字符在所见文本（`plain`）里**对不上**——所见文本是按同样的顺序把
///    源码里的正文挑出来，所以把 `plain` 当子序列去和 galley 的可见字符对表，
///    对不上的就是标记。
///
/// 只看字号不够：`<span style=…>` 是**故意**露在编辑态里方便改样式的，`<u>`、
/// `[[双链]]`、`$公式$`、`[^脚注]`、`![图](…)`、硬换行留下的两个空格更是没有
/// 隐藏分支。它们露着也被算成「可见字符」时，galley 下标换算所见下标就整体
/// 偏后，拖选/剪切会多删选区后面好几个字（用户反馈的「剪切内容超出选中部分」）。
fn glyph_flags(galley: &egui::Galley, plain: &str) -> Vec<(bool, char)> {
    let text = galley.text();
    let chars: Vec<char> = text.chars().collect();
    // 先把「0.1px 隐藏」按字符下标铺开：sections 覆盖整段文本，顺序与字符一致。
    let mut tiny = vec![false; chars.len()];
    let mut at = 0usize;
    for sec in &galley.job.sections {
        let n = text[sec.byte_range.start.0..sec.byte_range.end.0]
            .chars()
            .count();
        if sec.format.font_id.size <= 0.5 {
            for f in tiny.iter_mut().skip(at).take(n) {
                *f = true;
            }
        }
        at += n;
    }
    let mut out: Vec<(bool, char)> = Vec::with_capacity(chars.len());
    let mut p = plain.chars().peekable();
    let mut i = 0usize;
    while i < chars.len() {
        if tiny[i] {
            out.push((true, chars[i]));
            i += 1;
            continue;
        }
        // `<br>`：所见文本里它是一个空格（`Inline::Break`）。
        if let Some(n) = super::job::break_tag_at(&chars, i) {
            if p.peek() == Some(&' ') {
                p.next();
            }
            for ch in &chars[i..i + n] {
                out.push((true, *ch));
            }
            i += n;
            continue;
        }
        match p.peek() {
            // 换行符对应所见文本里的空格。
            Some(&' ') if chars[i] == '\n' => {
                p.next();
                out.push((false, chars[i]));
            }
            Some(&w) if w == chars[i] => {
                p.next();
                out.push((false, chars[i]));
            }
            _ => out.push((true, chars[i])),
        }
        i += 1;
    }
    out
}

/// 编辑态缓冲区下标 → 所见文本（plain）下标。
/// 跨块选区的字符坐标以「所见文本」计，按下点/终点必须先换算，
/// 否则 `**粗体**` 这类块会把锚点算到标记上（多选/漏选）。
pub fn plain_char_index(galley: &egui::Galley, plain: &str, buffer_idx: usize) -> usize {
    let mut visible = 0usize;
    let mut seen = 0usize;
    for (hidden, _) in glyph_flags(galley, plain) {
        if seen == buffer_idx {
            break;
        }
        seen += 1;
        if !hidden {
            visible += 1;
        }
    }
    visible
}

/// 所见文本区间 [start, end) → 编辑态缓冲区区间。
pub fn buffer_char_range(
    galley: &egui::Galley,
    plain: &str,
    (start, end): (usize, usize),
) -> (usize, usize) {
    let mut visible = 0usize;
    let mut bstart: Option<usize> = None;
    let mut bend = galley.text().chars().count();
    for (i, (hidden, _)) in glyph_flags(galley, plain).into_iter().enumerate() {
        if hidden {
            continue;
        }
        if bstart.is_none() && visible == start {
            bstart = Some(i);
        }
        visible += 1;
        if visible == end {
            bend = i + 1;
        }
    }
    let bstart = bstart.unwrap_or(bend);
    (bstart.min(bend), bend)
}

/// 按下点（galley 局部坐标）落在哪个字符格里：返回 `(格下标, 最近插入点)`。
///
/// egui 的 `cursor_from_pos` 取的是「最近的插入点」——按在一个字的右半边，
/// 光标就落到该字之**后**。拖选锚点若直接用这个光标，按下那个字就不在选区里，
/// 表现为「从前往后拖，第一个字没选中」「从后往前拖，最后一个字没选中」。
/// 所以按下时把字符格一并记下，起拖后按拖动方向决定锚点取格左界还是格右界
/// （见 `editor::PressHit::anchor`）。
///
/// 两处都按 galley 字符下标计：编辑态 galley 含隐藏标记，调用方再用
/// `plain_char_index` 换成所见文本下标。按在行尾右侧的空白里时没有字符格，
/// 格下标等于该行最后一个字之后的位置（`cell == caret`）。
pub fn press_cells(galley: &egui::Galley, local: egui::Vec2) -> (usize, usize) {
    let max = galley.text().chars().count();
    let caret = galley.cursor_from_pos(local).index.0.min(max);
    // 行按**竖直位置**选，不能按光标下标推：多行文本（代码块）里光标下标落在
    // 上一行的换行符上时，按下标选行会把下一行的 x 拿去和上一行的字比，格点
    // 一路退到行首。y 的判定与 cursor_from_pos 同口径：行内优先，否则取最近行。
    let row_dist = |row: &egui::epaint::text::PlacedRow, y: f32| -> f32 {
        let (top, bottom) = (row.min_y(), row.max_y());
        if y < top {
            top - y
        } else if y > bottom {
            y - bottom
        } else {
            0.0
        }
    };
    let best = galley
        .rows
        .iter()
        .map(|row| row_dist(row, local.y))
        .fold(f32::INFINITY, f32::min);
    let mut acc = 0usize;
    for row in &galley.rows {
        if row_dist(row, local.y) <= best {
            // 字符格只在这一行里找：第一个「右缘还在指针右侧」的字就是它。
            let x = local.x - row.pos.x;
            let cell = row
                .glyphs
                .iter()
                .position(|g| x < g.max_x())
                .unwrap_or(row.glyphs.len());
            return (acc + cell, caret);
        }
        acc += row.char_count_including_newline().0;
    }
    (max, max)
}

/// 双击选词的词边界：从字符下标 pos 向两侧扩展。
/// 连续的字母/数字/汉字（含下划线）算一个词；空白/标点只选单个字符。
pub fn word_bounds(text: &[char], pos: usize) -> (usize, usize) {
    if text.is_empty() {
        return (0, 0);
    }
    let pos = pos.min(text.len() - 1);
    let is_word = |c: char| c.is_alphanumeric() || c == '_';
    if is_word(text[pos]) {
        let mut a = pos;
        while a > 0 && is_word(text[a - 1]) {
            a -= 1;
        }
        let mut z = pos + 1;
        while z < text.len() && is_word(text[z]) {
            z += 1;
        }
        (a, z)
    } else {
        (pos, pos + 1)
    }
}
