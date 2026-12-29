//! 编辑帧末的按键处理：跨块选区输入、代码组/语言切换、行首退格、自动配对、
//! 普通写回以及回车/上下箭头/Tab 等结构性按键。
//!
//! 这些逻辑都在块循环、空白点击与选区聚合之后执行，只依赖文档、编辑器状态与
//! 本帧收集到的按键/编辑结果，因此从主绘制流程独立出来，行为保持不变。

use super::super::*;

pub(in crate::editor) struct PostKeyInput {
    pub enter: bool,
    pub backspace: bool,
    pub up: bool,
    pub down: bool,
    pub tab: bool,
    pub shift: bool,
    pub active: usize,
    pub active_multiline: bool,
    pub active_buf: String,
    pub edit_kind: EditKind,
    pub changed: bool,
    pub buf_was_empty: bool,
    pub buf_ended_nl: bool,
    pub pre_buf: String,
    pub cursor_idx: usize,
    pub typed_pair: Option<String>,
    pub table_edit_src: Option<String>,
    pub lang_change: Option<String>,
    pub group_tab_switch: Option<usize>,
    pub group_lang_change: Option<String>,
    pub group_add_tab: bool,
    pub group_remove_tab: bool,
    pub list_tab: Option<bool>,
    pub new_active: Option<usize>,
    /// 代码类编辑块按下的 Tab / Shift+Tab：`Some(true)` 为向左反缩进。
    pub code_tab: Option<bool>,
    /// 当前编辑框的 TextEdit Id，用于同步缩进后的光标/选区状态。
    pub editor_id: egui::Id,
}

