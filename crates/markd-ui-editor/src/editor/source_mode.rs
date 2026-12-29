//! 源码模式：整篇文档用一个多行编辑器显示，带行号与光标行底色。
//!
//! 从 `view::show_editor` 中抽出，行为保持不变。

use super::*;

/// 源码模式的派生数据，按文档修订号缓存。
///
/// 1000 万字实测每帧要付：整篇源码拷贝 19ms + 全文行首表 28ms + 最长行宽度 30ms
/// + 全文行号表 26ms（`MARKD_STRESS=1 cargo test stress_source_parts`）。这四项
/// 都只在「文档真的改过」时才需要重算，静置和滚动时纯属白扫——源码模式一帧
/// 113ms（8 帧/秒）就是这么来的。
#[derive(Debug)]
pub struct SourceCache {
    /// 派生数据对应的文档修订号；`u64::MAX` = 还没算过。
    rev: u64,
    /// 算 `content_w` 时用的正文字号：字号变了宽度就作废。
    mono: f32,
    /// 整篇源码。`TextEdit` 要 `&mut dyn TextBuffer`，每帧把它借出去、帧末放回。
    src: String,
    /// 每个源码行首字符的下标（`CCursor` 按 char 计数）。
    starts: Vec<usize>,
    /// 每个源码行首的字节下标，用来切出视口内的文本片段。
    byte_starts: Vec<usize>,
    /// 全文字符数。
    chars: usize,
    /// 最长行的估算宽度，决定编辑框撑多宽、横向滚动能滚多远。
    content_w: f32,
    /// 每一行的估算宽度（与 `starts` 一一对应）。增量编辑只重算改动涉及的行，
    /// 不必每次按键都扫全文 1000 万字符求最长行。
    line_widths: Vec<f32>,
    /// 上一帧实测的「光标行 (行号, 行顶 y, 行高)」。光标行底色必须垫在文字下层，
    /// 只能在 `TextEdit` 之前画，所以只能用上一帧的行几何（滞后一帧，不可见）。
    band: Option<(usize, f32, f32)>,
    /// 计算自动换行行数时用的正文列宽（`0` = 当前未开启换行布局）。
    wrap_width: f32,
    /// 每个源码行在自动换行后占几个视觉行（与 `starts` 一一对应）。
    wrap_rows: Vec<usize>,
    /// 视觉行前缀和：`wrap_prefix[i]` 是源码行 `i` 之前累计的视觉行数，
    /// 长度 = `starts.len() + 1`。虚拟切片只靠它二分，不扫描全文。
    wrap_prefix: Vec<usize>,
}

impl Default for SourceCache {
    fn default() -> Self {
        Self {
            rev: u64::MAX,
            mono: 0.0,
            src: String::new(),
            starts: vec![0],
            byte_starts: vec![0],
            chars: 0,
            content_w: 0.0,
            line_widths: Vec::new(),
            band: None,
            wrap_width: 0.0,
            wrap_rows: Vec::new(),
            wrap_prefix: vec![0],
        }
    }
}

impl SourceCache {
    pub(in crate::editor) fn minimap_line_count(&self) -> usize {
        self.starts.len()
    }

    pub(in crate::editor) fn minimap_line_width(&self, idx: usize) -> f32 {
        self.line_widths.get(idx).copied().unwrap_or(0.0)
    }

    pub(in crate::editor) fn minimap_max_width(&self) -> f32 {
        self.content_w
    }
}

fn width_coeff(c: char) -> f32 {
    if c.is_ascii() { 0.62 } else { 1.25 }
}

fn line_width(line: &str, mono: f32) -> f32 {
    let w: f32 = line.chars().map(width_coeff).sum();
    w * mono
}

fn common_edit_bounds(old: &str, new: &str) -> (usize, usize) {
    if old == new {
        return (old.len(), 0);
    }
    let (ob, nb) = (old.as_bytes(), new.as_bytes());
    let max = ob.len().min(nb.len());
    let mut cp = 0usize;
    while cp < max && ob[cp] == nb[cp] {
        cp += 1;
    }
    while cp > 0 && (!old.is_char_boundary(cp) || !new.is_char_boundary(cp)) {
        cp -= 1;
    }
    let mut cs = 0usize;
    while cs < max.saturating_sub(cp) && ob[ob.len() - 1 - cs] == nb[nb.len() - 1 - cs] {
        cs += 1;
    }
    while cs > 0 && (!old.is_char_boundary(old.len() - cs) || !new.is_char_boundary(new.len() - cs))
    {
        cs -= 1;
    }
    (cp, cs)
}

impl SourceCache {
    /// 由整篇源码重建派生数据（只在打开/整篇替换后付一次）。
    fn rebuild(&mut self, rev: u64, mono: f32, src: String) {
        let mut starts = vec![0usize];
        let mut byte_starts = vec![0usize];
        let mut line_widths = Vec::new();
        let mut chars = 0usize;
        let mut bytes = 0usize;
        let mut line_w = 0.0f32;
        for c in src.chars() {
            if c == '\n' {
                chars += 1;
                bytes += 1;
                line_widths.push(line_w * mono);
                line_w = 0.0;
                starts.push(chars);
                byte_starts.push(bytes);
            } else {
                chars += 1;
                bytes += c.len_utf8();
                line_w += width_coeff(c);
            }
        }
        line_widths.push(line_w * mono);
        let content_w = line_widths.iter().copied().fold(0.0f32, f32::max);
        // `band` 是上一帧的实测行几何，与文档内容只有「差一帧」的关系，
        // 改文档时留着比清空好：否则每敲一个字，光标行底色就闪没一帧。
        let band = self.band;
        let wrap_width = self.wrap_width;
        *self = Self {
            rev,
            mono,
            src,
            starts,
            byte_starts,
            chars,
            content_w,
            line_widths,
            band,
            wrap_width,
            wrap_rows: Vec::new(),
            wrap_prefix: vec![0],
        };
        if wrap_width > 0.0 {
            self.rebuild_wrap_indices();
        }
    }

    /// 按当前 `wrap_width` 重算每行折行视觉行数与前缀和。
    ///
    /// 用缓存里的估算行宽（与 `content_w` 同一口径）折算，不逐字跑 egui 排版：
    /// 10M 文档几十万行也只做一趟线性除法。实际可见片段的行号/光标行仍以
    /// `TextEdit` 排出的真实 galley 行为准（见 `show_source_mode`）。
    fn rebuild_wrap_indices(&mut self) {
        let wrap_w = self.wrap_width.max(1.0);
        self.wrap_rows.clear();
        self.wrap_rows.reserve(self.line_widths.len());
        let mut prefix = Vec::with_capacity(self.line_widths.len() + 1);
        prefix.push(0usize);
        let mut total = 0usize;
        for &w in &self.line_widths {
            let rows = if w <= wrap_w {
                1
            } else {
                (w / wrap_w).ceil() as usize
            };
            let rows = rows.max(1);
            self.wrap_rows.push(rows);
            total += rows;
            prefix.push(total);
        }
        self.wrap_prefix = prefix;
    }

