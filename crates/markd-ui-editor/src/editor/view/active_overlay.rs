//! 活动文本编辑态的渲染后处理：书签标记、图表折叠提示、链接打开、
//! 待落光标/查找选区、原生选区空行补色、当前行高亮，以及跨块选区的
//! 活动块补色、按下锚点、拖拽上报与焦点收敛。

use super::super::*;
use super::edit_text::line_content_inset;

pub(in crate::editor) struct ActiveOverlayArgs<'a> {
    pub ui: &'a mut egui::Ui,
    pub theme: &'a Theme,
    pub state: &'a mut EditorState,
    pub edit_kind: &'a EditKind,
    pub active_buf: &'a mut String,
    pub block: &'a Block,
    pub idx: usize,
    pub id: egui::Id,
    pub out: &'a mut egui::text_edit::TextEditOutput,
    /// 点击进入编辑时 `pending_caret` 的坐标修正（提示框带标题时正文起点更低）。
    pub pending_caret_offset: egui::Vec2,
    pub row_resp: egui::Response,
    pub code_scroll: Option<(egui::Rect, Option<f32>)>,
    pub actions: &'a mut Vec<Action>,
    pub active_sel_slot: Option<egui::layers::ShapeIdx>,
    pub clip: egui::Rect,
    pub gutter_w: f32,
    pub pad: f32,
    pub body_w: f32,
    pub changed: bool,
    pub cursor_idx: usize,
    pub selection: Option<(usize, usize)>,
    /// 活动块是文档最后一块空行（续写位置）：当前行高亮按落字后的整行高度铺。
    pub blank_trailing: bool,
    /// 当前编辑文本的字号，用于把高亮带向内收到文字实际行框。
    pub text_size: f32,
}

pub(in crate::editor) struct ActiveOverlayOut {
    pub response: egui::Response,
    pub changed: bool,
    pub cursor_idx: usize,
    pub selection: Option<(usize, usize)>,
}

/// 把新的光标/选区写回 TextEdit 状态，并同步本帧输出，后续绘制光标与选区
/// 立刻使用对齐后的下标（不会闪一帧旧位置）。
fn store_cursor_range(
    ctx: &egui::Context,
    id: egui::Id,
    out: &mut egui::text_edit::TextEditOutput,
    range: egui::text::CCursorRange,
) {
    let mut ts = out.state.clone();
    ts.cursor.set_char_range(Some(range));
    out.state = ts.clone();
    ts.store(ctx, id);
    out.cursor_range = Some(range);
}

/// 原生 TextEdit 的退格/删除键按单个 `char` 删除，多码点字素簇（如
/// `💡` + `U+FE0F`）会被删一半、留下不可见的变体选择符（或表情本体删不掉）。
/// TextEdit 改完缓冲后，如果本帧恰好只删了一个字符且它属于多码点字素簇，
/// 就把整簇一起清掉并把光标收到簇首；重新构造的缓冲由调用方写回文档。
pub(in crate::editor) fn repair_grapheme_deletion(
    ctx: &egui::Context,
    id: egui::Id,
    pre: &str,
    buf: &mut String,
    out: &mut egui::text_edit::TextEditOutput,
    cursor_idx: &mut usize,
    selection: &mut Option<(usize, usize)>,
) -> bool {
    let old: Vec<char> = pre.chars().collect();
    let new: Vec<char> = buf.chars().collect();
    if old.len() != new.len() + 1 {
        return false;
    }
    let mut p = 0usize;
    while p < new.len() && old[p] == new[p] {
        p += 1;
    }
    let mut s = 0usize;
    while s < new.len() - p && old[old.len() - 1 - s] == new[new.len() - 1 - s] {
        s += 1;
    }
    if p + s != new.len() {
        return false;
    }
    let deleted = p;
    let Some((cs, ce)) = render::grapheme_span_at(pre, deleted) else {
        return false;
    };
    if ce.saturating_sub(cs) <= 1 {
        return false;
    }
    let rebuilt: String = old[..cs].iter().chain(old[ce..].iter()).collect();
    *buf = rebuilt;
    let pos = cs.min(buf.chars().count());
    let range = egui::text::CCursorRange::one(egui::text::CCursor::new(pos));
    store_cursor_range(ctx, id, out, range);
    *cursor_idx = pos;
    *selection = None;
    true
}

