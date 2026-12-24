//! 活动文本编辑态的渲染后处理：书签标记、图表折叠提示、链接打开、
//! 待落光标/查找选区、原生选区空行补色、当前行高亮，以及跨块选区的
//! 活动块补色、按下锚点、拖拽上报与焦点收敛。

use super::super::*;

pub(in crate::editor) struct ActiveOverlayArgs<'a> {
    pub ui: &'a mut egui::Ui,
    pub theme: &'a Theme,
    pub state: &'a mut EditorState,
    pub edit_kind: &'a EditKind,
    pub active_buf: &'a String,
    pub block: &'a Block,
    pub idx: usize,
    pub id: egui::Id,
    pub out: &'a egui::text_edit::TextEditOutput,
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
}

pub(in crate::editor) struct ActiveOverlayOut {
    pub response: egui::Response,
    pub changed: bool,
    pub cursor_idx: usize,
    pub selection: Option<(usize, usize)>,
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
            let ci = out.galley.cursor_from_pos(p - out.galley_pos).index.0;
            if let Some(url) = render::link_at_markdown(&active_buf, ci) {
                actions.push(Action::OpenLink(url));
            }
        }
    }
    // 点击进入编辑：把光标放到刚才点击的位置，而不是跳到末尾/居中
    if let Some(off) = state.pending_caret.take() {
        let ccursor = out.galley.cursor_from_pos(off);
        let mut ts = out.state.clone();
        ts.cursor
            .set_char_range(Some(egui::text::CCursorRange::one(ccursor)));
        ts.store(ui.ctx(), id);
        cursor_idx = ccursor.index.0.min(active_buf.chars().count());
        // 点击进入新块是单点落光标：清掉上一块可能残留的选区，
        // 否则标题首帧会因 stale selection 误判成「有选区」而藏起 `#`。
        selection = None;
    }
    // 查找/替换跳转：把命中的文字选中（字符下标按当前缓冲算）。
    if let Some((bi, a, b)) = state.select_req
        && bi == idx
    {
        state.select_req = None;
        let len = active_buf.chars().count();
        let (a, b) = (a.min(len), b.min(len));
        let mut ts = out.state.clone();
        ts.cursor.set_char_range(Some(egui::text::CCursorRange::two(
            egui::text::CCursor::new(a),
            egui::text::CCursor::new(b),
        )));
        ts.store(ui.ctx(), id);
        out.response.request_focus();
        cursor_idx = a;
    }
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
            let left = clip.left() + gutter_w + pad;
            let right = (left + body_w).min(clip.right() - 4.0).max(left + 1.0);
            ui.painter().rect_filled(
                egui::Rect::from_min_max(
                    egui::Pos2::new(left, top),
                    egui::Pos2::new(right, top + h),
                ),
                0.0,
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
            Some((band_left, band_right)),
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
        let ci = out.galley.cursor_from_pos(p - out.galley_pos).index.0;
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
        state.press_hit = Some(PressHit {
            block: idx,
            cell: galley_to_plain(cell).min(plain_len),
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
        && state.cross_sel.is_none()
        && ui.input(|i| i.pointer.primary_down())
        && ui.input(|i| i.pointer.is_decidedly_dragging())
        && let Some(hit) = state.press_hit.filter(|h| h.block == idx)
        && let Some(p) = ui.input(|i| i.pointer.interact_pos())
        && band_hit.contains(p)
    {
        let buf_ci = out.galley.cursor_from_pos(p - out.galley_pos).index.0;
        let ci = render::plain_char_index(&out.galley, &plain_text, buf_ci);
        let ci = ci.min(plain_len);
        // 起点用按下点所在的字符格、终点用当前指针；
        // CrossDrag(start) 会让帧末聚合以锚点建选区，
        // 随后再延伸终点。锚点要按方向把按下那个字算进来，
        // 否则按在字符右半边时「第一个字」选不上。
        actions.push(Action::CrossDrag(idx, hit.anchor(ci, plain_len), true));
        actions.push(Action::CrossDrag(idx, ci, false));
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