    /// 保证折行布局与当前正文列宽一致；列宽变了才重算。
    fn ensure_wrap_layout(&mut self, wrap_width: f32) {
        let w = wrap_width.max(1.0);
        let fresh = (self.wrap_width - w).abs() < 0.25
            && self.wrap_rows.len() == self.line_widths.len()
            && self.wrap_prefix.len() == self.line_widths.len() + 1;
        if fresh {
            return;
        }
        self.wrap_width = w;
        self.rebuild_wrap_indices();
    }

    /// 源码模式每次按键后原地更新行首/字符数/行宽，避免下一帧重建整篇 10M 源码
    /// 的派生数据（旧实现每次输入都要重扫 1000 万字 ≈ 80ms）。
    ///
    /// `a..b` 是改动前的字节区间，`repl` 是替换文本，`new_src` 是替换后的完整源码；
    /// `char_a` 是 `a` 在旧源码里的字符下标，`old_chars_removed` 是旧区间字符数。
    #[allow(clippy::too_many_arguments)]
    fn apply_edit(
        &mut self,
        a: usize,
        b: usize,
        repl: &str,
        new_src: &str,
        char_a: usize,
        old_chars_removed: usize,
        rev: u64,
        mono: f32,
    ) {
        if self.byte_starts.is_empty() || self.byte_starts.len() != self.starts.len() {
            return;
        }
        let a = a.min(new_src.len());
        let b = b.max(a);
        let first = self
            .byte_starts
            .partition_point(|&bs| bs <= a)
            .saturating_sub(1);
        let suffix_from = self.byte_starts.partition_point(|&bs| bs <= b);
        let old_affected = suffix_from.saturating_sub(first).max(1);
        let ins_chars = repl.chars().count();
        let char_delta = ins_chars as isize - old_chars_removed as isize;
        let byte_delta = repl.len() as isize - (b - a) as isize;

        let mut ins_starts = Vec::new();
        let mut ins_bytes = Vec::new();
        let mut chars_before = 0usize;
        for (idx, ch) in repl.char_indices() {
            if ch == '\n' {
                ins_starts.push(char_a + chars_before + 1);
                ins_bytes.push(a + idx + 1);
            }
            chars_before += 1;
        }
        let new_affected = 1 + ins_starts.len();

        let mut starts = Vec::with_capacity(self.starts.len() + new_affected);
        starts.extend_from_slice(&self.starts[..=first]);
        starts.extend_from_slice(&ins_starts);
        for &s in &self.starts[suffix_from.min(self.starts.len())..] {
            starts.push((s as isize + char_delta) as usize);
        }
        let mut byte_starts = Vec::with_capacity(self.byte_starts.len() + new_affected);
        byte_starts.extend_from_slice(&self.byte_starts[..=first]);
        byte_starts.extend_from_slice(&ins_bytes);
        for &bs in &self.byte_starts[suffix_from.min(self.byte_starts.len())..] {
            byte_starts.push((bs as isize + byte_delta) as usize);
        }
        self.chars = (self.chars as isize + char_delta).max(0) as usize;

        // 仅重算受影响行的宽度（首行 + repl 中的每个换行新开一行）。
        let end_new = (first + new_affected).min(starts.len());
        let mut new_widths = Vec::with_capacity(end_new.saturating_sub(first));
        for k in first..end_new {
            let bs = byte_starts[k];
            let be = if k + 1 < byte_starts.len() {
                byte_starts[k + 1].saturating_sub(1)
            } else {
                new_src.len()
            };
            let line = if bs <= be && be <= new_src.len() {
                &new_src[bs..be]
            } else {
                ""
            };
            new_widths.push(line_width(line, mono));
        }
        let old_insert_end = (first + old_affected).min(self.line_widths.len());
        let old_affected_max = self.line_widths[first..old_insert_end]
            .iter()
            .copied()
            .fold(0.0f32, f32::max);
        let new_affected_max = new_widths.iter().copied().fold(0.0f32, f32::max);
        let old_content_w = self.content_w;
        self.line_widths.splice(first..old_insert_end, new_widths);
        self.starts = starts;
        self.byte_starts = byte_starts;
        if old_affected_max + 0.01 >= old_content_w {
            self.content_w = self.line_widths.iter().copied().fold(0.0f32, f32::max);
        } else {
            self.content_w = old_content_w.max(new_affected_max);
        }
        self.rev = rev;
        self.mono = mono;
        if self.wrap_width > 0.0 {
            self.rebuild_wrap_indices();
        }
    }

    /// 派生数据是否对应当前修订号（测试用）。
    #[cfg(test)]
    fn is_fresh(&self, rev: u64) -> bool {
        self.rev == rev
    }

    /// 当前自动换行正文列宽（测试用）。
    #[cfg(test)]
    pub(in crate::editor) fn wrap_columns(&self) -> f32 {
        self.wrap_width
    }
}

/// galley 每个视觉行首在片段里的字符下标；`offsets[i]` 是第 `i` 行起点，
/// 最后一项是片段总字符数。自动换行后一个源码行会占多行，靠它把视觉行
/// 映射回源码行号。
fn row_char_offsets(rows: &[egui::epaint::text::PlacedRow]) -> Vec<usize> {
    let mut offsets = Vec::with_capacity(rows.len() + 1);
    let mut at = 0usize;
    offsets.push(0);
    for row in rows {
        at += row.char_count_including_newline().0;
        offsets.push(at);
    }
    offsets
}

/// 字符下标所在的视觉行下标。
fn row_index_for_char(offsets: &[usize], char_idx: usize) -> Option<usize> {
    if offsets.len() < 2 {
        return None;
    }
    let row = offsets
        .partition_point(|&off| off <= char_idx)
        .saturating_sub(1)
        .min(offsets.len() - 2);
    Some(row)
}

/// 视口内可见的 galley 行下标区间 `[first, last)`。
///
/// 行 `pos.y` 相对 galley 原点且严格递增，所以能二分。不换行的源码里
/// 「一个源码行 = 一个视觉行」，行号就是 `下标 + 1`：32 万行只有屏上那几十行
/// 需要画行号，剩下的连遍历都不该遍历（全量扫一遍实测 26ms）。
fn visible_rows(
    rows: &[egui::epaint::text::PlacedRow],
    clip: egui::Rect,
    at: egui::Pos2,
) -> (usize, usize) {
    let top = clip.top() - at.y;
    let bottom = clip.bottom() - at.y;
    (
        rows.partition_point(|r| r.pos.y + r.row.size.y < top),
        rows.partition_point(|r| r.pos.y <= bottom),
    )
}