/// 原生 TextEdit 的光标按字符下标移动，会停在多码点字素簇（如
/// `💡` + `U+FE0F`、肤色修饰、ZWJ 序列）中间。这里把落在簇内部的
/// 光标收束到簇首或簇尾：鼠标操作按指针在簇内的左右半边决定，
/// 键盘/选区变化按相对上一帧光标的方向决定。
fn snap_active_graphemes(
    ui: &egui::Ui,
    id: egui::Id,
    out: &mut egui::text_edit::TextEditOutput,
    prev_cursor: usize,
) {
    let Some(range) = out.cursor_range else {
        return;
    };
    let pointer_active = ui.input(|i| {
        i.pointer.primary_down()
            || i.pointer.any_pressed()
            || i.pointer.primary_clicked()
            || i.pointer.is_decidedly_dragging()
    });
    // 光标没动、指针也没在操作：上一帧已收束过，不必每帧在整段文本上重跑字素切分。
    if !pointer_active
        && range.primary.index.0 == prev_cursor
        && range.secondary.index.0 == prev_cursor
    {
        return;
    }
    let pointer = ui.input(|i| {
        i.pointer
            .interact_pos()
            .or_else(|| i.pointer.press_origin())
    });
    let (p_idx, s_idx) = {
        let text = out.galley.text();
        let snap = |idx: usize| -> usize {
            let Some((s, e)) = render::grapheme_span_around(text, idx) else {
                return idx;
            };
            if pointer_active && let Some(p) = pointer {
                let local = p - out.galley_pos;
                let xs = out
                    .galley
                    .pos_from_cursor(egui::text::CCursor::new(s))
                    .center()
                    .x;
                let xe = out
                    .galley
                    .pos_from_cursor(egui::text::CCursor::new(e))
                    .center()
                    .x;
                return if local.x >= (xs + xe) * 0.5 { e } else { s };
            }
            if idx > prev_cursor { e } else { s }
        };
        (snap(range.primary.index.0), snap(range.secondary.index.0))
    };
    if p_idx != range.primary.index.0 || s_idx != range.secondary.index.0 {
        let mut next = range;
        next.primary = egui::text::CCursor::new(p_idx);
        next.secondary = egui::text::CCursor::new(s_idx);
        next.h_pos = None;
        store_cursor_range(ui.ctx(), id, out, next);
    }
}

/// 活动块双击选词：用字素簇口径覆盖 egui 原生按字符选词的选择范围，
/// 让双击多码点 emoji 只选中整个表情（而不是一个零宽变体选择符或把
/// 后面的词一起选进来）。
fn select_word_graphemes(ui: &egui::Ui, id: egui::Id, out: &mut egui::text_edit::TextEditOutput) {
    if !out.response.response.double_clicked() {
        return;
    }
    let Some(p) = ui.input(|i| i.pointer.interact_pos()) else {
        return;
    };
    let local = p - out.galley_pos;
    let (a, z) = {
        let text = out.galley.text();
        let raw = out.galley.cursor_from_pos(local).index.0;
        render::word_bounds_graphemes(text, raw)
    };
    let len = out.galley.text().chars().count();
    let (a, z) = (a.min(len), z.min(len));
    if a >= z {
        return;
    }
    let range =
        egui::text::CCursorRange::two(egui::text::CCursor::new(z), egui::text::CCursor::new(a));
    store_cursor_range(ui.ctx(), id, out, range);
}