pub(in crate::editor) fn handle_post_keys(
    ctx: &egui::Context,
    doc: &mut Document,
    state: &mut EditorState,
    inp: PostKeyInput,
) -> EditorEvent {
    let PostKeyInput {
        enter,
        backspace,
        up,
        down,
        tab,
        shift,
        active,
        active_multiline,
        mut active_buf,
        edit_kind,
        mut changed,
        buf_was_empty,
        buf_ended_nl,
        pre_buf,
        cursor_idx,
        typed_pair,
        table_edit_src,
        mut lang_change,
        group_tab_switch,
        group_lang_change,
        group_add_tab,
        group_remove_tab,
        list_tab,
        new_active,
        code_tab,
        editor_id,
    } = inp;
    let mut pair_insert: Option<(usize, String)> = None;
    // ---------------- 结构性按键（回车 / 退格 / Tab）----------------
    // 终端持有键盘焦点时（read_only = true），按键全部归终端：
    // 编辑区不再处理回车/退格/Tab，否则在终端里按回车，编辑区的段落也跟着换行。
    if state.read_only {
        return EditorEvent::None;
    }

    // 连续输入 `---` 时先按普通文本显示三根横杠；用户按回车后才提交为分割线，
    // 并在下方新起一个空段落继续输入（兼容 Markdown 的 `---` 分隔线语法）。
    if enter
        && !shift
        && state.sel.is_none()
        && !pre_buf.contains('\n')
        && state.last_cursor >= pre_buf.chars().count()
        && crate::ast::is_rule_source(pre_buf.as_str())
        && matches!(
            doc.blocks.get(active),
            Some(Block::Paragraph { .. }) | Some(Block::Blank { .. })
        )
    {
        let rule_src = pre_buf.trim().to_string();
        doc.record();
        doc.edit_block(active, &rule_src);
        doc.insert_block_after(active, "");
        state.note_block_inserted(active + 1);
        state.enter_blanks.insert(active + 1);
        state.active = active + 1;
        state.blank_marker = Some(active + 1);
        state.focus_req = Some(active + 1);
        state.caret_req = Some((active + 1, 0));
        state.last_cursor = 0;
        state.sel = None;
        state.last_sel = None;
        state.cross_sel = None;
        state.table_sel = None;
        if let Some(fid) = ctx.memory(|m| m.focused()) {
            ctx.memory_mut(|m| m.surrender_focus(fid));
        }
        ctx.request_repaint();
        return EditorEvent::Changed;
    }

    // 分割线块是只读选中态：点击/双击只选中高亮，不进入源码编辑；
    // 选中后按退格删除整条分割线并落到相邻块，其它字符按键不改写源码。    // 分割线块是只读选中态：点击/双击只选中高亮，不进入源码编辑；
    // 选中后按退格删除整条分割线并落到相邻块，其它字符按键不改写源码。
    if matches!(doc.blocks.get(active), Some(Block::Rule { .. })) {
        state.focus_req = None;
        if backspace {
            doc.record();
            let new_active = if doc.blocks.len() > 1 {
                doc.remove_block(active);
                state.note_block_removed(active);
                active.min(doc.blocks.len().saturating_sub(1))
            } else {
                // 整篇只有一条分割线：退格后还原成空段落，保留可继续输入的位置。
                doc.edit_block(active, "");
                active
            };
            state.active = new_active;
            state.cross_sel = None;
            state.table_sel = None;
            state.sel = None;
            state.last_sel = None;
            state.last_cursor = 0;
            let editable_next = matches!(
                doc.blocks.get(new_active),
                Some(Block::Paragraph { .. })
                    | Some(Block::Heading { .. })
                    | Some(Block::Quote { .. })
                    | Some(Block::List { .. })
                    | Some(Block::Code { .. })
                    | Some(Block::CodeGroup { .. })
                    | Some(Block::Table { .. })
                    | Some(Block::LiveTable { .. })
                    | Some(Block::Diagram { .. })
                    | Some(Block::Footnote { .. })
                    | Some(Block::Blank { .. })
                    | Some(Block::Div { .. })
                    | Some(Block::Toc { .. })
            );
            state.focus_req = editable_next.then_some(new_active);
            if editable_next {
                state.caret_req = Some((new_active, 0));
            }
            ctx.request_repaint();
            return EditorEvent::Changed;
        }
        if let Some(i) = new_active
            && i != active
        {
            state.active = i;
            state.focus_req = (!matches!(
                doc.blocks.get(i),
                Some(Block::Math { .. })
                    | Some(Block::Rule { .. })
                    | Some(Block::FrontMatter { .. })
            ))
            .then_some(i);
            state.last_cursor = 0;
            ctx.request_repaint();
        }
        return EditorEvent::None;
    }

    // 数学 / 化学公式块是只读选中态：回车、退格、Tab 等结构性按键不能
    // 改写公式源码；点击其它块时仍在这里把 new_active 切过去并聚焦。
    if matches!(doc.blocks.get(active), Some(Block::Math { .. })) {
        // 公式块没有可聚焦的 TextEdit，不要留下指向它的旧聚焦请求。
        state.focus_req = None;
        if let Some(i) = new_active
            && i != active
        {
            state.active = i;
            state.focus_req = (!matches!(doc.blocks.get(i), Some(Block::Math { .. }))).then_some(i);
            state.last_cursor = 0;
            ctx.request_repaint();
        }
        return EditorEvent::None;
    }

    // ---------------- 代码块 Tab / Shift+Tab 缩进 ----------------
    // Tab 向右补 4 个空格，Shift+Tab 向左退 4 个空格；有选区时作用于选区覆盖的
    // 每一行，并把选区跟着原文字平移，连续按缩进不会丢失选中范围。
    if let Some(outdent) = code_tab {
        let res = super::super::code_indent::code_indent_edit(
            &active_buf,
            state.sel,
            state.last_cursor,
            outdent,
            super::super::code_indent::CODE_INDENT_WIDTH,
        );
        if res.changed {
            doc.record();
            doc.edit_block(active, &edit_kind.rebuild(&res.text));
            // 把新的光标/选区写回 TextEdit 自己的状态，否则下一帧它仍按旧下标
            // 抬起/落光标，连续按 Tab 会重复缩进同一行或选区直接消失。
            let mut ts = egui::TextEdit::load_state(ctx, editor_id).unwrap_or_default();
            let range = match res.selection {
                Some((a, b)) => egui::text::CCursorRange::two(
                    egui::text::CCursor::new(a),
                    egui::text::CCursor::new(b),
                ),
                None => egui::text::CCursorRange::one(egui::text::CCursor::new(res.cursor)),
            };
            ts.cursor.set_char_range(Some(range));
            ts.store(ctx, editor_id);
            state.last_cursor = res.cursor;
            state.sel = res.selection;
            state.last_sel = res.selection.map(|(a, b)| (active, a.min(b), a.max(b)));
            ctx.request_repaint();
            return EditorEvent::Changed;
        }
        // 没有可缩进/反缩进的内容也吞掉 Tab，不能再落到焦点切换或通用整块缩进。
        return EditorEvent::None;
    }

    // ---------------- 跨块选区：输入替换 / 退格删除 ----------------
    // 拖选出的跨块选区存在时，键盘输入优先作用于选区（Typora 行为）：
    // 打字 → 删除选中内容并插入新文字；退格 → 删除选中内容；
    // 选区由拖选建立时编辑框已失焦，不会与 TextEdit 的输入处理冲突。
    // 零长度 cross_sel 只是点击/起拖的瞬时锚点，不是真正选区：松手后清掉，
    // 让退格/输入继续交给活动 TextEdit 的原生选区或普通按键逻辑；按住鼠标
    // 起拖中的零长锚点必须保留，否则下一帧延伸选区时锚点会丢。
    if let Some(sel) = state.cross_sel {
        let (a, ac, b, bc) = crate::editor::selection::cross_sel_range(sel);
        if a == b && ac == bc && !ctx.input(|i| i.pointer.primary_down()) {
            state.cross_sel = None;
        }
    }
    if state.cross_sel.is_some_and(|sel| {
        let (a, ac, b, bc) = crate::editor::selection::cross_sel_range(sel);
        a != b || ac != bc
    }) {
        let typed: Option<String> = ctx.input(|i| {
            i.events.iter().find_map(|e| match e {
                egui::Event::Text(t) => Some(t.clone()),
                _ => None,
            })
        });
        // 回车和退格同样删除选区：拖选/全选出的脚注或整段文字若不接管回车，
        // 会落到后面的普通拆块分支，表现为「选中后按回车/退格删不掉」。
        if backspace || enter || typed.is_some() {
            apply_cross_sel_edit(doc, state, if enter { None } else { typed.as_deref() });
            ctx.request_repaint();
            return EditorEvent::Changed;
        }
    }

    // ---------------- 代码组：增删标签 / 切换标签 / 改当前标签语言 ----------------
    // 三种操作前都要先把当前标签的最新代码写回，否则刚输入的内容会丢。
    if group_add_tab || group_remove_tab {
        if let EditKind::CodeGroup { items, tab, quote } = &edit_kind {
            let mut items = items.clone();
            let quote = *quote;
            if let Some(it) = items.get_mut(*tab) {
                it.code = active_buf.clone();
            }
            let next_tab = if group_add_tab {
                // 新增分组插在当前组右侧并激活（与渲染态 Action::CodeGroupAddTab 同口径）。
                let next = (*tab + 1).min(items.len());
                items.insert(
                    next,
                    crate::ast::CodeGroupItem {
                        lang: String::new(),
                        code: String::new(),
                    },
                );
                next
            } else if items.len() > 2 {
                items.remove(*tab);
                (*tab).min(items.len() - 1)
            } else {
                // 代码组最低保留两个分组：菜单已禁用，这里兜底不改文档。
                return EditorEvent::None;
            };
            doc.record();
            doc.edit_block(active, &crate::ast::code_group_source_quoted(&items, quote));
            state.code_group_tab.insert(active, next_tab);
            state.focus_req = Some(active);
            state.caret_req = Some((active, 0));
            state.last_cursor = 0;
            state.sel = None;
            state.last_sel = None;
            ctx.request_repaint();
            return EditorEvent::Changed;
        }
    }
    // 切标签前必须先写回当前标签的代码，否则刚输入的内容会丢。
    if let Some(next) = group_tab_switch {
        if changed {
            doc.maybe_record();
            doc.edit_block(active, &edit_kind.rebuild(&active_buf));
        }
        state.code_group_tab.insert(active, next);
        state.focus_req = Some(active);
        state.caret_req = Some((active, 0));
        state.last_cursor = 0;
        state.sel = None;
        state.last_sel = None;
        ctx.request_repaint();
        return if changed {
            EditorEvent::Changed
        } else {
            EditorEvent::None
        };
    }
    if let (EditKind::CodeGroup { items, tab, quote }, Some(lang)) = (&edit_kind, group_lang_change)
    {
        let mut items = items.clone();
        let quote = *quote;
        if let Some(it) = items.get_mut(*tab) {
            // 缓冲里是本帧最新的代码，一起写回，避免换语言时丢字。
            it.code = active_buf.clone();
            it.lang = lang;
        }
        doc.record();
        doc.edit_block(active, &crate::ast::code_group_source_quoted(&items, quote));
        state.focus_req = Some(active);
        state.caret_req = Some((active, state.last_cursor.min(active_buf.chars().count())));
        state.sel = None;
        ctx.request_repaint();
        return EditorEvent::Changed;
    }

    // ---------------- 代码块换语言 ----------------
    // 先把本帧可能发生的文本修改按旧语言写回，再整体重建源码换语言，
    // 避免旧的 edit_kind 把新语言覆盖回去。
    if let Some(new_lang) = lang_change.take() {
        if changed {
            doc.maybe_record();
            let src = edit_kind.rebuild(&active_buf);
            doc.edit_block(active, &src);
        }
        let mut code = active_buf.trim_end_matches('\n').to_string();
        code.push('\n');
        doc.record();
        doc.edit_block(active, &format!("```{new_lang}\n{code}```"));
        return EditorEvent::Changed;
    }

    // ---------------- 行首退格：并回上一块 ----------------
    // 放在写回之前：以前这段在 `if changed { return }` 之后，删空那块文本的那一帧
    // 会直接提前返回，导致「行首退格」永远执行不到。
    // 围栏块（代码块/图表/代码组）例外：并块会把 ` ``` ` 连同代码一起塞进上一段，
    // 用户只想删第一行行首前那一个字符，结果整块代码掉成普通文字。
    // 这类块的退格保持光标不动，退出走空块连按两次回车或块头「删除」。
    if backspace
        && active > 0
        && state.sel.is_none()
        && active_buf == pre_buf
        && (buf_was_empty || state.last_cursor == 0)
        && !edit_kind.is_fenced()
        && !matches!(edit_kind, EditKind::List { .. })
    {
        merge_into_previous_block(doc, state, &active_buf);
        return EditorEvent::Changed;
    }

    // ---------------- 代码块末尾空行回车：退出代码块 ----------------
    // 光标在末尾空行上再按一次回车，退出代码块编辑（Typora 行为）：
    // 去掉末尾空行写回，在下方插入普通段落块并聚焦。判定条件：
    // 1) 本帧按了回车且 TextEdit 真的处理了它（changed 为真要求持有焦点）；
    // 2) 按键前缓冲已以换行结尾（末行是空行）——第一次回车只是新建行，不会命中；
    // 3) 本帧的改动恰好是在末尾追加一个换行且光标仍在缓冲末尾，
    //    排除「同帧打字 + 回车」「行中间回车」的误判。
    if enter
        && changed
        && matches!(edit_kind, EditKind::Code { .. } | EditKind::Diagram(_))
        && buf_ended_nl
        && state.sel.is_none()
        && cursor_idx == active_buf.chars().count()
        && active_buf == format!("{pre_buf}\n")
    {
        let code = active_buf.trim_end_matches('\n').to_string();
        doc.record();
        if code.is_empty() {
            // 空代码块退出：整块直接变成普通段落，不再插入新块
            doc.edit_block(active, "");
        } else {
            doc.edit_block(active, &edit_kind.rebuild(&code));
            doc.insert_block_after(active, "");
            state.note_block_inserted(active + 1);
            state.enter_blanks.insert(active + 1);
            state.active = active + 1;
        }
        state.blank_marker = Some(state.active);
        state.focus_req = Some(state.active);
        state.scroll_req = Some(state.active);
        state.scroll_top = false;
        state.last_cursor = 0;
        state.sel = None;
        return EditorEvent::Changed;
    }

    // ---------------- 自动配对（括号与引号） ----------------
    if changed && state.auto_pair {
        if let Some(close) = &typed_pair {
            let pos = cursor_idx.min(active_buf.chars().count());
            pair_insert = Some((pos, close.clone()));
        }
    }
    if let Some((pos, close)) = pair_insert {
        active_buf = insert_at_char(&active_buf, pos, &close);
        changed = true;
    }

    // ---------------- 普通输入写回 ----------------
    // 只在本帧真的改到了字时写回：egui 对「空代码块里按一次退格」这类没删掉
    // 任何东西的按键也报 changed，照写会把 "```rust\n```" 重排成带空行的等价
    // 源码，白白把文档标脏、撤销栈多塞一步空操作。
    // 表格要比对草稿重建出的源码：单元格里编辑的是草稿，`active_buf` 那份整块源码
    // 从头到尾没动过，照老口径判断会把每一次按键都当成「没改到字」而丢掉。
    let text_differs = match &table_edit_src {
        Some(src) => doc
            .blocks
            .get(active)
            .map(|b| b.source() != src.as_str())
            .unwrap_or(true),
        None => doc
            .blocks
            .get(active)
            .map(|b| block_editable_text(b) != active_buf)
            .unwrap_or(true),
    };
    if changed && text_differs {
        doc.maybe_record();
        let src = table_edit_src.clone().unwrap_or_else(|| {
            // 删空了就落成空段落：不要把标题的 #、列表的 - 这些残留标记
            // 当正文写回去，否则下一次退格只会在标记里删字符，永远合并不回上一行。
            // 围栏块反过来：` ``` ` 是块语义本身，正文删空（或只剩空格/缩进）
            // 也要把围栏写回去，否则「删掉最后一个字符」那一帧就把整块代码打回段落。
            if active_buf.trim().is_empty() && !edit_kind.is_fenced() {
                String::new()
            } else {
                edit_kind.rebuild(&active_buf)
            }
        });
        // 输入尚未提交的分割线语法（如 `---`）：先保留成普通段落文本，
        // 等回车提交，避免敲第三根横杠就被解析成 Rule 而退出编辑态。
        let defer_rule = table_edit_src.is_none()
            && !src.contains('\n')
            && crate::ast::is_rule_source(&src)
            && !matches!(doc.blocks.get(active), Some(Block::Rule { .. }));
        if defer_rule {
            doc.edit_block_as_paragraph(active, &src);
        } else {
            doc.edit_block(active, &src);
        }
        return EditorEvent::Changed;
    }

    // ---------------- 结构性按键 ----------------
    if let Some(i) = new_active {
        if i != active {
            state.active = i;
            // 公式 / 分割线块不可直接编辑源码，点击只选中并展示快捷操作/高亮，不请求文本焦点。
            state.focus_req = (!matches!(
                doc.blocks.get(i),
                Some(Block::Math { .. })
                    | Some(Block::Rule { .. })
                    | Some(Block::FrontMatter { .. })
            ))
            .then_some(i);
            state.last_cursor = 0;
            ctx.request_repaint();
        }
    }

    if enter && !active_multiline {
        let buf = active_buf.clone();
        let pos = state.last_cursor.min(buf.chars().count());
        // 标题文字首位按回车：编辑缓冲里不含 `# ` 前缀，不能按普通拆块把左侧
        // 空串 rebuild 成空标题、右侧裸文字掉成普通段落。这里和标题首位露出
        // `#` 同一口径——只在文字首位（无选区）时，在上方插入一个空段落，
        // 当前标题原样留在下方，光标落进新空行。
        if pos == 0
            && state.sel.is_none()
            && !buf.is_empty()
            && matches!(edit_kind, EditKind::Heading(_))
        {
            doc.record();
            doc.insert_block_before(active, "");
            state.note_block_inserted(active);
            state.enter_blanks.insert(active);
            // 新空行插在原块之前，active 下标仍是新空行；原标题整体下移到 active+1。
            state.active = active;
            state.blank_marker = Some(active);
            state.focus_req = Some(active);
            state.scroll_req = Some(active);
            state.scroll_top = false;
            state.last_cursor = 0;
            state.sel = None;
            return EditorEvent::Changed;
        }
        // 连续列表（一个块里含多项）：回车在光标所在项内部拆分，
        // 仍写回同一个列表块；空项回车则把该位置拆成普通空段落。
        if let EditKind::List { items } = &edit_kind {
            let quote = items.first().map(|i| i.quote).unwrap_or(0);
            let chars: Vec<char> = buf.chars().collect();
            let pos = pos.min(chars.len());
            let li = list_line_at(&buf, pos);
            let (ls, le) = list_line_char_range(&buf, li);
            let line_chars = &chars[ls..le];
            let col = pos.saturating_sub(ls).min(line_chars.len());
            let lines: Vec<String> = buf.split('\n').map(str::to_string).collect();
            let exit_src = if quote > 0 {
                EditKind::Quote { level: quote }.rebuild("")
            } else {
                String::new()
            };
            doc.record();
            if line_chars.iter().all(|c| c.is_whitespace()) {
                // 空列表项回车：退出列表。整个列表块拆成「前面的项 / 空段落 / 后面的项」，
                // 中间空段落成为活动块，继续输入就是普通段落。
                let mut before_metas = items.clone();
                if li < before_metas.len() {
                    before_metas.truncate(li);
                }
                let after_metas = if li + 1 < items.len() {
                    items[li + 1..].to_vec()
                } else {
                    Vec::new()
                };
                let before_lines = &lines[..li.min(lines.len())];
                let after_lines = if li + 1 < lines.len() {
                    &lines[li + 1..]
                } else {
                    &[][..]
                };
                let after_src = if after_lines.is_empty() {
                    String::new()
                } else {
                    list_source_from_lines(&after_lines.join("\n"), &after_metas, quote)
                };
                if li == 0 {
                    doc.edit_block(active, &exit_src);
                    if !after_src.is_empty() {
                        doc.insert_block_after(active, &after_src);
                        state.note_block_inserted(active + 1);
                    }
                    state.active = active;
                    state.enter_blanks.insert(active);
                } else {
                    let before_src =
                        list_source_from_lines(&before_lines.join("\n"), &before_metas, quote);
                    doc.edit_block(active, &before_src);
                    doc.insert_block_after(active, &exit_src);
                    state.note_block_inserted(active + 1);
                    if !after_src.is_empty() {
                        doc.insert_block_after(active + 1, &after_src);
                        state.note_block_inserted(active + 2);
                    }
                    state.active = active + 1;
                    state.enter_blanks.insert(active + 1);
                }
                state.blank_marker = Some(state.active);
                state.focus_req = Some(state.active);
                state.caret_req = Some((state.active, 0));
                state.last_cursor = 0;
                state.sel = None;
                state.last_sel = None;
                state.cross_sel = None;
                return EditorEvent::Changed;
            }
            let base =
                items
                    .get(li)
                    .or_else(|| items.last())
                    .cloned()
                    .unwrap_or(crate::ast::ListItem {
                        indent: 0,
                        marker: "-".to_string(),
                        checked: None,
                        content: Vec::new(),
                        line: String::new(),
                        quote,
                    });
            let inherited = if base.checked == Some(true) {
                replace_task_checkbox(&base.marker)
            } else if base.checked.is_none() {
                next_ordered_marker(&base.marker)
            } else {
                base.marker.clone()
            };
            let mut next_item = base.clone();
            next_item.marker = inherited;
            next_item.checked = if base.checked.is_some() {
                Some(false)
            } else {
                None
            };
            let left_line: String = line_chars[..col].iter().collect();
            let right_line: String = line_chars[col..].iter().collect();
            let mut new_lines = lines.clone();
            if li < new_lines.len() {
                new_lines[li] = left_line;
            } else {
                new_lines.push(left_line);
            }
            let insert_line_at = (li + 1).min(new_lines.len());
            new_lines.insert(insert_line_at, right_line);
            let mut new_metas = items.clone();
            if li >= new_metas.len() {
                while new_metas.len() < li {
                    new_metas.push(base.clone());
                }
                new_metas.push(base);
            }
            new_metas.insert((li + 1).min(new_metas.len()), next_item);
            let new_buf = new_lines.join("\n");
            let src = list_source_from_lines(&new_buf, &new_metas, quote);
            doc.edit_block(active, &src);
            let cursor: usize = new_lines[..=li.min(new_lines.len() - 1)]
                .iter()
                .map(|l| l.chars().count())
                .sum::<usize>()
                + (li + 1);
            state.active = active;
            state.focus_req = Some(active);
            state.caret_req = Some((active, cursor));
            state.last_cursor = cursor;
            state.sel = None;
            state.last_sel = None;
            state.cross_sel = None;
            ctx.request_repaint();
            return EditorEvent::Changed;
        }
        let (left, right) = split_at_char(&buf, pos);
        // 列表项（含任务项）/ 引用块：编辑缓冲已去掉行首标记，不能用
        // inherited_marker(buf)，要从 EditKind 拿到当前标记来继承。
        // Typora 行为：非空项回车继承同类标记；空项再回车退出该块级格式。
        let quote_prefix_for_new = match &edit_kind {
            EditKind::List { items } if items.first().is_some_and(|i| i.quote > 0) => {
                format!("{} ", ">".repeat(items[0].quote))
            }
            _ => String::new(),
        };
        let (marker, exit_prefix) = match &edit_kind {
            // 连续列表已在上面单独分支处理。
            EditKind::List { .. } => (String::new(), true),
            EditKind::Quote { level } => {
                if buf.trim().is_empty() {
                    // 空引用回车：当前块去掉 `>` 变普通段落，不再插入新块
                    (String::new(), true)
                } else {
                    // 新行继承相同引用层级（连续 `>`）。
                    (format!("{} ", ">".repeat((*level).max(1))), false)
                }
            }
            EditKind::Source => (inherited_marker(&buf), false),
            _ => (String::new(), false),
        };
        doc.record();
        if exit_prefix {
            // 退出列表 / 引用：当前空块直接写回正文（无标记），光标留在原块。
            // 引用里的列表项退出后保留引用行，继续留在引用内部。
            let exit_src = match &edit_kind {
                EditKind::List { items } if items.first().is_some_and(|i| i.quote > 0) => {
                    EditKind::Quote {
                        level: items[0].quote,
                    }
                    .rebuild("")
                }
                _ => buf.trim_end().to_string(),
            };
            doc.edit_block(active, &exit_src);
            state.focus_req = Some(active);
            state.last_cursor = 0;
            return EditorEvent::Changed;
        }
        doc.edit_block(active, &edit_kind.rebuild(&left));
        doc.insert_block_after(
            active,
            &format!("{}{}{}", quote_prefix_for_new, marker, right),
        );
        state.note_block_inserted(active + 1);
        // 回车拆出来的左右空块都记为「回车空段落」：连续回车时每个空块都保持完整
        // 段落高度，后续在最后一个空块里落字也不会让前面的空块塌回 9px。
        if matches!(doc.blocks.get(active), Some(Block::Blank { .. })) {
            state.enter_blanks.insert(active);
        }
        if matches!(doc.blocks.get(active + 1), Some(Block::Blank { .. })) {
            state.enter_blanks.insert(active + 1);
        }
        state.active = active + 1;
        state.blank_marker = Some(state.active);
        state.focus_req = Some(state.active);
        state.scroll_req = Some(state.active);
        state.scroll_top = false;
        state.last_cursor = marker.chars().count();
        return EditorEvent::Changed;
    }

    if up && state.last_cursor == 0 && active > 0 {
        state.active = active - 1;
        state.focus_req = Some(state.active);
        state.last_cursor = 0;
        ctx.request_repaint();
    }
    let down_at_block_end = match &edit_kind {
        EditKind::List { .. } => {
            let len = active_buf.chars().count();
            let last_line = active_buf.split('\n').count().saturating_sub(1);
            cursor_idx.min(len) >= len
                && list_line_at(&active_buf, cursor_idx.min(len)) >= last_line
        }
        _ => true,
    };
    if down && down_at_block_end && state.active + 1 < doc.blocks.len() {
        state.active = active + 1;
        state.focus_req = Some(state.active);
        state.last_cursor = 0;
        ctx.request_repaint();
    }
    if tab {
        if let Some(shift_tab) = list_tab {
            // 列表项：Tab 增加当前项缩进（成为子列表），Shift+Tab 退回上一级。
            if let EditKind::List { items } = &edit_kind {
                let len = active_buf.chars().count();
                let li = list_line_at(&active_buf, cursor_idx.min(len));
                let mut new_items = items.clone();
                let target = li.min(new_items.len().saturating_sub(1));
                if let Some(item) = new_items.get_mut(target) {
                    let step = state.tab_size.max(1);
                    let old_indent = item.indent;
                    let new_indent = if shift_tab {
                        old_indent.saturating_sub(step)
                    } else if old_indent >= crate::render::MAX_LIST_INDENT {
                        // 最多四级列表：已经到第四级时 Tab 不再继续增加缩进。
                        old_indent
                    } else {
                        (old_indent + step).min(crate::render::MAX_LIST_INDENT)
                    };
                    if new_indent != old_indent {
                        item.indent = new_indent;
                        let quote = new_items.first().map(|i| i.quote).unwrap_or(0);
                        let src = list_source_from_lines(&active_buf, &new_items, quote);
                        doc.record();
                        doc.edit_block(active, &src);
                        // 保持焦点与光标：缩进只改源码前缀，正文缓冲不变。
                        state.focus_req = Some(active);
                        return EditorEvent::Changed;
                    }
                }
            }
        } else if !matches!(edit_kind, EditKind::List { .. }) {
            let cur = active_buf.clone();
            let indent = " ".repeat(state.tab_size.max(1));
            let updated = if shift {
                cur.strip_prefix(indent.as_str())
                    .unwrap_or(&cur)
                    .to_string()
            } else {
                format!("{indent}{cur}")
            };
            if updated != cur {
                doc.record();
                doc.edit_block(active, &updated);
                return EditorEvent::Changed;
            }
        }
    }

    EditorEvent::None
}