#[allow(deprecated)]
pub(super) fn show_source_mode(
    ui: &mut egui::Ui,
    doc: &mut Document,
    state: &mut EditorState,
    theme: &Theme,
    ctx: &egui::Context,
    show_line_numbers: bool,
    tab_key: u64,
) -> EditorEvent {
    // 字号与正文一致（跟随设置里的字体大小），行高 = 字号 × 行距倍数。
    let src_font = source_font_size(theme);
    let row_h = source_row_height(theme);
    let source_wrap = state.source_wrap;
    // 派生数据只在文档改过（或字号改过）之后重算：静置、滚动时一帧都不扫全文。
    if state.source.rev != doc.rev || state.source.mono != src_font {
        state.source.rebuild(doc.rev, src_font, doc.source());
    }
    // TextEdit 会随内容自动撑高，直接放在父 Ui 上会被裁剪、滚轮无处生效，
    // 表现就是源码模式下鼠标滚不动；必须像下方混合模式一样包一层 ScrollArea。
    let mut changed = false;
    let mut editor_rect = egui::Rect::NOTHING;
    // 本帧 TextEdit 报出的全文光标字符下标（状态栏行列用）。
    let mut source_cursor: Option<usize> = None;
    // 行号栏（那条底色带）在源码模式恒定显示，与「显示行号数字」开关无关；
    // 开关只决定栏里要不要写数字。栏宽按全文行数分档（见 gutter_width）。
    let gutter_w = gutter_width(ctx, true, state.source.starts.len());
    // 数字右缘距栏右边框固定物理 0.4 cm，按显示器折算；行号右对齐到这条线。
    let gutter_pad = gutter_pad(ctx);
    // 源码模式同样尊重「视图 → 边距」：行号栏固定在左侧，左边距至少从栏右缘起算。
    // 自动换行的折行宽度必须与实际 TextEdit 拿到的一致，先在这里算好并注入缓存。
    let left_margin = state.margin_left.unwrap_or(gutter_w).max(0.0);
    let right_margin = state.margin_right.unwrap_or(0.0).max(0.0);
    let text_left = left_margin.max(gutter_w);
    let extra_left = (text_left - gutter_w).max(0.0);
    let wrap_edit_w = (ui.available_width() - gutter_w - extra_left - right_margin).max(80.0);
    if source_wrap {
        state.source.ensure_wrap_layout(wrap_edit_w);
    } else {
        // 关闭自动换行：下次编辑不必再维护折行前缀和。
        state.source.wrap_width = 0.0;
    }
    // 当前光标所在的源码行（1 起）：在行首表里二分，O(log 行数)。
    let cur_line = {
        let cur = state.last_cursor.min(state.source.chars);
        match state.source.starts.binary_search(&cur) {
            Ok(i) => i + 1,
            Err(i) => i.min(state.source.starts.len()).max(1),
        }
    };
    let content_w = state.source.content_w;
    let band = state.source.band;
    // 把源码字符串从缓存里借出来给 TextEdit 改写，帧末放回（见函数尾）。
    let mut src = std::mem::take(&mut state.source.src);
    let mut band_next: Option<(usize, f32, f32)> = None;
    // 行高：字号 × 行距倍数，空行与有字的行一致。
    let total_lines = state.source.starts.len();
    // 自动换行时一个源码行可能占多个视觉行；不换行时两者一一对应。
    let total_visual_rows = if source_wrap {
        state
            .source
            .wrap_prefix
            .last()
            .copied()
            .unwrap_or(total_lines)
            .max(1)
    } else {
        total_lines
    };
    // 视口上下各多留一点余量，滚动时不会出现「刚好处在 chunk 边缘」的空白。
    const OVERSCAN: usize = 80;

    // 换行时只需纵向滚动；关闭换行仍保留纵向 + 横向滚动，长行靠横向滚动露出。
    // 滚动条与混合模式同一套悬浮胶囊：默认隐藏、不占宽度，滚动或鼠标移动时才显形。
    apply_scrollbar_style(ui, theme);
    let now = ctx.input(|i| i.time);
    note_scrollbar_activity(state, ctx, ui.max_rect(), now);
    let bar_interactive = scrollbar_opacity(state, now, ctx) > 0.0;
    let mut source_scroll = if source_wrap {
        egui::ScrollArea::vertical()
    } else {
        egui::ScrollArea::both()
    }
    .id_salt("source_scroll")
    .auto_shrink([false, false])
    .scroll_bar_visibility(if bar_interactive {
        egui::scroll_area::ScrollBarVisibility::AlwaysVisible
    } else {
        egui::scroll_area::ScrollBarVisibility::AlwaysHidden
    });
    // 用户滚轮 / 触控板介入时立刻交还控制权：正在跑的回顶 / 到底动画取消。
    // 只看「本帧有没有新的滚轮事件」，不看 smooth_scroll_delta（残留惯性不算用户介入）。
    if state.scroll_anim.is_some() {
        let wheel_event = ctx.input(|i| {
            i.events
                .iter()
                .any(|e| matches!(e, egui::Event::MouseWheel { .. }))
        });
        if wheel_event {
            state.scroll_anim = None;
        }
    }
    if state.scroll_to_top_req {
        state.scroll_to_top_req = false;
        state.start_scroll_anim(now, 0.0);
        if state.scroll_anim.is_some() {
            state.reset_scroll_area(ui, ctx, "source_scroll");
        }
    }
    if state.scroll_to_bottom_req {
        state.scroll_to_bottom_req = false;
        let to = (state.scroll_content_h - state.scroll_viewport_h).max(0.0);
        state.start_scroll_anim(now, to);
        if state.scroll_anim.is_some() {
            state.reset_scroll_area(ui, ctx, "source_scroll");
        }
    }
    // 拖 / 点右侧缩略图：直接把源码视图跳到目标偏移。
    if let Some(y) = state.scroll_to_y_req.take() {
        state.scroll_anim = None;
        state.reset_scroll_area(ui, ctx, "source_scroll");
        source_scroll = source_scroll.vertical_scroll_offset(y.max(0.0));
        ctx.input_mut(|i| i.smooth_scroll_delta = egui::Vec2::ZERO);
        ctx.request_repaint();
    }
    let anim_y = state.scroll_anim_offset(now);
    if let Some(y) = anim_y {
        source_scroll = source_scroll.vertical_scroll_offset(y);
        // 清零残留的滚轮平滑分量，避免 ScrollArea 自己再启动滚动动画与本动画打架。
        ctx.input_mut(|i| i.smooth_scroll_delta = egui::Vec2::ZERO);
        ctx.request_repaint();
    }
    let scroll = source_scroll.show_viewport(ui, |ui, view| {
        // 行号栏占位：与正文同色、无分隔线（VS Code 观感），固定在屏幕上不随内容滚动。
        paint_gutter(ui, theme, gutter_w);
        // 只把视口附近的行交给 TextEdit：整篇 1000 万字一次性排版要 6 秒，
        // 而一屏只有几十行。上下用 add_space 撑出等价的内容高度，
        // 滚动条与可滚范围跟整篇显示时一致。
        let (first, last) = if source_wrap {
            // 先把视口纵向像素换算成视觉行，再用折行前缀和二分到源码行。
            let total_v = total_visual_rows;
            let first_visual =
                ((view.min.y.max(0.0) / row_h).floor() as usize).min(total_v.saturating_sub(1));
            let last_visual = (((view.min.y + view.height()).max(0.0) / row_h).ceil() as usize)
                .max(first_visual + 1)
                .min(total_v);
            let prefix = &state.source.wrap_prefix;
            let first_line = prefix
                .partition_point(|&p| p <= first_visual)
                .saturating_sub(1)
                .min(total_lines.saturating_sub(1));
            let end_line = prefix
                .partition_point(|&p| p < last_visual)
                .clamp(first_line + 1, total_lines);
            let first = first_line.saturating_sub(OVERSCAN);
            let last = (end_line + OVERSCAN).clamp(first + 1, total_lines);
            (first, last)
        } else {
            let first_visible = (view.min.y / row_h).floor().max(0.0) as usize;
            let last_visible = ((view.min.y + view.height()) / row_h).ceil().max(1.0) as usize;
            let first = first_visible.saturating_sub(OVERSCAN).min(total_lines);
            let last = (last_visible + OVERSCAN).clamp(first + 1, total_lines);
            (first, last)
        };
        let char_first = state.source.starts[first];
        let char_last = if last < total_lines {
            state.source.starts[last]
        } else {
            state.source.chars
        };
        let byte_first = state.source.byte_starts[first];
        let byte_last = if last < total_lines {
            state.source.byte_starts[last]
        } else {
            src.len()
        };
        let chunk_chars = char_last - char_first;
        let mut chunk = src[byte_first..byte_last].to_string();
        let (upper_h, lower_h) = if source_wrap {
            let prefix = &state.source.wrap_prefix;
            let before = prefix.get(first).copied().unwrap_or(first);
            let after = prefix.get(last).copied().unwrap_or(total_lines);
            (
                before as f32 * row_h,
                total_visual_rows.saturating_sub(after) as f32 * row_h,
            )
        } else {
            (first as f32 * row_h, (total_lines - last) as f32 * row_h)
        };

        // TextEdit 的 cursor 在 ctx.memory 里按 id 存；进帧前把全文坐标
        // 换算成片段坐标，帧末再换回全文坐标，保证跨片段滚动时光标不跳。
        let te_id = Id::unique(("source_editor", tab_key));
        if let Some(mut ts) = egui::TextEdit::load_state(ui.ctx(), te_id)
            && let Some(range) = ts.cursor.char_range()
        {
            let shift = |c: egui::text::CCursor| {
                let i: usize = c.index.0;
                egui::text::CCursor::new(i.saturating_sub(char_first).min(chunk_chars))
            };
            ts.cursor.set_char_range(Some(egui::text::CCursorRange {
                primary: shift(range.primary),
                secondary: shift(range.secondary),
                h_pos: range.h_pos,
            }));
            ts.store(ui.ctx(), te_id);
        }

        ui.add_space(upper_h);

        // 行号列与光标行底色的 x 边界：必须用 ScrollArea 自己的裁剪区。
        // 与混合模式统一用 max_rect().left() 作左缘锚点：ScrollArea::both 的
        // clip.left 是 8（面板内边距），vertical 的是 0，用 clip 会让本模式
        // 的行号栏/数字/正文整体右移 8pt，与其余三种模式不对齐。
        let vpl = ui.max_rect().left();
        let vpr = ui.clip_rect().right();
        // 自动换行：把 TextEdit 的折行宽度交给 egui 排版；关闭换行时保持
        // `max_width = INFINITY`，一行源码 = 一个视觉行，靠横向滚动查看。
        let mut layouter = |ui: &egui::Ui, buf: &dyn egui::TextBuffer, wrap_width: f32| {
            let mut job = egui::text::LayoutJob::default();
            // 字号跟随主题（与正文一致），行高 = 字号 × 行距倍数。
            let mut fmt = theme.mono_fmt();
            fmt.font_id.size = src_font;
            fmt.line_height = Some(row_h);
            job.append(buf.as_str(), 0.0, fmt);
            job.wrap.max_width = if source_wrap {
                wrap_width.max(1.0)
            } else {
                f32::INFINITY
            };
            ui.fonts_mut(|f| f.layout_job(job))
        };
        // 源码模式同样尊重「视图 → 边距」：行号栏固定在左侧，左边距至少从栏右缘起算；
        // 显式设置右边界距后，正文框宽度扣掉左右边距。换行时不再按最长行撑宽，
        // 宽度恒等于可用正文列宽；关闭换行时仍不窄于最长行，保证横向可滚。
        let edit_w = if source_wrap {
            wrap_edit_w
        } else {
            (ui.available_width() - gutter_w - extra_left - right_margin)
                .max(80.0)
                .max(content_w)
        };
        state.applied_margin_left = text_left;
        state.applied_margin_right = right_margin;

        // 当前光标行的整行淡色底：必须在 TextEdit 之前画才能垫在文字下层。
        // 从行号栏右侧延伸到编辑区右缘（栏恒定存在，与是否显示数字无关）。
        // 行几何取上一帧的实测值——请求的行高是 `mono * line_height`（如 16 × 1.4 = 22.4），
        // 排版出来可能差零点几，按「行号 × 行高」算到 30 万行会漂出上万像素。
        if let Some((line, y, h)) = band
            && line > first
            && line <= last
        {
            ui.painter().rect_filled(
                egui::Rect::from_min_max(
                    egui::Pos2::new(vpl + gutter_w, ui.cursor().top() + y),
                    egui::Pos2::new(vpr, ui.cursor().top() + y + h),
                ),
                6.0,
                theme.line_highlight(),
            );
        }
        let out = ui.horizontal(|ui| {
            // 固定宽度行号栏：正文左缘必须正好落在行号栏右缘，与下方
            // `shrink_clip_rect` 的裁剪左缘严格对齐。注意这里**不能**像
            // 混合模式那样扣掉 `item_spacing`：egui 0.37 的 `add_space`
            // 走 `advance_cursor`，下一个 widget 不会再补一个 spacing，
            // 扣了反而让正文起点左移 spacing（实测 8pt），正文左侧被
            // 裁剪掉一截、右侧又离视口右缘差同样多——就是用户反馈的
            // "行号栏把编辑区域压住了 / 显示不齐全"。
            ui.add_space(gutter_w);
            if extra_left > 0.0 {
                ui.add_space(extra_left);
            }
            // 横向滚动时整段正文会随 `ScrollArea::both` 一起左移，而
            // `paint_gutter` 是滚动前画好、固定在屏幕左缘的；若不裁剪，
            // 正文会直接压在行号栏上（用户反馈"左右滑动能划过行号栏"）。
            // 把绘制与交互都裁到行号栏右缘以右：正文滑到栏边就"钻到
            // 行号栏后面"消失，与 VS Code 行号区固定、代码在其右侧
            // 横向滚动的观感一致。
            let clip = ui.clip_rect();
            ui.shrink_clip_rect(egui::Rect::from_min_max(
                egui::pos2(vpl + gutter_w, clip.top()),
                clip.max,
            ));
            let te = TextEdit::multiline(&mut chunk)
                .id(Id::unique(("source_editor", tab_key)))
                .font(egui::TextStyle::Monospace)
                .desired_width(edit_w)
                .frame(egui::Frame::NONE)
                .margin(egui::Margin::ZERO)
                .layouter(&mut layouter)
                .code_editor();
            let out = te.show(ui);
            // 全选时空白行（只有换行符）在 egui 原生选区里只占换行符宽度——
            // 半行高的一小条，看起来像左侧多了一根竖条。按视口裁出的片段里逐行
            // 判断：整行被选中且没有可见字符时铺满正文区整行宽度，让空行也明显
            // 处于选中态（空行无文字，叠在 TextEdit 之后也不会遮挡内容）。
            if let Some(r) = out.cursor_range {
                source_cursor = Some(r.primary.index.0 + char_first);
                let (a, b) = (r.primary.index.0, r.secondary.index.0);
                if a != b {
                    let band_left = vpl + gutter_w;
                    let band_right = vpr;
                    let shapes = crate::render::selected_empty_row_bands(
                        &out.galley,
                        out.galley_pos,
                        (a, b),
                        band_left.max(ui.clip_rect().left()),
                        band_right.min(ui.clip_rect().right()),
                        theme.selection,
                    );
                    if !shapes.is_empty() {
                        ui.painter().add(egui::Shape::Vec(shapes));
                    }
                }
            }
            out
        });
        let out = out.inner;
        let row_offsets = source_wrap.then(|| row_char_offsets(&out.galley.rows));
        // 记下本帧真实行几何，下一帧拿它垫光标行底色。换行后一个源码行可能
        // 占多行，必须按「字符下标 → 真实视觉行」定位，不能再用行号减 first。
        if let Some(offsets) = &row_offsets {
            let cursor_in_chunk = out.cursor_range.map(|r| r.primary.index.0);
            let line_start_in_chunk = state
                .source
                .starts
                .get(cur_line.saturating_sub(1))
                .map(|&s| s.saturating_sub(char_first));
            let target = cursor_in_chunk
                .or(line_start_in_chunk)
                .unwrap_or(0)
                .min(chunk_chars);
            let band_line = cursor_in_chunk
                .map(|c| {
                    let global = c + char_first;
                    match state.source.starts.binary_search(&global) {
                        Ok(i) => i + 1,
                        Err(i) => i.max(1),
                    }
                })
                .unwrap_or(cur_line);
            if let Some(ri) = row_index_for_char(offsets, target)
                && let Some(row) = out.galley.rows.get(ri)
            {
                band_next = Some((band_line, row.pos.y, row.row.size.y));
            }
        } else if cur_line > first && cur_line <= last {
            if let Some(row) = out.galley.rows.get(cur_line - 1 - first) {
                band_next = Some((cur_line, row.pos.y, row.row.size.y));
            }
        }
        ui.add_space(lower_h);

        // 把片段的 cursor 换算回全文坐标，让下一帧读到的始终是全文位置。
        if let Some(mut ts) = egui::TextEdit::load_state(ui.ctx(), te_id)
            && let Some(range) = ts.cursor.char_range()
        {
            let shift = |c: egui::text::CCursor| {
                let i: usize = c.index.0;
                egui::text::CCursor::new(i + char_first)
            };
            ts.cursor.set_char_range(Some(egui::text::CCursorRange {
                primary: shift(range.primary),
                secondary: shift(range.secondary),
                h_pos: range.h_pos,
            }));
            ts.store(ui.ctx(), te_id);
        }

        // 行号数字：只画视口内那几十行，固定画在栏里（不随横向滚动移动）；
        // 光标所在行的数字用主题色高亮。片段首行对应全文第 first+1 行。
        // 这里才是「显示行号」开关的作用点——关掉只是不写数字，栏底色仍在。
        if show_line_numbers {
            let (vfirst, vlast) = visible_rows(&out.galley.rows, ui.clip_rect(), out.galley_pos);
            let p = ui.painter();
            // 数字右对齐到 gutter 右缘内固定物理 0.4 cm，与混合模式完全一致。
            let num_right = vpl + gutter_w - gutter_pad;
            if let Some(offsets) = &row_offsets {
                // 换行后只有每个源码行的**首个视觉行**写行号，续行不重复写；
                // 行号仍按源码行递增，不会因为折行忽上忽下。
                let line_offsets: Vec<usize> = state.source.starts[first..last]
                    .iter()
                    .map(|&s| s.saturating_sub(char_first))
                    .collect();
                for r in vfirst..vlast {
                    let row = &out.galley.rows[r];
                    let row_start = offsets.get(r).copied().unwrap_or(usize::MAX);
                    let Ok(k) = line_offsets.binary_search(&row_start) else {
                        continue;
                    };
                    let line_no = first + k + 1;
                    let color = if line_no == cur_line {
                        theme.accent
                    } else {
                        theme.dim.gamma_multiply(0.7)
                    };
                    p.text(
                        egui::Pos2::new(
                            num_right,
                            out.galley_pos.y + row.pos.y + row.row.size.y * 0.5,
                        ),
                        egui::Align2::RIGHT_CENTER,
                        line_no.to_string(),
                        egui::FontId::monospace(src_font),
                        color,
                    );
                }
            } else {
                for (k, row) in out.galley.rows[vfirst..vlast].iter().enumerate() {
                    let line_no = first + vfirst + k + 1;
                    let color = if line_no == cur_line {
                        theme.accent
                    } else {
                        theme.dim.gamma_multiply(0.7)
                    };
                    p.text(
                        egui::Pos2::new(
                            num_right,
                            out.galley_pos.y + row.pos.y + row.row.size.y * 0.5,
                        ),
                        egui::Align2::RIGHT_CENTER,
                        line_no.to_string(),
                        egui::FontId::monospace(src_font),
                        color,
                    );
                }
            }
        }
        changed = out.response.changed();
        editor_rect = out.response.rect;
        (out, byte_first, byte_last, chunk)
    });
    let (_out, byte_first, byte_last, chunk) = scroll.inner;
    // 刷新源码模式的光标行列：行号直接对缓存的全文行首表二分，列号按行首字符偏移算。
    if let Some(cur) = source_cursor {
        let cur = cur.min(state.source.chars);
        // 注意：不要覆盖 `state.last_cursor`（它属于混合模式的活动块内字符偏移），
        // 否则从源码模式切回混合模式时光标会被当成块内偏移而跳到块尾。
        let starts = &state.source.starts;
        let idx = match starts.binary_search(&cur) {
            Ok(i) => i,
            Err(i) => i.saturating_sub(1),
        };
        state.cursor_line = idx + 1;
        state.cursor_col = cur.saturating_sub(starts.get(idx).copied().unwrap_or(0)) + 1;
    }
    state.scroll_offset = scroll.state.offset().y;
    state.scroll_content_h = scroll.content_size.y;
    state.scroll_viewport_h = scroll.inner_rect.height();
    // 用户拖滚动条 / 内容不足一屏把目标夹掉时，实际偏移会和动画期望对不上：停止动画。
    state.settle_scroll_anim(anim_y);
    note_scrollbar_offset(state, scroll.state.offset(), now);
    let scrollbar_alpha = scrollbar_opacity(state, now, ctx);
    if state.show_minimap {
        super::view::minimap::show_source(
            ui,
            state,
            theme,
            tab_key,
            scroll.inner_rect,
            scroll.content_size.y,
            scroll.inner_rect.height(),
            scroll.state.offset().y,
        );
    }
    // 只有内容真的超出一屏、且悬浮条没淡出时才画；短文档右缘 / 底部不出现任何条。
    // 光标行位置：一行 = 一个视觉行，行号乘行高即内容坐标。
    let vbar = scroll.content_size.y > scroll.inner_rect.height() + 0.5;
    if vbar && scrollbar_alpha > 0.0 {
        let marker_y = if source_wrap {
            let visual_row = state
                .source
                .wrap_prefix
                .get(cur_line.saturating_sub(1))
                .copied()
                .unwrap_or(cur_line.saturating_sub(1));
            (visual_row as f32 + 0.5) * row_h
        } else {
            (cur_line as f32 - 0.5) * row_h
        };
        paint_scrollbar_marks(
            ui,
            theme,
            scroll.inner_rect,
            scroll.content_size.y,
            scroll.state.offset().y,
            marker_y,
            scrollbar_alpha,
            0.0,
        );
    }
    // 横向悬浮条与竖向共用一套主题色胶囊；只在真的能横向滚动时才出现。
    let hbar = scroll.content_size.x > scroll.inner_rect.width() + 0.5;
    if hbar && scrollbar_alpha > 0.0 {
        paint_hscrollbar_thumb(
            ui,
            theme,
            scroll.inner_rect,
            scroll.content_size.x,
            scroll.state.offset().x,
            scrollbar_alpha,
        );
    }
    state.source.band = band_next;
    // 源码模式同样支持「点空白落光标」：点在编辑框外（页边距/正文下方）时，
    // 把光标移到文档末尾（最后一行）并立刻聚焦，行为与混合模式一致。
    let pointer = ctx.input(|i| i.pointer.interact_pos());
    let clicked = ctx.input(|i| i.pointer.primary_clicked());
    let bar_zone = if scrollbar_alpha > 0.0 {
        let mut zone = egui::Rect::NOTHING;
        if vbar {
            zone = zone.union(scroll_bar_zone(ui, scroll.inner_rect));
        }
        if hbar {
            zone = zone.union(horizontal_scroll_bar_zone(scroll.inner_rect));
        }
        zone
    } else {
        egui::Rect::NOTHING
    };
    let blank = pointer.filter(|p| {
        clicked
            && ui.max_rect().contains(*p)
            && !bar_zone.contains(*p)
            && !editor_rect.contains(*p)
            && ctx
                .layer_id_at(*p)
                .is_none_or(|layer| layer == ui.layer_id())
    });
    // 源码模式也弹出同一个上下文菜单。与混合模式保持一致：只要在编辑区
    // 可见范围内右键即可，不再要求必须点在 TextEdit 矩形之外，避免
    // 「有时能弹、有时不能弹」。
    if ctx.input(|i| i.pointer.secondary_clicked())
        && let Some(p) = pointer.filter(|p| {
            (ui.max_rect().contains(*p) || ui.clip_rect().contains(*p))
                && !bar_zone.contains(*p)
                && ctx
                    .layer_id_at(*p)
                    .is_none_or(|layer| layer == ui.layer_id())
        })
    {
        state.context_menu = Some(p);
        state.context_menu_block = None;
    }
    if let Some(p) = blank {
        let id = Id::unique(("source_editor", tab_key));
        // 字符数取缓存值（它是本帧开始时整篇源码的长度）。同一帧里既改文本
        // 又点空白不可能发生，所以这点滞后不会落到用户身上。
        let end = egui::text::CCursor::new(state.source.chars);
        if let Some(mut ts) = egui::TextEdit::load_state(ui.ctx(), id) {
            ts.cursor
                .set_char_range(Some(egui::text::CCursorRange::one(end)));
            ts.store(ui.ctx(), id);
        }
        ctx.memory_mut(|m| m.request_focus(id));
        ctx.request_repaint();
        trace_blank(&pointer, &format!("source -> 文档末尾 (点在 {p:?})"));
    } else {
        trace_blank(&pointer, "source miss");
    }
    if changed {
        doc.maybe_record();
        // 片段里改完的文字写回整篇源码的对应字节区间；只重解析受影响块并增量
        // 更新源码缓存，避免 10M 文档每敲一个字都全文重解析 + 全量重扫。
        let (cp, cs) = common_edit_bounds(&src[byte_first..byte_last], &chunk);
        let abs_start = byte_first + cp;
        let abs_end = byte_last - cs;
        let repl_slice = &chunk[cp..chunk.len() - cs];
        let line_first = state
            .source
            .byte_starts
            .partition_point(|&bs| bs <= abs_start)
            .saturating_sub(1);
        let char_a = state.source.starts.get(line_first).copied().unwrap_or(0)
            + src[state
                .source
                .byte_starts
                .get(line_first)
                .copied()
                .unwrap_or(0)..abs_start]
                .chars()
                .count();
        let old_chars_removed = src[abs_start..abs_end].chars().count();
        src.replace_range(byte_first..byte_last, &chunk);
        if doc.replace_source_range(abs_start, abs_end, repl_slice) {
            state.source.apply_edit(
                abs_start,
                abs_end,
                repl_slice,
                &src,
                char_a,
                old_chars_removed,
                doc.rev,
                src_font,
            );
        } else {
            doc.set_source(&src);
            // 兜底走了全文重解析：让下一帧重新扫一遍缓存（罕见路径）。
            state.source.rev = u64::MAX;
        }
    }
    // 放回缓存。若这一帧改过文本，`doc.rev` 已经变了，下一帧自动重建。
    state.source.src = src;
    if changed {
        EditorEvent::Changed
    } else {
        EditorEvent::None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 朴素算法：逐字符扫一遍求行首下标、字符数与最长行宽度，用来对照缓存。
    fn naive(src: &str, mono: f32) -> (Vec<usize>, usize, f32) {
        let mut starts = vec![0usize];
        let mut chars = 0usize;
        for c in src.chars() {
            if c == '\n' {
                starts.push(chars + 1);
            }
            chars += 1;
        }
        let content_w = src
            .lines()
            .map(|l| {
                let w: f32 = l
                    .chars()
                    .map(|c| if c.is_ascii() { 0.62 } else { 1.25 })
                    .sum();
                w * mono
            })
            .fold(0.0f32, f32::max);
        (starts, chars, content_w)
    }

    /// 源码模式按视口切片渲染：行首的字节偏移必须精确，任意区间切出的片段
    /// 拼回原文逐字节相等，否则编辑写回会损坏文档。中文 3 字节是重点。
    #[test]
    fn byte_starts_slice_roundtrip() {
        let src = "# 标题\n\n第一段中文 **粗体** 与 ASCII。\n> 引用行\n\n```rust\nfn main() {}\n```\n末行无换行";
        let mut cache = SourceCache::default();
        cache.rebuild(1, 13.5, src.to_string());
        assert_eq!(cache.byte_starts.len(), cache.starts.len());

        // 每个行首的字节偏移 = 前面所有字符的 UTF-8 字节数。
        for (i, &bs) in cache.byte_starts.iter().enumerate() {
            let before: String = src.chars().take(cache.starts[i]).collect();
            assert_eq!(bs, before.len(), "第 {i} 行字节偏移");
        }

        // 模拟任意视口切片，拼回去必须等于原文。
        let rows = cache.starts.len();
        for first in 0..rows {
            for last in (first + 1)..=rows {
                let bf = cache.byte_starts[first];
                let bl = if last < rows {
                    cache.byte_starts[last]
                } else {
                    src.len()
                };
                assert!(src.is_char_boundary(bf) && src.is_char_boundary(bl));
                let chunk = &src[bf..bl];
                assert!(!chunk.is_empty() || bf == bl);
            }
        }
        // 整段拼接的等价性（相邻片段边界无重叠、无遗漏）。
        let mut rebuilt = String::new();
        let mut at = 0usize;
        for &bs in cache.byte_starts.iter().skip(1) {
            rebuilt.push_str(&src[at..bs]);
            at = bs;
        }
        rebuilt.push_str(&src[at..]);
        assert_eq!(rebuilt, src);
    }

    /// 缓存重建必须和朴素扫描逐项一致：尤其中文按 char 计、行首下标要落在
    /// `\n` 之后一位、空行与无尾换行的边界。
    #[test]
    fn source_cache_matches_naive_scan() {
        let mono = 13.5;
        for src in [
            "",
            "a",
            "一行中文\nsecond line\n",
            "# 标题\n\n段落 with ASCII and 中文 混排\n> 引用\n- 列表\n",
            "\n\n\n",
            "尾部无换行\n最后一行",
        ] {
            let mut cache = SourceCache::default();
            cache.rebuild(7, mono, src.to_string());
            let (starts, chars, content_w) = naive(src, mono);
            assert_eq!(cache.starts, starts, "行首表 {src:?}");
            assert_eq!(cache.chars, chars, "字符数 {src:?}");
            assert_eq!(cache.content_w, content_w, "最长行宽度 {src:?}");
            assert!(cache.is_fresh(7));
            assert!(!cache.is_fresh(8));
        }
    }

    /// 默认缓存不能被判成「已是最新」：`rev` 初值必须落在任何真实修订号之外，
    /// 否则新建文档（rev = 0）第一次进源码模式会拿空行首表去排版。
    #[test]
    fn empty_cache_is_never_fresh() {
        let cache = SourceCache::default();
        assert!(!cache.is_fresh(0), "文档首个修订号就是 0");
        assert_eq!(cache.starts, vec![0]);
    }

    /// 改过文本后重建不能顺手清掉底色行几何：否则每敲一个字，
    /// 光标行底色就闪没一帧。
    #[test]
    fn rebuild_keeps_band_from_previous_frame() {
        let mut cache = SourceCache::default();
        cache.rebuild(1, 13.0, "a\nb\n".into());
        cache.band = Some((2, 19.0, 19.0));
        cache.rebuild(2, 13.0, "a\nb\nc\n".into());
        assert_eq!(cache.band, Some((2, 19.0, 19.0)));
    }

    /// 用真实排版结果构造 galley：每行一段不同长度的文本。
    fn galley_of(lines: &[&str]) -> std::sync::Arc<egui::Galley> {
        let ctx = egui::Context::default();
        // 字体要到第一次 run 之后才可用。
        let mut warm = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(800.0, 600.0),
                )),
                ..Default::default()
            },
            |_| {},
        );
        warm.textures_delta.clear();
        let mut job = egui::text::LayoutJob::default();
        let fmt = egui::TextFormat {
            font_id: egui::FontId::monospace(13.0),
            line_height: Some(19.0),
            ..Default::default()
        };
        job.append(&lines.join("\n"), 0.0, fmt);
        job.wrap.max_width = f32::INFINITY;
        ctx.fonts_mut(|f| f.layout_job(job))
    }

    /// 「一个源码行 = 一个视觉行」是「行号取自行下标」的前提：
    /// 排版结果必须逐行对齐，字符数累加等于全文。
    #[test]
    fn one_source_line_is_one_galley_row() {
        let lines: Vec<String> = (0..200).map(|i| format!("第 {i} 行 内容 {i}")).collect();
        let refs: Vec<&str> = lines.iter().map(|s| s.as_str()).collect();
        let g = galley_of(&refs);
        assert_eq!(g.rows.len(), refs.len(), "不换行时视觉行数 = 源码行数");
        let mut acc = 0usize;
        for (i, row) in g.rows.iter().enumerate() {
            assert_eq!(
                row.text().trim_end_matches('\n'),
                lines[i].as_str(),
                "第 {i} 视觉行的内容错位"
            );
            acc += row.char_count_including_newline().0;
        }
        assert_eq!(
            acc,
            lines.join("\n").chars().count(),
            "各行字符数累加 = 全文"
        );
    }

    /// 二分出可见区间（新实现）与逐行线性过滤（旧实现等价）必须给出同一批行：
    /// 少一行 = 行号缺失，多一行 = 白画。视口位置/高度取多种组合。
    #[test]
    fn visible_rows_covers_exactly_the_clip_rect() {
        let lines: Vec<String> = (0..200).map(|i| format!("第 {i} 行 内容 {i}")).collect();
        let refs: Vec<&str> = lines.iter().map(|s| s.as_str()).collect();
        let g = galley_of(&refs);
        for at_y in [0.0f32, 3.0, -18.0, 250.0, 3000.0] {
            for h in [100.0f32, 1.0, 600.0] {
                let clip =
                    egui::Rect::from_min_max(egui::pos2(0.0, at_y), egui::pos2(600.0, at_y + h));
                for at_y2 in [0.0f32, -120.0, 500.0] {
                    let at = egui::pos2(0.0, at_y2);
                    let (first, last) = visible_rows(&g.rows, clip, at);
                    let top = clip.top() - at.y;
                    let bottom = clip.bottom() - at.y;
                    let brute: Vec<usize> = (0..g.rows.len())
                        .filter(|&i| {
                            let r = &g.rows[i];
                            r.pos.y + r.row.size.y >= top && r.pos.y <= bottom
                        })
                        .collect();
                    assert_eq!(
                        (first..last).collect::<Vec<usize>>(),
                        brute,
                        "二分区间与线性扫描不符 (clip={clip:?} at={at:?})"
                    );
                }
            }
        }
    }
    /// 增量更新行首/字符数/行宽必须和整篇重建逐项一致：覆盖插入新行、
    /// 跨行删除、CJK/ASCII 混排、文首/文末/空文档等边界。
    #[test]
    fn incremental_edit_matches_full_rebuild() {
        let mono = 16.0f32;
        let mut old = String::from("第一行 abc\n\n第三行 长一点\n第四行\n");
        let mut cache = SourceCache::default();
        cache.rebuild(1, mono, old.clone());
        let edits: &[(usize, usize, &str)] = &[
            (0, 0, "新\n"),
            (2, 3, ""),
            (1, 0, "插\n入"),
            (0, 2, "替换掉\r\n"),
            (4, 0, "x"),
            (1000, 0, "\n结尾"),
            (0, 0, ""),
            (0, 1, ""),
            (2, 2, "\n\n"),
            (0, 9999, "只剩一行"),
            (0, 0, "\n"),
            (1, 0, "再来一行中文"),
        ];
        for (ei, &(pos, del, ins)) in edits.iter().enumerate() {
            let a = old
                .char_indices()
                .nth(pos)
                .map(|(i, _)| i)
                .unwrap_or(old.len());
            let b = old[a..]
                .char_indices()
                .nth(del)
                .map(|(i, _)| a + i)
                .unwrap_or(old.len());
            let first = cache
                .byte_starts
                .partition_point(|&bs| bs <= a)
                .saturating_sub(1);
            let char_a = cache.starts[first] + old[cache.byte_starts[first]..a].chars().count();
            let old_chars_removed = old[a..b].chars().count();
            let mut new = old.clone();
            new.replace_range(a..b, ins);
            cache.apply_edit(a, b, ins, &new, char_a, old_chars_removed, 2, mono);
            let mut fresh = SourceCache::default();
            fresh.rebuild(2, mono, new.clone());
            assert_eq!(
                cache.starts,
                fresh.starts,
                "行首字符下标不一致，编辑={:?}",
                (pos, del, ins)
            );
            assert_eq!(cache.byte_starts, fresh.byte_starts, "行首字节下标不一致");
            assert_eq!(cache.chars, fresh.chars, "总字符数不一致");
            assert_eq!(cache.line_widths.len(), fresh.line_widths.len());
            for (i, (a, b)) in cache
                .line_widths
                .iter()
                .zip(fresh.line_widths.iter())
                .enumerate()
            {
                assert!(
                    (a - b).abs() < 1e-3,
                    "迭代 {ei} 第 {i} 行宽度 {a} != {b} new={new:?}"
                );
            }
            assert!(
                (cache.content_w - fresh.content_w).abs() < 1e-3,
                "content_w {} != {}",
                cache.content_w,
                fresh.content_w
            );
            old = new;
        }
    }
    /// 真实敲字走源码模式：文档必须同步更新，缓存也要当场增量更新到
    /// 「和整篇重建完全一致」，下一帧不再付全量重扫。
    #[test]
    fn source_mode_typing_updates_doc_and_cache_incrementally() {
        let mut doc = Document::new("第一行 abc\n\n第三行", None);
        let mut state = EditorState::default();
        let theme = Theme::get(crate::theme::ThemeKind::Light);
        let ctx = egui::Context::default();
        let frame = |doc: &mut Document, state: &mut EditorState, events: Vec<egui::Event>| {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(800.0, 900.0),
                )),
                events,
                ..Default::default()
            };
            let mut out = ctx.run_ui(input, |root| {
                egui::CentralPanel::default().show(root, |ui| {
                    let _ = show_source_mode(ui, doc, state, &theme, &ctx, true, 1);
                });
            });
            out.textures_delta.clear();
        };
        frame(&mut doc, &mut state, vec![]);
        // 点空白聚焦到文末，再敲一个字。
        let pos = egui::pos2(400.0, 800.0);
        frame(
            &mut doc,
            &mut state,
            vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: Default::default(),
                },
            ],
        );
        frame(
            &mut doc,
            &mut state,
            vec![egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: Default::default(),
            }],
        );
        frame(&mut doc, &mut state, vec![]);
        frame(&mut doc, &mut state, vec![egui::Event::Text("新".into())]);
        assert_eq!(doc.source(), "第一行 abc\n\n第三行新");
        assert_eq!(
            state.source.rev, doc.rev,
            "输入后缓存修订号必须跟上文档，否则下一帧又会全量重建"
        );
        let mut fresh = SourceCache::default();
        fresh.rebuild(doc.rev, state.source.mono, doc.source());
        assert_eq!(state.source.starts, fresh.starts);
        assert_eq!(state.source.byte_starts, fresh.byte_starts);
        assert_eq!(state.source.chars, fresh.chars);
        assert!((state.source.content_w - fresh.content_w).abs() < 1e-3);
    }
}