pub(in crate::editor) fn finish_active_text(args: ActiveOverlayArgs<'_>) -> ActiveOverlayOut {
    let ActiveOverlayArgs {
        ui,
        theme,
        state,
        edit_kind,
        active_buf,
        block,
        idx,
        id,
        out,
        pending_caret_offset,
        row_resp,
        code_scroll,
        actions,
        active_sel_slot,
        clip,
        gutter_w,
        pad,
        body_w,
        mut changed,
        mut cursor_idx,
        mut selection,
        blank_trailing,
        text_size,
    } = args;
    // 编辑态书签标记：按 galley 里的标签位置叠画，点击打开书签弹窗。
    if !matches!(
        edit_kind,
        EditKind::Code { .. }
            | EditKind::Diagram(_)
            | EditKind::CodeGroup { .. }
            | EditKind::FrontMatter
    ) {
        let hit = render::draw_bookmark_markers(ui, theme, &out.galley, out.galley_pos, idx, &[]);
        if let Some((id, pos)) = hit.context {
            actions.push(Action::BookmarkContextMenu(id, pos));
        } else if let Some(id) = hit.clicked {
            actions.push(Action::BookmarkClick(id));
        }
    }

    // 图表部分源码模式：折叠后的超长 data URI 行右侧叠加一个
    // 提示标签「[内嵌图片 128KB]」，让用户知道这里藏了图片、多大。
    // 提示只画在 painter 上，不进缓冲区 → 光标/文本完全不受影响。
    if matches!(edit_kind, EditKind::Diagram(_)) {
        for (line, bytes) in render::fold_hint_lines(&active_buf) {
            if let Some(placed) = out.galley.rows.get(line) {
                let kb = bytes / 1024;
                let label = if kb > 0 {
                    format!("[内嵌图片 {kb} KB]")
                } else {
                    "[内嵌图片]".to_string()
                };
                let x = out.galley_pos.x + placed.row.size.x + 10.0;
                let y = out.galley_pos.y + placed.pos.y + placed.row.size.y * 0.5;
                ui.painter().text(
                    egui::pos2(x, y),
                    egui::Align2::LEFT_CENTER,
                    label,
                    egui::FontId::proportional(theme.body * 0.85),
                    theme.accent,
                );
            }
        }
    }

    // 编辑态里 Cmd/Ctrl+单击链接才打开；普通点击只把光标
    // 放进链接，并露出 `[标签](地址)` 源码供修改。
    if out.response.response.clicked() && ui.input(|i| i.modifiers.command || i.modifiers.ctrl) {
        if let Some(p) = ui.input(|i| i.pointer.interact_pos()) {
            let ci = render::cursor_index_at_pos(&out.galley, p - out.galley_pos);
            if let Some(url) = render::link_at_markdown(&active_buf, ci) {
                actions.push(Action::OpenLink(url));
            }
        }
    }
    // 点击进入编辑：把光标放到刚才点击的位置，而不是跳到末尾/居中
    if let Some(off) = state.pending_caret.take() {
        let len = active_buf.chars().count();
        let pos = render::cursor_index_at_pos(&out.galley, off + pending_caret_offset).min(len);
        let ccursor = egui::text::CCursor::new(pos);
        store_cursor_range(ui.ctx(), id, out, egui::text::CCursorRange::one(ccursor));
        cursor_idx = pos;
        // 点击进入新块是单点落光标：清掉上一块可能残留的选区，
        // 否则标题首帧会因 stale selection 误判成「有选区」而藏起 `#`。
        selection = None;
    }
    // 查找/替换跳转：把命中的文字选中（字符下标按当前缓冲算）。
    if let Some((bi, a, b)) = state.select_req
        && bi == idx
    {
        state.select_req = None;
        let keep_focus = std::mem::take(&mut state.select_no_focus);
        let len = active_buf.chars().count();
        let (a, b) = (a.min(len), b.min(len));
        store_cursor_range(
            ui.ctx(),
            id,
            out,
            egui::text::CCursorRange::two(egui::text::CCursor::new(a), egui::text::CCursor::new(b)),
        );
        if !keep_focus {
            out.response.request_focus();
        }
        cursor_idx = a;
    }
    // 原生 TextEdit 落光标/双击后，把光标收束到完整字素簇上；再覆盖双击选词。
    snap_active_graphemes(ui, id, out, state.last_cursor);
    select_word_graphemes(ui, id, out);
    let cr = out.cursor_range;
    // 原生 TextEdit 选区（Shift+方向键、源码模式外未转成跨块的选区）
    // 选中空行时 egui 只画半行高的一小条；补一条整行宽的高亮，
    // 全选时空白行也能一眼看出被选中了（空行没有文字，盖在上面无妨）。
    if state.cross_sel.is_none()
        && let Some(r) = cr
    {
        let (a, b) = (r.primary.index.0, r.secondary.index.0);
        if a != b {
            let band_left = out.response.rect.left().min(out.galley_pos.x);
            let band_right = out
                .response
                .rect
                .right()
                .max(out.galley_pos.x + out.galley.size().x);
            let shapes = render::selected_empty_row_bands(
                &out.galley,
                out.galley_pos,
                (a, b),
                band_left,
                band_right,
                theme.selection,
            );
            if !shapes.is_empty() {
                match code_scroll {
                    Some((clip, _)) => {
                        ui.painter()
                            .with_clip_rect(clip)
                            .add(egui::Shape::Vec(shapes));
                    }
                    None => {
                        ui.painter().add(egui::Shape::Vec(shapes));
                    }
                }
            }
        }
    }
    // VS Code 风格的当前行高亮：从行号栏右侧铺到正文列右缘，
    // 半透明垫在文字之下也不会影响阅读；编辑器失焦时仍然保留。
    // 右缘只到正文列（不是整个编辑区），空文档里它才不会变成
    // 一条紧贴工具条、横贯全屏的色带。
    // 失焦后 TextEdit 不再返回 cursor_range，用上次记录的光标位置兜底。
    // 跨块选区覆盖活动块时不画：它在槽位回填的选区底色之后绘制，
    // 叠上去会把光标所在那一行的选区染深一档（accent 14 alpha），
    // 造成「其它行一种蓝、某一行更深」的割裂效果。
    let cross_sel_on_block =
        render::cross_sel_chars(state.cross_sel, idx, block.plain().chars().count()).is_some();
    if !cross_sel_on_block {
        let caret_idx = cr
            .map(|r| r.primary.index.0)
            .unwrap_or_else(|| state.last_cursor.min(active_buf.chars().count()));
        let mut acc = 0usize;
        let mut band: Option<(f32, f32)> = None;
        for row in &out.galley.rows {
            let n = row.char_count_including_newline().0;
            if caret_idx < acc + n {
                band = Some((out.galley_pos.y + row.pos.y, row.row.size.y));
                break;
            }
            acc += n;
        }
        if band.is_none() {
            if let Some(row) = out.galley.rows.last() {
                band = Some((out.galley_pos.y + row.pos.y, row.row.size.y));
            }
        }
        // 空块的 galley 只有一条高度为 0 的空 row，
        // 用编辑框实际高度兜底，光标停在空行时也能看到整行高亮。
        let band = band.filter(|(_, h)| *h > 0.5).or_else(|| {
            let r = out.response.rect;
            (r.height() > 0.0).then_some((r.top(), r.height()))
        });
        // 行尾空行（Block::Blank）仍是紧凑 9px 占位，但落字后会变成整行段落：
        // 当前行高亮提前按落字后的整行铺开并从块顶对齐，与光标中心一致，
        // 落字瞬间高亮带不会突然往下跳。中间空行下面还有内容，仍按紧凑行居中。
        let band = if blank_trailing {
            Some((out.response.rect.top(), theme.blank_edit_height()))
        } else {
            band.map(|(top, h)| {
                if matches!(block, Block::Blank { .. }) && h < theme.blank_edit_height() - 0.5 {
                    let full = theme.blank_edit_height();
                    (top + h * 0.5 - full * 0.5, full)
                } else {
                    (top, h)
                }
            })
        };
        if let Some((top, h)) = band {
            // 行距留白不铺进当前行高亮带：上缘离开上一行墨迹一点距离，
            // 空行刚换行还没输入文字时也不会看起来贴着上一行；与光标用同一内缩。
            let inset = line_content_inset(ui, h, text_size).min(h * 0.22);
            let top = top + inset;
            let h = (h - inset * 2.0).max(1.0);
            // 正文列左缘（也是普通段落当前行的起点）。
            let column_left = clip.left() + gutter_w + pad;
            let column_right = (column_left + body_w)
                .min(clip.right() - 4.0)
                .max(column_left + 1.0);
            // 代码块 / 代码组 / 内容提示：浅蓝当前行底色的起点固定在正文文本
            // 首字母列（与光标左右移动无关），输入时不会跟着光标来回伸缩。
            // 代码块从代码首列起，内容提示从图标盒右侧的正文首列起，绝不顶到
            // 卡片最左边把左侧图标小盒子也盖住；右缘仍锚定正文列右缘。
            let anchored_to_text = matches!(
                edit_kind,
                EditKind::Code { .. } | EditKind::CodeGroup { .. } | EditKind::Callout { .. }
            );
            let left = if anchored_to_text {
                let origin = out.galley_pos - egui::vec2(out.galley.rect.left(), 0.0);
                origin
                    .x
                    .clamp(column_left, (column_right - 1.0).max(column_left))
            } else {
                column_left
            };
            let right = column_right.max(left + 1.0);
            // 当前行底色用圆角矩形，比通栏直角块更清爽，和引用/代码块的
            // 圆角语言一致；高度贴合行框，圆角 6px 不吞掉首尾字符。
            ui.painter().rect_filled(
                egui::Rect::from_min_max(
                    egui::Pos2::new(left, top),
                    egui::Pos2::new(right, top + h),
                ),
                6.0,
                theme.line_highlight(),
            );
        }
    }
    let resp = out.response.clone();
    // 活动块（含空行）起拖由 text_response 的兜底分支接管：
    // 拖出本块落到别的渲染态块时以光标为锚点建立跨块选区。
    // 这里不再在按下帧预置选区，否则普通点击会残留。
    if resp.changed() {
        changed = true;
    }
    let len = active_buf.chars().count();
    // 跨块选区的字符坐标以「所见文本」计，编辑态 galley 用的是
    // 缓冲区原文（可能含 **、[](…) 等隐藏标记），需要换算。
    let plain_text = block.plain();
    let plain_len = plain_text.chars().count();
    let selected_text_block = text_selection_block(block);
    // 代码块同样能按字符定位（缓冲 == 所见文本 == 代码本身），
    // 只是它不走 text_response，所以单独放行；它的下标换算必须
    // 恒等：plain_char_index/buffer_char_range 会跳过换行符，
    // 用在多行代码上会把锚点整体往上挪几行。
    let code_block = line_selectable_block(block);
    let char_addressable = selected_text_block || code_block;
    let galley_to_plain = |gi: usize| -> usize {
        if code_block {
            gi
        } else {
            render::plain_char_index(&out.galley, &plain_text, gi)
        }
    };
    // 跨块选区扫过活动块：补画选中底色（垫在文字下层，
    // 槽位在 TextEdit 之前已预留），并按指针位置上报精确
    // 终点字符。没有这一段，选区拖回活动块时就会断掉。
    // 活动块的行带：横向从内容列左缘铺到可用宽度右缘，
    // 纵向给 ±8px 容差（块间距里的按下也算落在本行）。
    // 与渲染态 text_response 的行带口径一致，否则同一个
    // 选区在活动块/渲染态块交界处会出现一边能拖一边不能拖、
    // 高宽窄也不一样的断层。
    let band_left = ui.min_rect().left().min(out.galley_pos.x);
    // 引用块编辑态：TextEdit 在 `add_space(pad_left)` 之后才开始排版，外层横向 Ui
    // 的 min_rect 左缘落在引用竖线/内边距处。选区底色若从这里起画，整行选中时会
    // 向左超出文字边界、把引用左侧也涂上蓝色，和相邻渲染态行对不齐；这里把选区行带
    // 左缘收回到正文起点。
    // 引用内列表块则用单个多行 TextEdit，引用内边距与列表标记槽走的是首行
    // `leading_space`，所以正文起点还要再加上首项的引用内边距与标记槽宽。
    let sel_band_left = match edit_kind {
        // 代码块 / 代码组 / Front Matter 的 TextEdit 嵌在内外两层内边距与行号栏
        // 之后，外层 `ui.min_rect()` 左缘落在外壳左边。选区左缘若跟着外壳走，
        // 整行被选中时会把未选中的左内边距 / 行号栏也涂蓝；收回到正文起点
        // `galley_pos.x`，与渲染态代码块同一口径。
        EditKind::Code { .. }
        | EditKind::CodeGroup { .. }
        | EditKind::FrontMatter
        | EditKind::Quote { .. } => out.galley_pos.x,
        EditKind::List { items } if items.first().is_some_and(|i| i.quote > 0) => {
            let first = items.first().unwrap();
            let quote_pad =
                render::quote_indent(first.quote) + theme.quote_bar_width + render::QUOTE_PAD_X;
            let plan = render::list_marker_plan(theme, first.indent, &first.marker, first.checked);
            out.galley_pos.x + quote_pad + plan.marker_left + plan.slot_w
        }
        _ => band_left,
    };
    let band_right = ui
        .max_rect()
        .right()
        .max(out.galley_pos.x + out.galley.size().x);
    let band_hit = egui::Rect::from_min_max(
        egui::pos2(band_left - 8.0, resp.response.rect.top() - 8.0),
        egui::pos2(band_right, resp.response.rect.bottom() + 8.0),
    );
    // 终点延伸只认活动块自身的行高（横向仍铺满内容列），
    // 块与块之间的空档交给下方统一的「最近块」兜底：
    // 否则活动块 ±8px 的按下容差会把离下一块更近的空档
    // 也抢成自己的行尾，拖到下一块上沿时选不到下一块。
    let row_hit = egui::Rect::from_min_max(
        egui::pos2(band_left - 8.0, resp.response.rect.top()),
        egui::pos2(band_right, resp.response.rect.bottom()),
    );
    // 拖选经过当前可见的 `<span …>` / `</span>` 标签或行内公式 `$…$`
    // 源码时，交给 TextEdit 原生缓冲区选区处理：跨选区按所见文本（plain）
    // 坐标换算会跳过这些标记字符，把拖出的选区错映射到正文（HTML 源码
    // 删不掉，或公式左侧 `$` 选不中）。原生选区按下标工作，能精确选中/删除
    // 整段可见源码；这里清掉 cross_sel，后续分支不再建立/延伸跨选区。
    let native_tag_press_cell: Option<usize> =
        if selected_text_block && state.press_hit.is_some_and(|h| h.block == idx) {
            ui.input(|i| {
                if !i.pointer.primary_down() || !i.pointer.is_decidedly_dragging() {
                    return None;
                }
                let cur = i.pointer.interact_pos()?;
                if cur.y < row_hit.top() || cur.y > row_hit.bottom() {
                    return None;
                }
                let press = i.pointer.press_origin().unwrap_or(cur);
                let (pcell, _) = render::press_cells(&out.galley, press - out.galley_pos);
                let cur_idx = render::cursor_index_at_pos(&out.galley, cur - out.galley_pos);
                let lo = pcell.min(cur_idx);
                let hi = pcell.max(cur_idx).saturating_add(1);
                (render::range_has_visible_html_span_tag(&out.galley, lo, hi)
                    || render::range_has_visible_inline_math(&out.galley, lo, hi))
                .then_some(pcell)
            })
        } else {
            None
        };
    let native_html_tag_drag = native_tag_press_cell.is_some();
    if native_html_tag_drag {
        state.cross_sel = None;
    }
    if char_addressable
        && let Some((s0, e0)) = render::cross_sel_chars(state.cross_sel, idx, plain_len)
    {
        let range = if code_block {
            (s0, e0)
        } else {
            render::buffer_char_range(&out.galley, &plain_text, (s0, e0))
        };
        // 活动块同样按行带铺色：左到内容列左缘、右到可用宽度
        // 右缘，和渲染态块对齐，选区跨块时不会出现宽窄不一的断层。
        // 代码编辑框画在不透明 panel 里，垫底的选区色会被面板盖住：
        // 改成半透明叠在文字之上（与渲染态代码块同一口径）。
        let (color, slot) = if code_block {
            (render::selection_overlay(theme), None)
        } else {
            (theme.selection, active_sel_slot)
        };
        let shapes = render::selection_shapes(
            &out.galley,
            out.galley_pos,
            range,
            color,
            Some((sel_band_left, band_right)),
        );
        if !shapes.is_empty() {
            match slot {
                Some(slot) => {
                    ui.painter().set(slot, egui::Shape::Vec(shapes));
                }
                None => match code_scroll {
                    // 非换行代码编辑区：选区高亮按内容视口裁剪，
                    // 横向滚动时不会伸到面板外或盖住滚动条。
                    Some((clip, _)) => {
                        ui.painter()
                            .with_clip_rect(clip)
                            .add(egui::Shape::Vec(shapes));
                    }
                    None => {
                        ui.painter().add(egui::Shape::Vec(shapes));
                    }
                },
            }
        }
    }
    if char_addressable
        && state.cross_sel.is_some()
        && ui.input(|i| i.pointer.primary_down())
        && let Some(p) = ui.input(|i| i.pointer.interact_pos())
        && row_hit.contains(p)
    {
        let ci = render::cursor_index_at_pos(&out.galley, p - out.galley_pos);
        let ci = galley_to_plain(ci);
        actions.push(Action::CrossDrag(idx, ci.min(plain_len), false));
    }
    if let Some(r) = cr {
        let a = r.primary.index.0;
        let b = r.secondary.index.0;
        cursor_idx = a.min(len);
        selection = if a == b {
            None
        } else {
            Some((a.min(b).min(len), a.max(b).min(len)))
        };
        // 原生选区也要保证「按下那个字」在选区内：按在 `<span …>` 标签字符的
        // 右半边时，egui 光标会落到该字之后，直接拖选会漏掉最左边的 `<`。
        // 这里把与按下字符格相交的选区端点扩到完整包含按下格，并写回 TextEdit
        // 自己的光标状态，下一次退格才会连 `<` 一起删掉。
        if let Some(pcell) = native_tag_press_cell
            && let Some((s0, e0)) = selection
            && pcell < len
        {
            let mut na = s0;
            let mut ne = e0;
            if pcell < na {
                na = pcell;
            } else if pcell >= ne {
                ne = (pcell + 1).min(len);
            }
            if (na, ne) != (s0, e0) {
                let forward = r.primary.index.0 <= r.secondary.index.0;
                let (prim, sec) = if forward { (na, ne) } else { (ne, na) };
                let mut ts = out.state.clone();
                ts.cursor.set_char_range(Some(egui::text::CCursorRange::two(
                    egui::text::CCursor::new(prim),
                    egui::text::CCursor::new(sec),
                )));
                ts.store(ui.ctx(), id);
                selection = Some((na, ne));
                cursor_idx = if forward { ne } else { na };
            }
        }
    }
    // 在编辑态块内按下鼠标 → 记下按下位置，作为从本块
    // 拖出时的跨块选区锚点（否则锚点会变成拖出时已到行尾的光标）。
    let pressed_now = ui.input(|i| i.pointer.button_pressed(egui::PointerButton::Primary));

    // 纯图片段落的编辑态缓冲是完整 `![alt](url)` 源码，`plain()` 却只有 alt：
    // 两者长度/下标完全不同，不能拿源码上的按下点去算 plain 字符格并记 press_hit。
    // 否则从源码中部起拖、指针拖出块外时会由兜底逻辑生成一个错位的 cross_sel，
    // 它抢在 TextEdit 原生选区前面消费退格，而裁剪剩余 Markdown 时又会把整张
    // 图片原样拼回去，表现为「源码明明选中了，按退格却删不掉」。这里不再记录
    // 错位锚点：块内选区交给 TextEdit，拖出块外则走越界兜底按整块原子选区处理。
    if pressed_now
        && !super::super::selection::pure_image_block(block)
        // 用锁定的按下点，不用当前指针：按下帧里指针往往已经
        // 微移了几像素（事件批处理），换算出的字符格就偏一个字。
        && let Some(p) = ui
            .input(|i| i.pointer.press_origin())
            .or_else(|| ui.input(|i| i.pointer.interact_pos()))
        // 按在行首标记/上下留白里也要记录锚点，否则会退回
        // 上一次光标位置，拖出的选区就只覆盖「一部分」。
        && band_hit.contains(p)
    {
        // 用点击位置直接在 galley 上映射字符：按下那一帧
        // TextEdit 可能还没返回 cursor_range，cursor_idx
        // 仍是初始值（行尾），会把锚点记错。
        // 缓冲区下标 → 所见文本下标（跳过 ** 等隐藏标记）。
        let local = egui::vec2(p.x - out.galley_pos.x, p.y - out.galley_pos.y);
        let (cell, caret) = render::press_cells(&out.galley, local);
        let cell = galley_to_plain(cell).min(plain_len);
        let cell_end = render::grapheme_end_at(&plain_text, cell)
            .min(plain_len)
            .max(cell);
        // 拖动期间保持按下前那一帧的标记露出状态（例如部分源码模式下已经
        // 露出 `<span …>` 标签）：不能因为拖选开始就切回隐藏排版，否则标签
        // 会当场收起，既看不到也无法按位置选中/删除。
        state.drag_reveal_cursor = Some(state.last_cursor.min(len));
        state.press_hit = Some(PressHit {
            block: idx,
            cell,
            cell_end,
            caret: galley_to_plain(caret).min(plain_len),
        });
    }
    // 编辑态文本块内直接拖动也要建立跨块选区。此前活动块
    // 完全依赖 TextEdit 原生选区，而标题（大字号、无自定义
    // layouter）和含行内代码/加粗等隐藏标记的段落，原生选区
    // 在这类 galley 上常常只定位光标、拖不出高亮（用户反馈
    // 「点标题能动光标，拖却选不中」）。这里在按下锚点已记录、
    // 且确认为拖动后，用所见文本坐标主动建立 cross_sel，
    // 终点由上面的分支逐帧延伸，高亮由 selection_shapes 统一绘制。
    if selected_text_block
        && !native_html_tag_drag
        && state.cross_sel.is_none()
        && ui.input(|i| i.pointer.primary_down())
        && ui.input(|i| i.pointer.is_decidedly_dragging())
        && let Some(hit) = state.press_hit.filter(|h| h.block == idx)
        && let Some(p) = ui.input(|i| i.pointer.interact_pos())
        && band_hit.contains(p)
    {
        let buf_ci = render::cursor_index_at_pos(&out.galley, p - out.galley_pos);
        let ci = render::plain_char_index(&out.galley, &plain_text, buf_ci);
        let ci = ci.min(plain_len);
        // 起点用按下点所在的字符格、终点用当前指针；
        // CrossDrag(start) 会让帧末聚合以锚点建选区，
        // 随后再延伸终点。锚点要按方向把按下那个字算进来，
        // 否则按在字符右半边时「第一个字」选不上。
        actions.push(Action::CrossDrag(idx, hit.anchor(ci, plain_len), true));
        actions.push(Action::CrossDrag(idx, ci, false));
    }
    // 鼠标点标签右侧空白：行尾标签后面没有任何字符，TextEdit 会把光标钳在
    // 标签末尾（视觉上仍落在胶囊右下角的内边距里），之后直接打字还会继续接进标签。
    // 这里把这次「点击空白」当成提交标签：补一个尾随空格，把光标放到标签胶囊外，
    // 后续输入才是标签外的正文。
    let pressed_now = ui.input(|i| i.pointer.button_pressed(egui::PointerButton::Primary));
    if pressed_now
        && selection.is_none()
        && state.cross_sel.is_none()
        // 代码块 / 代码组 / Front Matter / 图表不是行内标签场景（代码里的
        // `#include` 之类不能被误判成井号标签）。
        && !matches!(
            edit_kind,
            EditKind::Code { .. }
                | EditKind::CodeGroup { .. }
                | EditKind::FrontMatter
                | EditKind::Diagram(_)
        )
        && let Some(p) = ui.input(|i| i.pointer.press_origin())
        && row_hit.contains(p)
    {
        let chars: Vec<char> = active_buf.chars().collect();
        let spans = crate::ast::wiki_spans(&chars);
        let at_line_end = |at: usize| -> bool {
            at >= chars.len() || chars.get(at) == Some(&'\n')
        };
        if let Some(sp) = spans.iter().find(|sp| {
            cursor_idx == sp.end
                && at_line_end(sp.end)
                && {
                    let end_x = out.galley_pos.x
                        + out
                            .galley
                            .pos_from_cursor(egui::text::CCursor::new(sp.end))
                            .left();
                    // 点在标签右缘外侧的空白（留 1px 容差，点胶囊本身不触发）。
                    p.x > end_x + 1.0
                }
        }) {
            let insert_at = sp.end;
            let mut next: String = chars[..insert_at].iter().collect();
            next.push(' ');
            next.extend(chars[insert_at..].iter());
            *active_buf = next;
            let new_cursor = insert_at + 1;
            let range = egui::text::CCursorRange::one(egui::text::CCursor::new(new_cursor));
            store_cursor_range(ui.ctx(), id, out, range);
            cursor_idx = new_cursor;
            changed = true;
            ui.ctx().request_repaint();
        }
    }
    // 格式按钮（加粗/斜体等）用完选区后，把文本框里存的
    // 旧选区收敛成单点光标，不然那段文字会一直保持选中。
    if let Some((bi, pos)) = state.caret_req
        && bi == idx
    {
        state.caret_req = None;
        let pos = pos.min(len);
        let mut ts = out.state.clone();
        ts.cursor.set_char_range(Some(egui::text::CCursorRange::one(
            egui::text::CCursor::new(pos),
        )));
        ts.store(ui.ctx(), id);
        cursor_idx = pos;
        selection = None;
        resp.request_focus();
    }
    if let Some(f) = state.focus_req {
        if f == idx {
            resp.request_focus();
        }
    }
    // 整行响应 = TextEdit ∪ 行首标记区：点复选框/圆点不算
    // 「点在空白」，否则空白点击会把活动块切到文档末尾。
    ActiveOverlayOut {
        response: resp.response.union(row_resp),
        changed,
        cursor_idx,
        selection,
    }
}
