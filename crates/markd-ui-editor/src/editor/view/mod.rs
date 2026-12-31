//! 混合模式（Hybrid View）主绘制流程：活动块源码编辑，其余块渲染。
//!
//! `show_editor` 只做「一帧的编排」：解析滚动/选区请求、按视口裁剪块循环、
//! 绘制滚动条与捕获空白点击，最后把按键交给帧末处理。具体职责拆在同目录子模块：
//!
//! - [`gutter`] / [`scrollbar`]：行号栏尺寸与绘制、悬浮滚动条与淡出动画。
//! - [`active_text`]：活动块编辑态的 TextEdit 与各类文本块渲染。
//! - [`code_edit`]：代码块 / YAML Front Matter / 代码组的编辑面板与功能栏。
//! - [`table_editor`]：活动表格的单元格编辑、选区与行列/对齐操作。
//! - [`active_overlay`]：活动块编辑后的书签、当前行高亮、按下锚点与焦点收敛。
//! - [`selection_frame`]：跨块拖选聚合、端点兜底与越界自动滚动。
//! - [`blank_click`]：编辑区空白/空行点击落光标与右键位置判定。
//! - [`post_keys`]：跨块输入替换、代码组切换、行首退格、自动配对与结构性按键。
//! - [`edit_text`]：标题编辑态露出 `#` 标记的小工具。

use super::body_fold;
use super::*;

mod active_overlay;
mod active_text;
mod blank_click;
pub mod block_drag;
mod code_edit;
mod edit_text;
mod gutter;
pub(in crate::editor) mod minimap;
mod post_keys;
mod scrollbar;
mod selection_frame;
mod table_editor;

use edit_text::*;
pub use edit_text::{paint_ghost_text, paint_ghost_text_clipped};

pub(super) use gutter::*;
pub(super) use scrollbar::*;

/// 空白点击调试：`MARKD_TRACE_BLANK=1 cargo run` 时打印判定结果。
pub(super) fn trace_blank(pos: &Option<egui::Pos2>, msg: &str) {
    if std::env::var("MARKD_TRACE_BLANK").is_ok() {
        eprintln!("[blank] pointer={pos:?} {msg}");
    }
}

/// 指针落在表格的哪个单元格（行, 列）；不在任何单元格上返回 None。
pub(in crate::editor) fn table_cell_at(
    rows: &[Vec<egui::Rect>],
    p: egui::Pos2,
) -> Option<(usize, usize)> {
    rows.iter()
        .enumerate()
        .find_map(|(ri, row)| row.iter().position(|r| r.contains(p)).map(|ci| (ri, ci)))
}

/// 文末最小尾距：保证滚到底后最后一块下方仍放得下一行激活空行（9px）及点击余量。
const BOTTOM_BREATHING_SPACE: f32 = 32.0;

#[allow(clippy::too_many_arguments, deprecated)]
pub fn show_editor(
    ui: &mut egui::Ui,
    doc: &mut Document,
    state: &mut EditorState,
    theme: &Theme,
    ctx: &egui::Context,
    images: &mut ImageCache,
    base_dir: Option<&Path>,
    outline: &[OutlineItem],
    source_mode: bool,
    focus_mode: bool,
    typewriter: bool,
    // 是否显示行号（配置里的 show_line_numbers）。
    show_line_numbers: bool,
    // 标签唯一编号：拼进 TextEdit 的 Id，光标/选中状态才不会被别的标签复用。
    tab_key: u64,
    actions: &mut Vec<Action>,
) -> EditorEvent {
    #[cfg(any(test, feature = "test-support"))]
    {
        state.last_minimap_rect = None;
    }
    state.doc_rev = doc.rev;
    // ---------------- AI LaTeX 定界符自动转换 ----------------
    // 大模型输出常用 `\(...\)` / `\[...\]`，主流 Markdown 不认；在 TextEdit 消费
    // 粘贴事件之前统一规范成 `$...$` / `$$...$$`，源码模式与混合模式同口径。
    ctx.input_mut(|i| {
        for event in i.events.iter_mut() {
            if let egui::Event::Paste(text) = event
                && crate::render::has_latex_delimiters(text)
            {
                *text = crate::render::normalize_math_paste(text);
            }
        }
    });
    // ---------------- 源码模式：整篇文档一个多行编辑器 ----------------
    if source_mode {
        // 源码模式里表格是纯文本，不存在活动单元格草稿；清掉旧草稿，
        // 免得此时按 Cmd+B 等快捷键把行内标记写进看不见的草稿里。
        state.table_keyboard_focus = false;
        state.table_draft = None;
        state.table_text_sel = None;
        state.table_cell = None;
        state.table_focus_range = None;
        state.table_draft_dirty = false;
        // 源码模式的行号栏底色带恒定显示；传入的开关只控制栏里是否写数字
        // （默认关闭）。混合模式则整条栏随开关显隐，两种模式此处语义不同。
        return show_source_mode(ui, doc, state, theme, ctx, show_line_numbers, tab_key);
    }

    // 编辑区空白处也要能落光标。先登记一个底层热区作为兜底；真正判定用
    // 本帧指针位置 + 块矩形（见 ScrollArea 之后）——不依赖哪个控件抢到这次
    // 点击，所以即使 ScrollArea/滚动条吃掉了事件，空白点击也不会丢。
    let bg = ui.interact(
        ui.max_rect(),
        Id::unique(("editor_blank", tab_key)),
        Sense::click(),
    );

    // 表格快捷工具条开关注入渲染层，渲染态与编辑态共用同一口径。
    render::set_table_bar_visible(ctx, !state.table_bar_hidden);
    let active = state.active.min(doc.blocks.len().saturating_sub(1));
    state.active = active;
    // 数学 / 化学公式块点击后保持静态渲染并固定显示右上角快捷操作盒：
    // 只把「当前活动块是公式」传给渲染层，不进入源码编辑态。
    let active_formula = matches!(doc.blocks.get(active), Some(Block::Math { .. }));
    render::code_ui::set_formula_pinned(ctx, active_formula.then_some(active));
    // 分割线块同样是只读选中态：点击只高亮整块，不进入源码编辑；退格删除。
    let active_rule = matches!(doc.blocks.get(active), Some(Block::Rule { .. }));
    render::set_active_rule(ctx, active_rule.then_some(active));
    // 表格单元格 Tab / Enter 导航：在 TextEdit 处理按键之前消费掉，
    // 否则多行 TextEdit 会把 Tab 当缩进插入、把 Enter 当换行插入。
    let table_active = matches!(
        doc.blocks.get(active),
        Some(crate::ast::Block::Table { .. })
    );
    // 表格快捷键：Ctrl/Cmd+Enter 在末尾加一行，Ctrl/Cmd+Shift+Enter 在末尾加一列。
    // 必须先于 Tab/Enter 导航与普通 Enter 消费，避免多行 TextEdit 把组合键当换行。
    if table_active && state.table_keyboard_focus && !state.read_only {
        let (cmd_shift_enter, cmd_enter) = ctx.input_mut(|i| {
            let add_col = i.consume_key(
                egui::Modifiers::COMMAND | egui::Modifiers::SHIFT,
                Key::Enter,
            ) || i
                .consume_key(egui::Modifiers::CTRL | egui::Modifiers::SHIFT, Key::Enter);
            let add_row = !add_col
                && (i.consume_key(egui::Modifiers::COMMAND, Key::Enter)
                    || i.consume_key(egui::Modifiers::CTRL, Key::Enter));
            (add_col, add_row)
        });
        if cmd_shift_enter && table_append_col(state, active) {
            ctx.request_repaint();
        } else if cmd_enter && table_append_row(state, active) {
            // 折叠态下加行要展开，否则新行落在隐藏区里看不见。
            if state.folded.contains(&active) {
                actions.push(Action::FoldToggle(active));
            }
            ctx.request_repaint();
        }
    }
    if table_active && !state.table_tab_nav_off && state.table_keyboard_focus && !state.read_only {
        let shift_tab = ctx.input_mut(|i| i.consume_key(egui::Modifiers::SHIFT, Key::Tab));
        let tab_plain = if shift_tab {
            false
        } else {
            ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Tab))
        };
        let enter_key = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Enter));
        if shift_tab || tab_plain || enter_key {
            let (nrows, ncols) = match doc.blocks.get(active) {
                Some(crate::ast::Block::Table { head, rows, .. }) => (
                    render::table_visible_data_rows_for(
                        state.folded.contains(&active),
                        &render::table_display(ctx),
                        rows.len(),
                    ) + 1,
                    head.len()
                        .max(rows.iter().map(|r| r.len()).max().unwrap_or(0))
                        .max(1),
                ),
                _ => (0, 0),
            };
            if let Some((_, r, c, _)) = state.table_cell.filter(|(b, _, _, _)| *b == active)
                && nrows > 0
                && ncols > 0
            {
                let r = r.min(nrows - 1);
                let c = c.min(ncols - 1);
                if enter_key && !shift_tab && !tab_plain {
                    if r + 1 < nrows {
                        state.table_focus = Some((r + 1, c));
                        state.table_cell = Some((active, r + 1, c, 0));
                        state.table_focus_caret = None;
                        state.table_focus_select_all = true;
                        state.table_caret_end = true;
                    } else {
                        state.table_focus = None;
                        state.table_cell = None;
                        state.table_keyboard_focus = false;
                        if let Some(fid) = ctx.memory(|m| m.focused()) {
                            ctx.memory_mut(|m| m.surrender_focus(fid));
                        }
                    }
                } else {
                    let idx_lin = r * ncols + c;
                    let last = nrows * ncols - 1;
                    let next = if shift_tab {
                        idx_lin.saturating_sub(1)
                    } else {
                        (idx_lin + 1).min(last)
                    };
                    let (nr, nc) = (next / ncols, next % ncols);
                    state.table_focus = Some((nr, nc));
                    state.table_cell = Some((active, nr, nc, 0));
                    state.table_focus_caret = None;
                    state.table_focus_select_all = true;
                    state.table_caret_end = true;
                }
            }
        }
    } else if !table_active {
        state.table_keyboard_focus = false;
    }
    // 即时渲染模式没有「整篇一个 TextEdit」：不拦截的话 Cmd/Ctrl+A 只会选中活动块的
    // 缓冲区，空块与其余段落毫无反应。这里统一把全选落到跨块选区，覆盖整篇文档
    // （包括空白行 Block::Blank），用户能看到确实全选了，复制/剪切/删除也走同一套逻辑。
    let editor_id = Id::unique(("block_edit", tab_key, active));
    let editor_focused = ctx.memory(|m| m.focused() == Some(editor_id));
    state.editor_focused = editor_focused;
    // 有悬浮窗/菜单/弹窗盖在编辑区上方时，Ctrl+A 属于那个窗口（架构图画布、
    // 输入框等都有自己的全选），不能抢它的按键。
    let has_upper_layer = ctx.memory(|m| {
        m.areas().visible_layer_ids().iter().any(|l| {
            matches!(
                l.order,
                egui::Order::Middle | egui::Order::Foreground | egui::Order::Debug
            )
        })
    });
    // 只在「确实要把这次 Ctrl+A 用于正文全选」时才消费按键事件；条件不满足时
    // 要留给上层窗口（架构图画布、输入框等）自己处理。
    let select_all_key =
        if editor_focused && !has_upper_layer && !state.read_only && !doc.blocks.is_empty() {
            ctx.input_mut(|i| {
                i.consume_key(egui::Modifiers::COMMAND, Key::A)
                    || i.consume_key(egui::Modifiers::CTRL, Key::A)
            })
        } else {
            false
        };
    if select_all_key {
        // 代码块 / 代码组（编辑的是当前标签页的代码）内第一次 Ctrl+A 只全选代码，
        // 保留 TextEdit 焦点与原生选区；再次 Ctrl+A 才升级成覆盖整篇文档的跨块选区。
        let code_region_len = match doc.blocks.get(active) {
            Some(Block::Code { .. }) => {
                Some(block_editable_text(&doc.blocks[active]).chars().count())
            }
            Some(Block::CodeGroup { items, .. }) => {
                let tab = state.group_tab(active).min(items.len().saturating_sub(1));
                Some(items.get(tab).map(|i| i.code.chars().count()).unwrap_or(0))
            }
            _ => None,
        };
        let select_code_first =
            code_region_len.is_some_and(|len| len > 0 && state.sel != Some((0, len)));
        if select_code_first && let Some(len) = code_region_len {
            let mut ts = egui::TextEdit::load_state(ctx, editor_id).unwrap_or_default();
            ts.cursor.set_char_range(Some(egui::text::CCursorRange::two(
                egui::text::CCursor::new(0),
                egui::text::CCursor::new(len),
            )));
            ts.store(ctx, editor_id);
            state.cross_sel = None;
            state.table_sel = None;
            state.last_sel = None;
            state.caret_req = None;
            state.focus_req = None;
            ctx.request_repaint();
        } else {
            let last = doc.blocks.len() - 1;
            let last_len = doc.blocks[last].plain().chars().count();
            state.cross_sel = Some((0, 0, last, last_len));
            state.table_sel = None;
            state.sel = None;
            state.last_sel = None;
            state.caret_req = None;
            state.focus_req = None;
            // 清掉活动块 TextEdit 里残留的原生选区（否则它仍会按旧光标范围自己画一遍），
            // 并把焦点交出去，后续输入由跨块选区统一处理（与拖选建立选区时一致）。
            let mut ts = egui::TextEdit::load_state(ctx, editor_id).unwrap_or_default();
            ts.cursor.set_char_range(Some(egui::text::CCursorRange::one(
                egui::text::CCursor::new(0),
            )));
            ts.store(ctx, editor_id);
            if let Some(fid) = ctx.memory(|m| m.focused()) {
                ctx.memory_mut(|m| m.surrender_focus(fid));
            }
            ctx.request_repaint();
        }
    }

    // ---------------- 剪贴板 TSV 互通（WPS / Excel ↔ Markdown 表格） ----------------
    // 1) 活动表格且单元格持焦点：把 TSV 从当前格起铺开（行列不够自动扩展）；
    // 2) 普通空段落 / 段落里粘贴：直接把 TSV 转成标准 Markdown 表格。
    let pasted_tsv = ctx.input(|i| {
        i.events.iter().find_map(|e| match e {
            egui::Event::Paste(t) if looks_like_tsv(t) => Some(t.clone()),
            _ => None,
        })
    });
    if let Some(text) = pasted_tsv {
        let table_focused = table_active
            && state.table_keyboard_focus
            && state
                .table_draft
                .as_ref()
                .is_some_and(|(b, _, _)| *b == active);
        let mut handled = false;
        if table_focused {
            let at = state
                .table_cell
                .filter(|(b, _, _, _)| *b == active)
                .map(|(_, r, c, _)| (r, c))
                .unwrap_or((0, 0));
            handled = paste_tsv_into_table(state, active, at, &text);
        } else if editor_focused
            && !state.read_only
            && matches!(
                doc.blocks.get(active),
                Some(Block::Paragraph { .. }) | Some(Block::Blank { .. })
            )
            && let Some(src) = tsv_to_markdown_table(&text)
        {
            let can_replace = doc
                .blocks
                .get(active)
                .is_some_and(|b| b.source().trim().is_empty());
            doc.record();
            let target = if can_replace {
                doc.edit_block(active, &src);
                active
            } else {
                doc.insert_block_after(active, &src);
                active + 1
            };
            state.active = target;
            state.table_draft = None;
            state.table_text_sel = None;
            state.table_focus = Some((0, 0));
            state.table_focus_select_all = true;
            state.table_focus_range = None;
            state.table_focus_caret = None;
            state.table_draft_dirty = false;
            state.focus_req = None;
            handled = true;
        }
        if handled {
            // 只抹掉这一条粘贴事件，别让 TextEdit 再把 TSV 原样插进单元格/段落。
            ctx.input_mut(|i| {
                i.events
                    .retain(|e| !matches!(e, egui::Event::Paste(t) if t == &text));
            });
            ctx.request_repaint();
        }
    }
    let active_multiline = doc
        .blocks
        .get(active)
        .map(|b| b.is_multiline())
        .unwrap_or(false);

    // 拖选进行中冻结「标记露出」：光标一进 `**`/反引号内部，成对标记从 0.1px
    // 变成正常字号，本行文字当场变宽、后面的字整体位移，指针下的字符映射跟着
    // 漂 1–2 个字符，表现为「段落里有行内代码时只选中半截」。静态编辑（点击、
    // 打字）仍按光标露出标记，行为不变。
    let drag_in_progress =
        ctx.input(|i| i.pointer.primary_down() && i.pointer.is_decidedly_dragging());

    // Front Matter 活动块是元数据卡片（不进入 TextEdit 编辑），结构性的
    // 回车/退格不能拿它当普通文本块去拆块或并块，编辑走元数据弹窗。
    let active_is_yfm = matches!(
        doc.blocks.get(active),
        Some(crate::ast::Block::FrontMatter { .. })
    );
    // 代码块语言/设置浮层打开时，键盘属于浮层（如行数输入框的 Enter 提交），
    // 不能再触发正文编辑器的拆块/换行/删除等全局按键逻辑，否则回车会落进文档。
    let code_pop_open = render::code_popover_open(ctx);
    let key_state = ctx.input(|i| {
        (
            !code_pop_open
                && i.key_pressed(Key::Enter)
                && !i.modifiers.command
                && !i.modifiers.ctrl
                && !active_is_yfm,
            !code_pop_open && i.key_pressed(Key::Backspace) && !active_is_yfm,
            !code_pop_open && i.key_pressed(Key::ArrowUp),
            !code_pop_open && i.key_pressed(Key::ArrowDown),
            !code_pop_open && i.key_pressed(Key::Tab),
            i.modifiers.shift,
        )
    });
    let (enter, backspace, up, down, tab, shift) = key_state;

    // 松开鼠标即清掉按下锚点：只在一次拖拽期间有效。
    if !ctx.input(|i| i.pointer.primary_down()) {
        state.press_hit = None;
        state.table_drag_from = None;
        state.drag_reveal_cursor = None;
    }
    // 跨块选区与表格单元格选区互斥：一旦有跨块选区（含从表格拖出去得到的整块选区），
    // 单元格选区就让位，避免两套高亮同时亮着、复制口径不一致。
    if state.cross_sel.is_some() {
        state.table_sel = None;
    }
    // 新按下（非 Shift、且按在编辑区内）时清掉上一次残留的跨块选区。否则若这次
    // 按下的命中判定失败（点在标记区/块间空档/布局切换中），锚点没被重新锁定，
    // 兜底逻辑会沿用旧 cross_sel 的起点，把新选区锚到上一次拖拽/点击的块——
    // 表现为「间歇性选不中、选区跑到别处」。Shift+点击要扩选、工具条/视口外的
    // 点击不能动正文选区，故排除。
    let press_in_editor = ctx.input(|i| i.pointer.press_origin()).is_some_and(|p| {
        ui.clip_rect().contains(p) && state.pointer_guard.is_none_or(|g| !g.contains(p))
    });
    // 表格快捷工具条也在编辑区矩形内，但点「居中 / 右对齐」时必须保留刚拖出的
    // 单元格选区（尤其整表选区），否则按下帧就被清掉，只能按活动单元格所在列生效。
    let press_on_table_bar = ctx.input(|i| i.pointer.press_origin()).is_some_and(|p| {
        ctx.memory(|m| {
            m.data
                .get_temp::<egui::Rect>(render::table_bar_rect_id())
                .is_some_and(|r| r.contains(p))
        })
    });
    if ctx.input(|i| i.pointer.button_pressed(egui::PointerButton::Primary))
        && !shift
        && press_in_editor
    {
        state.cross_sel = None;
        // 表格单元格选区同理：在格子里重新按下就清掉上一轮，拖动会重新建立。
        // 点在表格工具条上例外，选区要留给工具条读取（整表选区 → 整表对齐）。
        if !press_on_table_bar {
            state.table_sel = None;
        }
    }
    if press_in_editor && ctx.input(|i| i.pointer.button_pressed(egui::PointerButton::Primary)) {
        state.suppress_span_reveal = false;
    }
    if ctx.input(|i| {
        i.events.iter().any(|e| {
            matches!(
                e,
                egui::Event::Key { pressed: true, .. }
                    | egui::Event::Text(_)
                    | egui::Event::Paste(_)
            )
        })
    }) {
        state.suppress_span_reveal = false;
    }
    // 渲染层才有表格每格的矩形，本帧的单元格选区挂到 ctx，由它给选中的格子叠底色
    // （块循环之前写入，同帧生效）。
    ctx.memory_mut(|m| match state.table_sel {
        Some(sel) => {
            m.data.insert_temp(render::table_sel_id(), sel);
        }
        None => {
            m.data.remove_temp::<TableSel>(render::table_sel_id());
        }
    });
    let typed_pair: Option<String> = ctx.input(|i| {
        i.events.iter().find_map(|e| match e {
            egui::Event::Text(t) => pair_close(t).map(|s| s.to_string()),
            _ => None,
        })
    });

    // 只维护「活动块」的可编辑缓冲；其它块直接借用 doc.blocks。
    // 之前每帧把所有块的源码 clone 一遍，10 万字时要分配上千个 String。
    // 代码组特殊处理：编辑的是「当前标签的代码」，外层/内层围栏都不进缓冲。
    let edit_kind = match doc.blocks.get(active) {
        Some(Block::CodeGroup { items, quote, .. }) => EditKind::CodeGroup {
            items: items.clone(),
            tab: state.group_tab(active).min(items.len().saturating_sub(1)),
            quote: *quote,
        },
        Some(b) => EditKind::of(b),
        None => EditKind::Source,
    };
    let mut active_buf = match &edit_kind {
        EditKind::CodeGroup { items, tab, .. } => {
            items.get(*tab).map(|i| i.code.clone()).unwrap_or_default()
        }
        _ => doc
            .blocks
            .get(active)
            .map(block_editable_text)
            .unwrap_or_default(),
    };
    // 空块行首退格要并回上一块：这个判断必须基于「按键之前」的缓冲区，
    // 否则删掉最后一个字符的那一帧就会被误判成空块。
    let buf_was_empty = active_buf.is_empty();
    // 按键前的完整缓冲快照：TextEdit 会原地改写 active_buf，「末尾空行再按回车
    // 退出代码块」需要比对「本帧的改动是否恰好是在末尾追加了一个换行」，
    // 以排除同帧既打字又回车的误判。
    let pre_buf = active_buf.clone();
    let buf_ended_nl = pre_buf.ends_with('\n');

    // 代码块 / 代码组 / Front Matter 编辑态：Tab / Shift+Tab 用于 4 空格缩进。
    // 必须在绘制 TextEdit 之前把 Tab 事件从输入里摘掉，否则 egui 会把焦点移到
    // 下一个控件、TextEdit 自己也可能处理 Tab；`code_pop_open` 时键盘属于浮层。
    let mut code_tab: Option<bool> = None;
    if code_edit::is_code_edit(&edit_kind) && editor_focused && !code_pop_open {
        let shift_tab = ctx.input(|i| {
            i.events.iter().find_map(|e| match e {
                egui::Event::Key {
                    key: Key::Tab,
                    pressed: true,
                    modifiers,
                    ..
                } if !modifiers.command && !modifiers.ctrl && !modifiers.alt => {
                    Some(modifiers.shift)
                }
                _ => None,
            })
        });
        if let Some(shift_tab) = shift_tab {
            code_tab = Some(shift_tab);
            ctx.input_mut(|i| {
                i.events.retain(|e| {
                    !matches!(
                        e,
                        egui::Event::Key {
                            key: Key::Tab,
                            pressed: true,
                            ..
                        }
                    )
                });
            });
        }
    }

    // 内容提示的编辑缓冲只含正文（不含 `> [!KIND]` 与行首 `>`），回车直接由
    // TextEdit 插入裸 `\n` 即可；写回时 EditKind::Callout 会逐行补回 `> `。
    let mut changed = false;
    let mut new_active: Option<usize> = None;
    let mut active_rect: Option<egui::Rect> = None;
    // 兜底用已保存的光标位置，不能用行尾：点工具条/选项卡会让 TextEdit 失焦，
    // 那一帧拿不到 cursor_range，若按行尾兜底就会把真实光标改写到段尾。
    let mut cursor_idx = state.last_cursor.min(active_buf.chars().count());
    let mut selection: Option<(usize, usize)> = None;
    let mut table_edit_src: Option<String> = None;
    // 代码块编辑态里更换语言时置位，帧末统一处理
    let mut lang_change: Option<String> = None;
    // 代码组编辑态：切标签 / 改当前标签语言，帧末统一处理
    // （切标签前要先把当前标签的代码写回，否则会丢字）。
    let mut group_tab_switch: Option<usize> = None;
    let mut group_lang_change: Option<String> = None;
    // 代码组增删标签（编辑态，帧末写回当前标签代码后再改标签列表）。
    let mut group_add_tab = false;
    let mut group_remove_tab = false;
    // 本帧每个块实际占用的矩形：(块下标, 矩形)。空白点击靠它区分「点在块上」和「点在留白」。
    let mut block_rects: Vec<(usize, egui::Rect)> = Vec::new();
    // 本帧正文列左右缘（屏幕坐标）：块拖拽的手柄 / 导轨 / 落点线按它定位。
    let mut content_left = 0.0f32;
    let mut content_right = 0.0f32;
    // 连续引用组的矩形：(级别, 覆盖整组首尾内边距与块间空隙的矩形)。
    // 帧末合成一块四角圆角背景 + 一条连续左侧竖线，画在正文下层。
    let mut quote_groups: Vec<(usize, egui::Rect)> = Vec::new();
    // 列表项编辑态按下 Tab / Shift+Tab：记下方向，帧末统一调整缩进层级。
    let mut list_tab: Option<bool> = None;

    // 滚动条样式只改编辑区这一层：设置弹窗、侧栏、终端仍用 egui 的浮动细条。
    // 编辑区自己的悬浮条默认隐藏、不占正文宽度；滚动或鼠标在编辑区移动时才显形。
    apply_scrollbar_style(ui, theme);
    let now = ctx.input(|i| i.time);
    note_scrollbar_activity(state, ctx, ui.max_rect(), now);
    // 可见时才把 egui 的滚动条交互打开（自绘淡入淡出，egui 那张透明度全 0）。
    // 悬浮条 `floating_allocated_width = 0`，显隐不会改变正文宽度，也不会触发表格重排。
    let bar_interactive = scrollbar_opacity(state, now, ctx) > 0.0;

    let mut editor_scroll = egui::ScrollArea::vertical()
        .id_salt("editor_scroll")
        .auto_shrink([false, false])
        .scroll_bar_visibility(if bar_interactive {
            egui::scroll_area::ScrollBarVisibility::AlwaysVisible
        } else {
            egui::scroll_area::ScrollBarVisibility::AlwaysHidden
        });
    // 用户滚轮 / 触控板介入时立刻交还控制权：正在跑的回顶 / 到底动画取消。
    // 只看「本帧有没有新的滚轮事件」，不看 smooth_scroll_delta：刚滚完就点按钮时上一轮
    // 滚轮留下的平滑惯性还在衰减，那不是用户又在滚，不能把刚启动的动画打掉。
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
            state.reset_scroll_area(ui, ctx, "editor_scroll");
        }
    }
    if state.scroll_to_bottom_req {
        state.scroll_to_bottom_req = false;
        let to = (state.scroll_content_h - state.scroll_viewport_h).max(0.0);
        state.start_scroll_anim(now, to);
        if state.scroll_anim.is_some() {
            state.reset_scroll_area(ui, ctx, "editor_scroll");
        }
    }
    // 拖 / 点右侧缩略图：直接把正文跳到目标偏移（不走平滑动画，跟手）。
    if let Some(y) = state.scroll_to_y_req.take() {
        state.scroll_anim = None;
        state.reset_scroll_area(ui, ctx, "editor_scroll");
        editor_scroll = editor_scroll.vertical_scroll_offset(y.max(0.0));
        ctx.input_mut(|i| i.smooth_scroll_delta = egui::Vec2::ZERO);
        ctx.request_repaint();
    }
    let anim_y = state.scroll_anim_offset(now);
    if let Some(y) = anim_y {
        editor_scroll = editor_scroll.vertical_scroll_offset(y);
        // 清零残留的滚轮平滑分量：ScrollArea 读到非零 delta 会重启自己的滚动动画，
        // 和这里逐帧施加的偏移打架。
        ctx.input_mut(|i| i.smooth_scroll_delta = egui::Vec2::ZERO);
        ctx.request_repaint();
    }
    // 块拖拽靠近视口上下边缘：直接把 ScrollArea 偏移往前推，实现自动滚动。
    if let Some(y) = block_drag::autoscroll_offset(ctx, state) {
        editor_scroll = editor_scroll.vertical_scroll_offset(y);
        ctx.input_mut(|i| i.smooth_scroll_delta = egui::Vec2::ZERO);
        ctx.request_repaint();
    }
    let scroll_min_len = ui.spacing().scroll.handle_min_length;
    if let Some(y) = scrollbar_drag_offset(
        state,
        ctx,
        ui.max_rect(),
        now,
        bar_interactive,
        scroll_min_len,
    ) {
        state.scroll_anim = None;
        editor_scroll = editor_scroll.vertical_scroll_offset(y);
        ctx.input_mut(|i| i.smooth_scroll_delta = egui::Vec2::ZERO);
        ctx.request_repaint();
    }
    let scroll_out = editor_scroll
        // `show_viewport` 而不是 `show`：回调里能拿到「内容坐标系中的视口矩形」，
        // 于是可以只排版看得见的那几十块。帧成本原先与块数成正比
        // （实测每块约 23µs：1000 万字 24 万块 → 静置一帧 5.7s、首帧 13.9s），
        // 裁剪后只与视口内块数有关。
        .show_viewport(ui, |ui, view| {
            // ---------------- 排版表：本帧到底要排哪几块 ----------------
            let n = doc.blocks.len();
            // 模型的块级变更先落到表上：只作废受影响的区间，其余块高继续复用。
            let layout_changes = doc.take_changes();
            if !layout_changes.is_empty() {
                state.body_fold.invalidate_structure();
            }
            state.layout.apply(&layout_changes);
            state.layout.sync(n);
            // 正文宽度随窗口浮动，固定占可用宽度的约 90%；不设死宽度，
            // 所有块都按这个宽度换行，窄窗口下也不会把长段落横向裁掉。
            // 行号栏固定锚定在编辑区最左侧（宽度按全文行数分档折算，与源码模式共用），
            // 不参与版心居中，因此全窗口 / 部分窗口、源码 / 即时渲染 / 专注 /
            // 打字机模式下栏宽都按同一张档位表取值。
            let outer_w = ui.available_width();
            // 栏宽按**全文行数**分档（源码 / 即时渲染 / 专注 / 打字机共用同一张表），
            // 数值由 stats() 沿块求和得到，O(块数) 且不复制全文。
            let total_lines = doc.stats().lines;
            let gutter_w = gutter_width(ctx, show_line_numbers, total_lines);
            // 默认版心占可用宽度约 90%，随窗口浮动；用户从「视图 → 边距」显式设置
            // 左右边距后改按绝对边距排版（正文宽度 = 编辑区宽 - 左边距 - 右边距）。
            let legacy_page_w = (outer_w * 0.9).max(200.0);
            let legacy_pad = if show_line_numbers {
                0.0
            } else if focus_mode || typewriter {
                ((outer_w - legacy_page_w) / 2.0).max(0.0)
            } else {
                markd_platform::display::cm_to_pt_for_window(ctx, 1.4)
            };
            let legacy_text_left = legacy_pad + gutter_w;
            let legacy_body_w = (legacy_page_w - gutter_w)
                .min(outer_w - legacy_pad - gutter_w)
                .max(80.0);
            let legacy_right = (outer_w - legacy_text_left - legacy_body_w).max(0.0);
            let explicit_margins = state.margin_left.is_some() || state.margin_right.is_some();
            let (page_w, pad, body_w) = if explicit_margins {
                let left = state.margin_left.unwrap_or(legacy_text_left).max(0.0);
                let right = state.margin_right.unwrap_or(legacy_right).max(0.0);
                // 行号栏固定在编辑区最左侧：左边距小于栏宽时正文仍从栏右缘开始，避免被行号压住。
                let text_left = if show_line_numbers {
                    left.max(gutter_w)
                } else {
                    left
                };
                let body_w = (outer_w - text_left - right).max(80.0);
                let pad = (text_left - gutter_w).max(0.0);
                // 渲染层的版心宽度含行号栏，保持与默认分支同一口径。
                (body_w + gutter_w, pad, body_w)
            } else {
                (legacy_page_w, legacy_pad, legacy_body_w)
            };
            state.applied_margin_left = pad + gutter_w;
            state.applied_margin_right = (outer_w - (pad + gutter_w) - body_w).max(0.0);
            // 行号数字右缘距栏右边框固定物理 0.5 cm，右对齐到这条竖线。
            let gutter_pad = gutter_pad(ctx);
            // 与 paint_gutter 同一锚点（max_rect.left）：ScrollArea::vertical 的
            // clip.left 是 0，而 both 的是 8，统一用 max.left 才能让四种模式的
            // 行号数字与栏右缘都对齐。
            let viewport_left = ui.max_rect().left();
            // 版心宽度、正文字号、专注模式、行号栏档位都会改变块高：任一变了就整篇重测。
            // 第 4 项同时编码行号开关与宽度档位：关闭=0、开启=档位+1。开关切换
            // 或行数跨 999/9999/… 都会改变正文可用宽度，必须用新指纹触发重排，
            // 否则沿用旧块高会让行号与正文错位。
            state.layout.rebase([
                page_w as i32,
                theme.body as i32,
                focus_mode as i32,
                if show_line_numbers {
                    gutter_bucket(total_lines) + 1
                } else {
                    0
                },
            ]);
            if show_line_numbers && state.layout.lines_missing() > 0 {
                // 行数只在「表里还缺」时扫源码：打开文档扫一次，之后只补新增/改动块。
                state.layout.fill_lines(&doc.blocks);
            }
            // 内容原点（绝对坐标）：未滚动时等于视口上缘，向下滚动后会往上移出视口。
            // `view.min.y` 是内容坐标系里的滚动量，两者相加才是屏幕上的实际位置。
            let content_top = ui.max_rect().top();
            let fold_titles_only = state.body_fold.titles_only;
            let fold_animating = state.body_fold.pre_layout_sync_active(&doc.blocks, &mut state.layout, now);
            if fold_animating {
                ctx.request_repaint();
            }
            let fold_non_h_overrides = fold_titles_only || fold_animating;
            // 内容总高必须按整篇给，否则滚动条长度与可滚范围会缩水成一屏。
            let mut total_h = state.layout.total_height();
            ui.set_height(total_h);
            let range = state.layout.visible_range(view.min.y, view.height());
            let mut order: Vec<usize> = if n == 0 {
                Vec::new()
            } else {
                (range.start..range.end).collect()
            };
            // 活动块即使被滚出视口也要排版：它的 TextEdit 是本帧唯一的键盘入口，
            // 少排一帧就等于吞掉一个按键。折叠正文总览态下活动块不建 TextEdit，无需强塞。
            if n > 0 && !fold_titles_only && active < n && (active < range.start || active >= range.end) {
                order.push(active);
                order.sort_unstable();
            }
            // 把可见非标题块的覆盖高度更新到本帧动画进度，再取块顶坐标与推进高度快照。
            state.body_fold.sync_visible_overrides(&order, &doc.blocks, &mut state.layout, now);
            total_h = state.layout.total_height();
            ui.set_height(total_h);
            // 顶边 / 估算高度 / 起始行号都在排版借用语义之外先取好，
            // 循环体内就不再碰 `state.layout`（体内要改 state 的其它字段）。
            // 行号（Document::source 以 \n 连接各块）：画在编辑区左侧固定行号栏里。
            let mut anchors: Vec<f32> = Vec::with_capacity(order.len());
            let mut ests: Vec<f32> = Vec::with_capacity(order.len());
            let mut line_nos: Vec<u32> = Vec::with_capacity(order.len());
            for &idx in order.iter() {
                anchors.push(content_top + state.layout.top(idx));
                ests.push(state.layout.height_of(idx));
                line_nos.push(state.layout.lines_before(idx) + 1);
            }
            // 快开文档的块共享原文、行内树为空：只给本帧真正可见的块补行内树，
            // 代价与视口大小有关，与全文块数无关。
            for &idx in order.iter() {
                doc.ensure_inline(idx);
            }
            let blocks = &doc.blocks;
            // 回车新建的连续空段落：每个都按完整段落高度排版（含文档末尾的空行）；
            // 单独的 Markdown 分隔空行仍保持 9px 紧凑占位。
            let enter_blanks_snapshot = state.enter_blanks.clone();
            let full_blank_at = |i: usize| {
                matches!(blocks.get(i), Some(Block::Blank { .. }))
                    && enter_blanks_snapshot.contains(&i)
            };
            // 空行标记只服务「新建空白页 / 空白文章」的占行参考：追踪最新空行而不是
            // 光标所在行，块被删光/下标失效时清理；只有整篇仅一个初始空块时才自动
            // 登记，拖入已有内容的文档（哪怕开头带空行）不能在文章中间冒出标记点。
            if state.blank_marker.is_some_and(|m| m >= blocks.len()) {
                state.blank_marker = None;
            }
            if state.blank_marker.is_none()
                && blocks.len() == 1
                && active == 0
                && blocks.get(0).is_some_and(|b| {
                    matches!(b, Block::Blank { .. } | Block::Paragraph { .. })
                        && b.plain().trim().is_empty()
                })
            {
                state.blank_marker = Some(0);
            }
            // 行号栏底色 + 右缘分隔线：画在滚动视口的裁剪区里，固定在屏幕上，
            // 不随正文滚动移动，和逐块绘制的行号数字（按 viewport_left 定位）对齐。
            if show_line_numbers {
                paint_gutter(ui, theme, gutter_w);
            }
            ui.horizontal_top(|ui| {
                // `pad` / `body_w` 已在滚动视口开头按默认稿纸边距或用户设置的
                // 左右边距算好：`pad + gutter_w` 就是正文左缘到编辑区左缘的距离。
                // `add_space` 会直接推进横向游标，后面的 `ui.vertical` 不再补
                // item_spacing；不能再手动扣 spacing，否则正文起点会比行号栏右缘
                // 左移 7pt，既压进行号栏，又让左缘距离偏小。
                ui.add_space(pad + gutter_w);
                ui.vertical(|ui| {
                    ui.set_width(body_w);
                    // 块流间距全部由下方显式 `add_space(gap)` 控制（精确对齐参考页
                    // 外边距），块与块之间不能再叠一层默认 item_spacing；子块内部
                    // 布局在各自 scope 里恢复成全局默认间距。
                    let base_item_spacing = ui.spacing().item_spacing;
                    ui.spacing_mut().item_spacing.y = 0.0;
                    // 拖选时把越界指针钳进视口（与 render.rs 的 text_response 一致）：
                    // 鼠标甩到可视区域外时，越界点可能落在块间空档，钳到边缘才能
                    // 持续命中块、让选区跟着自动滚动一直延伸。但按下的点必须在
                    // 视口内，否则点工具条会被钳成「点了最上面的代码块」。
                    let raw_pos = ctx.input(|i| i.pointer.interact_pos());
                    let clip = ui.clip_rect();
                    let in_viewport = raw_pos.is_some_and(|p| clip.contains(p));
                    // 这次按下是否发生在编辑区里：按在工具条 / 菜单上时，
                    // 指针即使被钳进视口也不能延伸正文选区，否则点一次按钮
                    // 就会把选区终点改成工具条正下方那一行，看起来「选区突然变大」。
                    let press_in_editor = ctx
                        .input(|i| i.pointer.press_origin())
                        .is_some_and(|p| clip.contains(p));
                    let drag_pos = raw_pos.map(|p| {
                        if in_viewport {
                            p
                        } else {
                            egui::Pos2::new(p.x, p.y.clamp(clip.top() + 1.0, clip.bottom() - 1.0))
                        }
                    });
                    // 行号统一画在编辑区左侧固定列里，正文左缘不可用 resp.rect.left()
                    // 推：列表/任务项的 resp 是去掉行首缩进与标记（复选框/圆点/编号）
                    // 后的内容 Label，按它会算出落在正文里的 x，行号就叠进任务列表了。
                    // 列左缘与列宽由外层 horizontal/vertical 定好；块与块之间不再靠
                    // 流式推进，而是各自按绝对矩形排版，这样才允许中间「跳」一块。
                    let col_x = ui.cursor().min.x;
                    let col_w = ui.available_width();
                    content_left = col_x;
                    content_right = col_x + col_w;
                    // 引用背景/竖线统一占一个绘制槽：排在块正文之前，保证垫在文字下层。
                    let quote_bg_slot = ui.painter().add(egui::Shape::Noop);
                    // 新建空白文档首行的「开始输入...」占位提示也占一个前置槽：
                    // 画在块正文/光标之前，避免遮住闪烁光标；文案只绘制不进文档。
                    let placeholder_slot = ui.painter().add(egui::Shape::Noop);
                    let mut y = 0.0f32;
                    let mut measured: Vec<(usize, f32)> = Vec::with_capacity(order.len());
                    for (k, &idx) in order.iter().enumerate() {
                        // 连续的块接着上一块排版后的位置往下走，与整篇流式排版逐像素一致；
                        // 只有「视口外的活动块」那一处会跳，跳回高度表里它自己的顶边。
                        if k == 0 || idx != order[k - 1] + 1 {
                            y = anchors[k];
                        }
                        let band = egui::Rect::from_min_max(
                            egui::pos2(col_x, y),
                            egui::pos2(col_x + col_w, y + ests[k].max(1.0)),
                        );
                        // 「折叠正文」总览态或全局过渡中：非标题块按当前开合度推进。
                        // 完全折叠（p≈0）直接跳过绘制与命中；动画途中裁剪到当前高度并渐显。
                        if fold_non_h_overrides && !body_fold::is_heading(&blocks[idx]) {
                            let p = state.body_fold.progress(idx, now);
                            if p <= 0.08 {
                                // 尾段不足 8% 的几像素直接收起，避免产生亚像素裁剪带。
                                state.layout.set_fold_override(idx, Some(0.0));
                                y += 0.0;
                                continue;
                            }
                            if p < 0.999 {
                                let full_h = state.layout.natural_height(idx).max(12.0);
                                let h = (full_h * p).max(4.0);
                                state.layout.set_fold_override(idx, Some(h));
                                let lift = -8.0 * (1.0 - p);
                                let inner_band = egui::Rect::from_min_max(
                                    egui::pos2(band.left(), band.top() + lift),
                                    egui::pos2(band.right(), band.top() + lift + full_h),
                                );
                                let clip_rect = egui::Rect::from_min_max(
                                    egui::pos2(col_x - 6.0, band.top()),
                                    egui::pos2(col_x + col_w + 6.0, band.top() + h),
                                );
                                ui.scope_builder(
                                    egui::UiBuilder::new().max_rect(inner_band),
                                    |ui| {
                                        ui.spacing_mut().item_spacing = base_item_spacing;
                                        ui.set_clip_rect(clip_rect.intersect(ui.clip_rect()));
                                        ui.set_opacity(p.clamp(0.0, 1.0));
                                        let mut env = RenderEnv {
                                            theme,
                                            ctx,
                                            images,
                                            base_dir,
                                            outline,
                                            actions,
                                            max_width: page_w,
                                            cross_sel: None,
                                            folded: &state.folded,
                                            group_tab: state.group_tab(idx),
                                            code_wrap: state.code_wrap,
                                            quote_first: true,
                                            quote_last: true,
                                        };
                                        render::render_block(
                                            ui,
                                            idx,
                                            &blocks[idx],
                                            &mut env,
                                            focus_mode,
                                        );
                                    },
                                );
                                y += h;
                                continue;
                            }
                        }
                        // 子 Ui 的裁剪矩形继承父级（视口），所以估算矩形比内容矮
                        // 也不会把这一块裁掉，只是下一帧会用实测值修正。
                        let adv = ui
                            .scope_builder(egui::UiBuilder::new().max_rect(band), |ui| {
                            ui.spacing_mut().item_spacing = base_item_spacing;
                            let block = &blocks[idx];
                        // 引用组：同级连续 `>` 行合成一块（参考网页一个 blockquote），
                        // 首行加上内边距、末行加下内边距，中间行不加；
                        // 组内行距 4px 对齐参考页 `blockquote p{margin:4px 0}`。
                        // 引用组包含纯引用行、引用里的代码块/代码组与列表项：
                        // 它们都算引用块，共用同一条竖线与圆角背景。
                        let quote_here = quote_level_of(block);
                        let quote_prev_same = quote_here.is_some()
                            && idx > 0
                            && blocks
                                .get(idx - 1)
                                .and_then(quote_level_of)
                                == quote_here;
                        let quote_next_same = quote_here.is_some()
                            && blocks
                                .get(idx + 1)
                                .and_then(quote_level_of)
                                == quote_here;
                        let quote_first = quote_here.is_some() && !quote_prev_same;
                        let quote_last = quote_here.is_some() && !quote_next_same;
                        // 连续引用行之间只留最小间距，左侧竖线才能连成一条。
                        // 引用里的代码块同样算作引用行，竖线保持连续。
                        let quote_run = (quote_here.is_some() && quote_next_same)
                            || (quote_level_of(block).is_some()
                                && blocks
                                    .get(idx + 1)
                                    .is_some_and(|b| quote_level_of(b).is_some()));
                        let is_active = idx == active;
                        // 动态数据块（活表）始终保持交互渲染态，即使刚插入成为活动块，
                        // 也直接展示可编辑的活表而不是把表格+元数据源码摊开。
                        let live_table_block = matches!(
                            block,
                            Block::LiveTable { .. }
                                | Block::Diagram {
                                    kind: crate::ast::DiagramKind::LiveTable,
                                    ..
                                }
                        );
                        // 活动块始终保持编辑态（TextEdit），哪怕正在跨块拖选：
                        // 一旦切回渲染态，块高/间距会变化，下方内容整体位移，
                        // 指针会突然落到块间空档里，选区就此断掉（用户反馈的
                        // 「从标题拖到段落，有时候只选中一部分」）。
                        // 活动块自己的选区高亮由下面统一补画（selection_shapes）。
                        let editing = is_active
                            && !state.read_only
                            && !fold_titles_only
                            && !live_table_block
                            && !state.folded.contains(&idx)
                            && !matches!(block, Block::FrontMatter { .. })
                            // 数学 / 化学公式不可直接改源码：点击只选中块并显示
                            // 右上角快捷操作，编辑走「编辑」按钮打开的公式工作室。
                            && !matches!(block, Block::Math { .. })
                            // 分割线是原子块：点击/双击只选中并高亮，不摊开 `---`
                            // 源码；选中后按退格直接删除整块。
                            && !matches!(block, Block::Rule { .. });

                        // 代码块/图表/表格/图片等不经过 text_response，没有自己的文字
                        // 选区高亮。它们多半画在不透明面板里（panel_frame 自带底色），
                        // 垫在下面的蓝底会被面板底色盖住，所以改为在块内容之上叠加
                        // 一层半透明选区色——文字依然清晰，又能看出这块被选中了。
                        // 活动块也照常叠加，拖选扫过它时同样有反馈。
                        // 代码块（展开态）除外：它有逐行的精确高亮（render::code_panel），
                        // 整块叠色会变成「选一行亮一块」。折叠态没有文字可画，仍用整块底色。
                        // 渲染态代码组和代码块共用同一套逐行选区高亮
                        // （render::code_panel），展开态不能再叠一层整块圆角底色——
                        // 否则整组连左内边距 / 行号栏一起被涂蓝。活动代码组自己的
                        // 拖选走 TextEdit 原生选区，跨块选区经过它时仍保留整块底色。
                        let code_line_sel = matches!(block, Block::Code { .. })
                            || (matches!(block, Block::CodeGroup { .. }) && !editing);
                        let sel_overlay = (!text_selection_block(block)
                            && !(code_line_sel && !state.folded.contains(&idx))
                            && atomic_block_selected(state.cross_sel, idx))
                        .then(|| render::selection_overlay(theme));

                        // 活动块（TextEdit）的跨块选区底色：先占绘制槽，排版完成后
                        // 回填，保证底色垫在文字下层（选区色是不透明的）。
                        let active_sel_slot =
                            editing.then(|| ui.painter().add(egui::Shape::Noop));

                        // 「折叠正文」标题卡片：底色在文字之前铺，圆角 9、主题强调色浅底 + 细描边。
                        let fold_h_card: Option<(egui::Rect, bool)> =
                            if fold_titles_only && body_fold::is_heading(block) {
                                let card = body_fold::fold_card_rect(band);
                                let open_view = state.body_fold.is_section_open_view(idx);
                                let hovered = card.intersects(ui.clip_rect())
                                    && ctx
                                        .input(|i| i.pointer.hover_pos())
                                        .is_some_and(|pt| card.contains(pt));
                                body_fold::paint_fold_card_bg(
                                    ui.painter(),
                                    card,
                                    theme,
                                    open_view,
                                    hovered,
                                );
                                Some((card, open_view))
                            } else {
                                None
                            };

                        // 本块这一帧是否已经按「精确位置」上报过拖选（代码块代码区、
                        // 表格单元格）。报了就不再走下面的「整块」端点兜底，
                        // 否则精确端点会被块尾覆盖，表现成「一拖就选中整块」。
                        let action_start = actions.len();
                        let resp = if editing && matches!(block, Block::Table { .. }) {
                            let out = table_editor::show_active_table(
                                ui, ctx, theme, state, idx, block, page_w, actions,
                            );
                            if let Some(src) = out.table_edit_src {
                                table_edit_src = Some(src);
                            }
                            if out.changed {
                                changed = true;
                            }
                            out.response
                        } else if editing {
                            let full_blank_for_active = full_blank_at(idx);
                            let out = active_text::show_active_text(active_text::ActiveTextArgs {
                                ui,
                                ctx,
                                theme,
                                actions,
                                images,
                                base_dir,
                                state,
                                block,
                                edit_kind: &edit_kind,
                                active_buf: &mut active_buf,
                                block_count: doc.blocks.len(),
                                full_blank: full_blank_for_active,
                                idx,
                                tab_key,
                                page_w,
                                gutter_w,
                                pad,
                                body_w,
                                clip,
                                active_multiline,
                                drag_in_progress,
                                active_sel_slot,
                                changed,
                                cursor_idx,
                                selection,
                                new_active,
                                lang_change: lang_change.clone(),
                                group_tab_switch,
                                group_lang_change: group_lang_change.clone(),
                                group_add_tab,
                                group_remove_tab,
                                list_tab,
                                quote_first,
                                quote_last,
                            });
                            changed = out.changed;
                            cursor_idx = out.cursor_idx;
                            selection = out.selection;
                            new_active = out.new_active;
                            lang_change = out.lang_change;
                            group_tab_switch = out.group_tab_switch;
                            group_lang_change = out.group_lang_change;
                            group_add_tab = out.group_add_tab;
                            group_remove_tab = out.group_remove_tab;
                            list_tab = out.list_tab;
                            out.response
                        } else if matches!(block, Block::Blank { .. }) && full_blank_at(idx) {
                            // 非活动的回车空段落：占完整段落高度，保持与作为活动块时一致。
                            let (_, resp) = ui.allocate_exact_size(
                                egui::vec2(ui.available_width(), theme.blank_edit_height()),
                                egui::Sense::click(),
                            );
                            resp
                        } else {
                            let mut env = RenderEnv {
                                theme,
                                ctx,
                                images,
                                base_dir,
                                outline,
                                actions,
                                max_width: page_w,
                                cross_sel: state.cross_sel,
                                folded: &state.folded,
                                group_tab: state.group_tab(idx),
                                code_wrap: state.code_wrap,
                                quote_first,
                                quote_last,
                            };
                            render::render_block(ui, idx, block, &mut env, focus_mode)
                        };
                        // 非文本块的选区叠加层：必须画在块内容之后（面板底色会盖住
                        // 画在前面的形状），半透明所以不影响阅读。
                        if let Some(color) = sel_overlay {
                            if resp.rect.is_positive() {
                                ui.painter().rect_filled(resp.rect.expand(1.0), 3.0, color);
                            }
                        }
                        // 非文本块也参与跨块拖选：指针拖到它上面时把选区端点延伸进来。
                        // 这类块没有可映射的字符位置，按「整块」计——向下拖取块尾、
                        // 向上拖取块首，保证选区能跨过代码块/图表/图片继续延伸。
                        // 本块自己已经上报过精确端点时（代码块里拖代码、表格里拖单元格）跳过。
                        let drag_reported = actions[action_start..].iter().any(|a| {
                            matches!(a,
                                Action::CrossDrag(i, _, _) | Action::TableDrag(i, Some(_)) if *i == idx
                            )
                        });
                        // 拖表格列分隔线时不要让跨块拖选接管。
                        let table_resize_busy = matches!(block, Block::Table { .. })
                            && render::table_col_resize_busy(ctx, idx);
                        if !table_resize_busy
                            && !text_selection_block(block)
                            && !drag_reported
                            && resp.rect.is_positive()
                            // 展开的代码块且锚点就在本块的字符上：指针暂时飘到功能栏
                            // 或面板里没有文字的位置时，宁可让端点停在最后一次落点，
                            // 也不能改取「块首/块尾」——那正是「选一行变成选中整块」。
                            // 真正拖出本块矩形时由后面的按行兜底继续跨块延伸。
                            && !(line_selectable_block(block)
                                && !state.folded.contains(&idx)
                                && state.cross_sel.is_some_and(|(a, ..)| a == idx))
                        {
                            let over = drag_pos.is_some_and(|p| resp.rect.contains(p));
                            let down = ctx.input(|i| i.pointer.primary_down());
                            let dragging = ctx.input(|i| i.pointer.is_decidedly_dragging());
                            let len = block.plain().chars().count();
                            if over && down && press_in_editor {
                                // 已有选区：把端点延伸进本块（向下取块尾、向上取块首）。
                                if let Some((a, _, _, _)) = state.cross_sel {
                                    actions.push(Action::CrossDrag(
                                        idx,
                                        if idx >= a { len } else { 0 },
                                        false,
                                    ));
                                } else if let Some(hit) = state.press_hit {
                                    // 从活动块（TextEdit）里拖出来：以按下点为锚点，
                                    // 终点按本块在锚点下方/上方取块首/块尾。
                                    // 按下点就在本块内时不处理，避免抢走 TextEdit
                                    // 自己的拖选（代码块里选一段代码）。
                                    if hit.block != idx {
                                        actions.push(Action::ShiftClick(
                                            idx,
                                            if idx >= hit.block { len } else { 0 },
                                        ));
                                    }
                                } else if !editing && in_viewport && dragging {
                                    // 在渲染态非文本块上起拖：整块作为锚点。
                                    // 必须核对「按下点」在本块内，而不是当前指针：
                                    // 从块间留白起拖时，指针第一段路往往正好扫过空行块，
                                    // 用当前指针会把锚点抢到空行上，漏掉上方文字块。
                                    let over_press = ctx
                                        .input(|i| i.pointer.press_origin())
                                        .is_some_and(|p| resp.rect.contains(p));
                                    if over_press {
                                        actions.push(Action::CrossDrag(idx, 0, true));
                                    }
                                }
                            }
                        }
                        // 行号：画在编辑区最左侧固定 70px 行号栏内，右缘固定缩进，
                        // 不随窗口宽度（版心居中）或模式移动。
                        if show_line_numbers {
                            let num_x = viewport_left + gutter_w - gutter_pad;
                            if num_x - theme.body > ui.clip_rect().left() {
                                ui.painter().text(
                                    egui::Pos2::new(num_x, resp.rect.top() + theme.body * 0.5),
                                    egui::Align2::RIGHT_CENTER,
                                    &line_nos[k].to_string(),
                                    egui::FontId::proportional(theme.body),
                                    theme.dim.gamma_multiply(0.75),
                                );
                            }
                        }
                        if resp.rect.is_positive() {
                            let rect_for_list = fold_h_card.map(|(c, _)| c).unwrap_or(resp.rect);
                            block_rects.push((idx, rect_for_list));
                            if let Some(level) = quote_here {
                                let left = col_x + crate::render::quote_indent(level);
                                let rect = egui::Rect::from_min_max(
                                    egui::pos2(left, resp.rect.top()),
                                    egui::pos2(col_x + col_w, resp.rect.bottom()),
                                );
                                if quote_prev_same
                                    && let Some((lvl, prev)) = quote_groups.last_mut()
                                    && *lvl == level
                                {
                                    prev.max.y = prev.max.y.max(rect.max.y);
                                } else {
                                    quote_groups.push((level, rect));
                                }
                            }
                        }
                        if let Some((card, open_view)) = fold_h_card {
                            let ptr = ctx.input(|i| i.pointer.hover_pos());
                            let hovered = card.intersects(ui.clip_rect())
                                && ui.clip_rect().contains(ptr.unwrap_or(egui::Pos2::ZERO))
                                && ptr.is_some_and(|pt| card.contains(pt));
                            body_fold::paint_fold_card_chevron(
                                ui.painter(),
                                card,
                                theme,
                                if open_view { 1.0 } else { 0.0 },
                                hovered,
                            );
                            if hovered {
                                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                            }
                        }
                        let table_resize_busy = matches!(block, Block::Table { .. })
                            && render::table_col_resize_busy(ctx, idx);
                        let now = ctx.input(|i| i.time);
                        let mask_click = ctx
                            .input(|i| i.pointer.interact_pos())
                            .is_some_and(|p| {
                                crate::render::mask_view::click_consumed_at(ctx, p, now)
                            });
                        // 纯 Markdown 分隔空行只是排版留白：单击不激活它（否则会在
                        // 标题上方冒出贴边光标，打字时才重排）；双击由空白点击逻辑点亮。
                        let separator_blank = matches!(block, Block::Blank { .. })
                            && !full_blank_at(idx)
                            && blocks.len() > 1
                            && idx + 1 < blocks.len();
                        if resp.clicked()
                            && !mask_click
                            && fold_h_card.is_none()
                            && !live_table_block
                            && !table_resize_busy
                            && !separator_blank
                        {
                            new_active = Some(idx);
                            state.clicked = true;
                            state.editor_clicked = true;
                            // 点击进入编辑：清除跨块选区（拖选才产生它）
                            if state.cross_sel.is_some() {
                                state.cross_sel = None;
                            }
                        }
                        if is_active {
                            active_rect = Some(resp.rect);
                            if !editing {
                                state.sel = None;
                            }
                        }
                            let next_starts_quote = blocks
                                .get(idx + 1)
                                .and_then(quote_level_of)
                                .is_some_and(|level| Some(level) != quote_here);
                            // 回车新生成、正在编辑的空段落（最新空行标记所在块）按完整段落
                            // 参与块间距计算：它前后按参考页段落外边距留白，不再当作 9px
                            // 分隔空行被扣除，否则光标/当前行高亮会紧贴在上一段下方。
                            let cur_full_blank = full_blank_at(idx);
                            // 块间距是全局属性：以段落默认 12px 为基准，用户调大/调小
                            // 时段落及其他块的间距同步伸缩；标题间距由各标题自己的
                            // 「段前距 / 段后距」控制，不随这个全局值偏移。
                            let block_delta = theme.paragraph.spacing.max(0.0) - 12.0;
                            let shift_gap = |v: f32| (v + block_delta).max(0.0);
                            let gap: f32 = if quote_run {
                                // 同一引用组内的多行：对齐参考页 blockquote p 的 4px 段距。
                                shift_gap(4.0)
                            } else if quote_here.is_some() || next_starts_quote {
                                // 引用组与外部块之间保留 16px 外边距（参考页 margin:16px 0）。
                                shift_gap(16.0)
                            } else if matches!(block, Block::Blank { .. }) && !cur_full_blank {
                                // 普通分隔空行：紧凑 9px 占位，块后只留 1px。
                                1.0
                            } else {
                                // 其余块按参考页 CSS 外边距折叠：相邻块间距 = max(上块下边距, 下块上边距)。
                                // 中间的分隔空行不产生外边距，其 9px 高度 + 1px 块后距从目标间距里扣除，
                                // 这样 段落-空行-段落 的净距离恒等于参考页的段落间距（11px）。
                                let para_gap = theme.paragraph.spacing.max(0.0);
                                let para_margins = (para_gap, para_gap);
                                let cur_margins = if cur_full_blank {
                                    para_margins
                                } else {
                                    block_vertical_margins(block, theme)
                                };
                                // 向后跳过普通分隔空行，找到下一个真正参与外边距折叠的块。
                                let mut blank_run = 0usize;
                                let mut next_idx = idx + 1;
                                while next_idx < n
                                    && !full_blank_at(next_idx)
                                    && matches!(blocks.get(next_idx), Some(Block::Blank { .. }))
                                {
                                    blank_run += 1;
                                    next_idx += 1;
                                }
                                let next_block = blocks.get(next_idx);
                                if let Some(next) = next_block {
                                    let next_margins = if full_blank_at(next_idx) {
                                        para_margins
                                    } else {
                                        block_vertical_margins(next, theme)
                                    };

                                    // 标题与普通段落相邻时由标题自己的下 / 上外边距决定间距：
                                    // 之前与段落的 11px 外边距取 max，等于给标题间距垫了一层
                                    // 下限，H1 和五、六级标题的下方留白都压不下来。
                                    let cur_heading = matches!(block, Block::Heading { .. });
                                    let next_heading = matches!(next, Block::Heading { .. });
                                    let target = if cur_heading && !next_heading {
                                        cur_margins.1
                                    } else if next_heading && !cur_heading {
                                        next_margins.0
                                    } else {
                                        cur_margins.1.max(next_margins.0)
                                    };
                                    if blank_run > 0 {
                                        let blank_contrib = blank_run as f32
                                            * (render::BLANK_ROW_HEIGHT + 1.0);
                                        (target - blank_contrib).max(0.0)
                                    } else {
                                        target
                                    }
                                } else if blank_run > 0 {
                                    // 文末空行/续写位置：保持空行顶=当前块下边距，
                                    // 落字变段落时块顶不动、光标不跳。
                                    cur_margins.1
                                } else {
                                    cur_margins.1
                                }
                            };
                            // 最后一块保留可点击的呼吸空间：滚到最底时正文不贴视口
                            // 下沿，点击下方补空行时新空行就落在视口内，无需再滚视口
                            // 把上方内容整体顶上去（尾距计入排版表，滚动条与标记的
                            // 几何仍然自洽）。
                            let gap = if idx + 1 == n {
                                gap.max(BOTTOM_BREATHING_SPACE)
                            } else {
                                gap
                            };
                            // 子 Ui 的第一个控件会先补一遍 item_spacing.y，所以块顶相对
                            // band 顶多出这段偏移；从块后间距里扣掉它，视觉块距才严格等于 gap。
                            ui.add_space(gap - base_item_spacing.y);
                            // 本块这一帧实际推进了多少（含块后间距），回写排版表；
                            // 下一帧的可见区间与滚动条长度都靠它。
                            ui.cursor().min.y - band.min.y
                        })
                        .inner;
                        measured.push((idx, adv));
                        y += adv;
                    }
                    // 实测高度统一回写：放在循环之外，避免和循环体内对 state 的借用打架。
                    // 行数顺带算准（只算可见块），行号表因此无需整篇重扫。
                    for (idx, adv) in measured {
                        let lines = blocks
                            .get(idx)
                            .map(|b| b.source().split('\n').count() as u32)
                            .unwrap_or(1);
                        state.layout.measure(idx, adv, lines);
                    }
                    // 空白编辑区的空行小圆点标记：贴在「最新空行」左侧，不跟随光标。
                    // 即使鼠标点了上一行让 active 移走，标记仍停留在最新空行上。
                    // 标记只在「最新空行 == 文档最后一块」时绘制：空白页/空白文章里
                    // 它自然停在末尾（占行参考）；已有内容的文章即使状态里残留了旧
                    // 下标，也绝不把圆点画到文章中间。末尾新回车出的空行照常显示。
                    if !state.blank_marker_hidden
                        && let Some(m) = state.blank_marker
                        && m + 1 == blocks.len()
                        && blocks.get(m).is_some_and(|b| {
                            matches!(b, Block::Blank { .. } | Block::Paragraph { .. })
                                && b.plain().trim().is_empty()
                        })
                        && let Some(&(_, rect)) =
                            block_rects.iter().find(|(i, _)| *i == m)
                    {
                        let view_clip = ui.clip_rect();
                        let body_left = view_clip.left() + gutter_w + pad;
                        // 圆点圆心保持不动（content_left - 16.6）：左侧与六点复制引用柄
                        // 视觉盒（右缘约 -25.5）留出约 3.4px 光晕间隔，右侧靠近悬停竖线。
                        let cx = (body_left - 16.6).max(view_clip.left() + 5.0);
                        // 文档末尾的空行在编辑态会把光标与当前行高亮提前放到
                        // 「落字后的整行」垂直中心（见 active_text.rs 的
                        // blank_trailing / forced_caret_center），而块自身的
                        // 紧凑高度仍是 9px；圆点必须跟着光标中心走，否则会贴在
                        // 高亮带的左上角。中间空行与未激活空行仍按块矩形居中。
                        let trailing_blank = m + 1 == blocks.len()
                            && matches!(blocks.get(m), Some(Block::Blank { .. }));
                        let cy = if trailing_blank && m == active {
                            rect.top() + theme.blank_edit_height() * 0.5
                        } else {
                            rect.center().y
                        };
                        let center = egui::Pos2::new(cx, cy);
                        // 用应用主题的紫色主色（#6366f1 系），不要用默认 VS Code 蓝色 accent。
                        let a = render::table_palette(theme).primary;
                        ui.painter().circle_filled(
                            center,
                            5.5,
                            egui::Color32::from_rgba_unmultiplied(
                                a.r(), a.g(), a.b(), 36,
                            ),
                        );
                        ui.painter().circle_filled(center, 2.6, a);
                    }
                    // 新建标签页/空白文档的首行占位提示：只在「整篇只有一个空块、
                    // 光标仍在该块且尚未输入任何字符」时显示。active_buf 在本帧
                    // TextEdit 处理输入后会被原地改写，所以用户敲下第一个字符的
                    // 同一帧这里就判定为空、立即隐藏，不会拖到下一帧。
                    let show_start_hint = !state.read_only
                        && !enter
                        && blocks.len() == 1
                        && active == 0
                        && active_buf.is_empty()
                        && blocks.first().is_some_and(|b| {
                            matches!(b, Block::Blank { .. } | Block::Paragraph { .. })
                                && b.plain().trim().is_empty()
                        });
                    if show_start_hint
                        && let Some(&(_, rect)) = block_rects.iter().find(|(i, _)| *i == 0)
                    {
                        // 水平布局里 `add_space(pad + gutter_w)` 之后还会补一次
                        // item_spacing，块正文实际从 col_x 起笔；占位提示直接用
                        // 同一个正文左缘，才能与输入文字严格左对齐。
                        let body_left = col_x;
                        // 空块在编辑态会把光标放到「落字后的整行」垂直中心，
                        // 占位文字必须跟光标同一中线，否则会贴在输入区上沿。
                        let trailing_blank =
                            matches!(blocks.first(), Some(Block::Blank { .. }));
                        let cy = if trailing_blank {
                            rect.top() + theme.blank_edit_height() * 0.5
                        } else {
                            rect.center().y
                        };
                        let galley = ui.painter().layout_no_wrap(
                            "开始输入...".to_owned(),
                            egui::FontId::proportional(theme.body),
                            theme.dim,
                        );
                        let pos = egui::Pos2::new(body_left, cy - galley.size().y * 0.5);
                        ui.painter().set(
                            placeholder_slot,
                            egui::Shape::galley(pos, galley, theme.dim),
                        );
                    }
                    // 引用组外观：四角圆角背景 + 沿左侧圆角收口的竖线，一次写入循环前
                    // 预留的绘制槽，天然垫在所有引用文字与代码下面；连续行共用同一矩形，无接缝。
                    let bar_w = theme.quote_bar_width.max(0.0);
                    let mut quote_shapes: Vec<egui::Shape> = Vec::new();
                    for (_, rect) in &quote_groups {
                        quote_shapes.extend(markd_ui_shared::quote_surface_shapes(
                            *rect,
                            theme.quote_radius,
                            theme.quote_bg,
                            theme.quote_bar,
                            bar_w,
                        ));
                    }
                    ui.painter().set(quote_bg_slot, egui::Shape::Vec(quote_shapes));
                });
            });
            // 只在「本帧真的在输入」时跟随滚动。若每帧都检查，用户用滚轮滚开
            // 会被立刻拉回活动块，表现就是滚轮失效、来回跳。
            if !state.read_only && changed {
                if let Some(r) = active_rect {
                    if !ui.clip_rect().contains_rect(r) {
                        ui.scroll_to_rect(r, None);
                    }
                }
            }
            // 打字机模式只在光标移动时居中。以前每帧都强制 scroll_to_rect，
            // 会把用户用滚轮翻到的位置立刻拉回去，表现就是「滚轮滚不动」。
            if typewriter && !state.read_only && cursor_idx != state.last_cursor {
                if let Some(r) = active_rect {
                    ui.scroll_to_rect(r, Some(egui::Align::Center));
                }
            }
            // 大纲 / TOC / 新建块等显式跳转请求。必须 take()：
            // 之前只写不读，所以点大纲标题完全不会滚动。
            if state.scroll_req.take().is_some() {
                if let Some(r) = active_rect {
                    // 换行/新建块只做「最小滚动」：上面的文字保持不动，只有超出视口才滚。
                    // AI 流式写入跟随（scroll_follow）把刚写下的盒子放在视口中央，滚动条同步跟随。
                    let align = if state.scroll_follow {
                        Some(egui::Align::Center)
                    } else if state.scroll_top {
                        Some(egui::Align::TOP)
                    } else {
                        None
                    };
                    ui.scroll_to_rect(r, align);
                }
                state.scroll_top = false;
                state.scroll_follow = false;
            }

            #[cfg(any(test, feature = "test-support"))]
            {
                // 测试基准：本帧各块真实矩形（含表格面板、代码块功能栏这类
                // 比文字大了一圈的块），供「拖拽网格」用例判定归属块。
                state.last_block_rects = block_rects
                    .iter()
                    .map(|(i, r)| (*i, (r.left(), r.top(), r.right(), r.bottom())))
                    .collect();
            }
            // AI 流式写入完成后的新写入区域高亮：主题色半透明叠一层，几秒内淡出。
            if let Some(hl) = state.ai_write_highlight.clone() {
                let elapsed = hl.started.elapsed().as_secs_f32();
                if elapsed >= hl.duration {
                    state.ai_write_highlight = None;
                } else {
                    let p = (elapsed / hl.duration.max(0.01)).clamp(0.0, 1.0);
                    let alpha = ((1.0 - p) * 0.22 * 255.0) as u8;
                    let color = egui::Color32::from_rgba_unmultiplied(
                        theme.accent.r(),
                        theme.accent.g(),
                        theme.accent.b(),
                        alpha,
                    );
                    for (idx, rect) in &block_rects {
                        if hl.blocks.contains(idx) {
                            ui.painter().rect_filled(
                                rect.expand2(egui::vec2(4.0, 2.0)),
                                4.0,
                                color,
                            );
                        }
                    }
                    ctx.request_repaint_after(std::time::Duration::from_millis(50));
                }
            }
            selection_frame::handle_selection_frame(
                ui,
                ctx,
                doc,
                state,
                actions,
                &block_rects,
                active,
            );
        });

    // 记下本帧的实际滚动偏移：排版表只有内容坐标，视口位置只有这里知道。
    state.scroll_offset = scroll_out.state.offset().y;
    let prev_content_h = state.scroll_content_h;
    state.scroll_content_h = scroll_out.content_size.y;
    state.scroll_viewport_h = scroll_out.inner_rect.height();
    // 滚动途中才排到文末块时实际高度可能比请求跳转那一帧的估算值大一点：
    // 如果当前动画正是「前往结尾」，把终点跟到新的最大偏移，别停在差几像素处。
    if let Some(anim) = state.scroll_anim.as_mut() {
        let prev_max = (prev_content_h - state.scroll_viewport_h).max(0.0);
        let new_max = (state.scroll_content_h - state.scroll_viewport_h).max(0.0);
        // 文末块刚被排版时高度表会多出块后间距/内边距（引用、列表等实测值），
        // 期望终点原本落在旧最大值附近，给 32px 容差跟着新最大值走，避免差一截停住。
        if anim.to > 0.0 && (anim.to - prev_max).abs() <= 32.0 && new_max > anim.to + 0.5 {
            anim.to = new_max;
        }
    }
    // 用户拖滚动条 / 内容不足一屏把目标夹掉时，实际偏移会和动画期望对不上：停止动画。
    state.settle_scroll_anim(anim_y);
    note_scrollbar_offset(state, scroll_out.state.offset(), now);
    let scrollbar_alpha = scrollbar_opacity(state, now, ctx);
    let vbar = scroll_out.content_size.y > scroll_out.inner_rect.height() + 0.5;
    if state.show_minimap {
        minimap::show_hybrid(
            ui,
            state,
            doc,
            theme,
            tab_key,
            scroll_out.inner_rect,
            scroll_out.content_size.y,
            scroll_out.inner_rect.height(),
            scroll_out.state.offset().y,
        );
    }

    // ---------------- 悬浮滚动条上的滑块与光标位置标记 ----------------
    // 位置取自排版表，不取本帧画出来的块矩形：锚点本来就是表算的，两者一致，
    // 而活动块被滚出视口时表是唯一还说得清它在哪儿的东西（它仍为键盘而排版）。
    // 内容不超出一屏、或滚动条已淡出时不画；隐藏时它不占宽度也不拦截点击。
    if active < doc.blocks.len() && vbar && scrollbar_alpha > 0.0 {
        let caret_y = state.layout.top(active) + state.layout.height_of(active) * 0.5;
        paint_scrollbar_marks(
            ui,
            theme,
            scroll_out.inner_rect,
            scroll_out.content_size.y,
            scroll_out.state.offset().y,
            caret_y,
            scrollbar_alpha,
            SCROLLBAR_CARD_PAD,
        );
    }

    // 块（Block）模型：悬浮手柄 / 拖动排序 / 单击复制块引用。它在空白点击之前
    // 处理，这样按住手柄不会同时被当成「点空白」把光标甩走。
    let active_edit = (ctx.memory(|m| m.focused()) == Some(editor_id)).then_some(active);
    let drag_outcome = block_drag::handle(
        ctx,
        doc,
        state,
        theme,
        &block_rects,
        scroll_out.inner_rect,
        content_left,
        content_right,
        now,
        ui.layer_id(),
        active_edit,
        actions,
    );
    if drag_outcome.changed {
        // 松手移动已经改了文档：跳过本帧余下的光标/按键逻辑与过时的块矩形，
        // 下一帧按新块序重排并画出落位闪动，避免拿旧下标写回文档。
        return EditorEvent::Changed;
    }

    let hit = blank_click::detect_blank_hit(
        ui,
        ctx,
        state,
        doc,
        &block_rects,
        &bg,
        vbar,
        scrollbar_alpha,
        scroll_out.inner_rect,
    );
    let pointer = hit.pointer;
    let primary_clicked = hit.primary_clicked;
    let blank_pos = hit.blank_pos;
    let blank_clicked = hit.blank_clicked;
    if !state.read_only
        && ctx.input(|i| i.pointer.secondary_clicked())
        && let Some(p) = hit.right_click_pos
    {
        state.context_menu = Some(p);
        state.context_menu_block = block_rects
            .iter()
            .rev()
            .find(|(_, rect)| rect.contains(p))
            .map(|(idx, _)| *idx);
    }

    // 状态栏光标行列：起始行沿用行号栏的块起始行口径，块内按活动缓冲里的换行与字符数推进。
    {
        let (extra_lines, col) = line_col_in_text(&active_buf, cursor_idx);
        state.cursor_line = state.layout.lines_before(active) as usize + 1 + extra_lines;
        state.cursor_col = col;
    }
    if !state.read_only {
        let prev_cursor = state.last_cursor;
        let prev_sel = state.sel;
        state.last_cursor = cursor_idx;
        state.sel = selection;
        // 工具条在编辑区之前绘制，光标/选区本帧变了就立刻排下一帧，
        // 否则格式激活态要等到下一次输入或光标闪烁才跟着变。
        if state.last_cursor != prev_cursor || state.sel != prev_sel {
            ctx.request_repaint();
        }
        if let Some((a, z)) = selection {
            state.last_sel = Some((active, a, z));
        }
    }
    // 给「选中文字快捷工具栏」提供锚点：跨块选区优先取选区起点块，
    // 单块选区取活动块；有指针在块内时横向对齐指针，长段落纵向贴近当前行。
    let sel_anchor_block = if let Some((ab, _, hb, _)) = state.cross_sel {
        Some(ab.min(hb))
    } else if state.sel.is_some_and(|(a, z)| a != z) {
        Some(active)
    } else {
        None
    }
    // 代码块（含代码组 / Front Matter）里选中的是纯代码，图片块选中的是图片：
    // 这两类都没有「文字行内格式」可套，不弹行内格式快捷工具栏。
    .filter(|&bi| {
        !matches!(
            doc.blocks.get(bi),
            Some(Block::Code { .. } | Block::CodeGroup { .. } | Block::FrontMatter { .. })
        ) && !doc.blocks.get(bi).is_some_and(|b| b.is_image_only())
    });
    match sel_anchor_block {
        None => {
            state.selbar_anchor = None;
            state.selbar_anchor_block = None;
            state.selbar_drag_start = None;
        }
        Some(bi) => {
            let block_changed = state.selbar_anchor_block != Some(bi);
            state.selbar_anchor_block = Some(bi);
            if let Some((_, rect)) = block_rects.iter().find(|(i, _)| *i == bi) {
                let ptr = ctx.input(|i| i.pointer.hover_pos());
                let down = ctx.input(|i| i.pointer.primary_down());
                if down {
                    if let Some(origin) = ctx.input(|i| i.pointer.press_origin()) {
                        state.selbar_drag_start.get_or_insert(origin);
                    }
                } else {
                    // 松手后立刻丢弃拖选起点：下一次拖选要重新取按下位置，
                    // 否则会拿上一次的旧起点算中点，工具栏落点跑偏。
                    state.selbar_drag_start = None;
                }
                // 只在按住拖选期间按指针更新锚点：指针在文字块附近时用
                // 「按下点到当前点」的中点定位，松手时工具栏正好悬在选区中段上方。
                // 松手后即使鼠标在文字上移动也保持锚点不变——否则用户只是移动鼠标，
                // 快捷栏就会跟着指针一路漂移。选区真的变了由 block_changed / None 兜底重算。
                let inside = down
                    .then_some(ptr)
                    .flatten()
                    .filter(|p| rect.expand2(egui::vec2(24.0, 8.0)).contains(*p));
                if let Some(p) = inside {
                    let x = state
                        .selbar_drag_start
                        .filter(|s| (s.x - p.x).abs() > 2.0)
                        .map(|s| (s.x + p.x) * 0.5)
                        .unwrap_or(p.x);
                    let top = if rect.height() > 64.0 {
                        p.y - 9.0
                    } else {
                        rect.top()
                    };
                    state.selbar_anchor = Some(egui::Rect::from_min_size(
                        egui::pos2(x, top),
                        egui::vec2(1.0, 18.0),
                    ));
                } else if block_changed || state.selbar_anchor.is_none() {
                    state.selbar_anchor = Some(egui::Rect::from_min_size(
                        egui::pos2(rect.center().x, rect.top()),
                        egui::vec2(1.0, 18.0),
                    ));
                }
            }
        }
    }
    if std::env::var("MARKD_TRACE_FOCUS").is_ok() {
        eprintln!(
            "[focus] req={:?} focused={:?} editing_block={} active={}",
            state.focus_req,
            ctx.memory(|m| m.focused()),
            !state.read_only,
            active
        );
    }
    state.focus_req = None;

    // 「折叠正文」标题卡片点击：直接用绘制卡片所用的同一矩形（已写入 block_rects）
    // 做一次权威几何命中，避免在标题 Label 上叠第二套 interact 控件时发生命中错配。
    if state.body_fold.titles_only
        && primary_clicked
        && let Some(p) = pointer.filter(|p| state.pointer_guard.is_none_or(|g| !g.contains(*p)))
        && let Some(&(h_idx, _)) = block_rects.iter().find(|(idx, r)| {
            *idx < doc.blocks.len() && body_fold::is_heading(&doc.blocks[*idx]) && r.contains(p)
        })
    {
        if state.body_fold.toggle_section(h_idx, &doc.blocks, now) {
            state.cross_sel = None;
            state.sel = None;
            ctx.request_repaint();
        }
    }

    blank_click::apply_blank_click(ctx, doc, state, &block_rects, &hit, tab_key);
    if !blank_clicked {
        trace_blank(
            &blank_pos,
            &format!(
                "miss: primary_clicked={primary_clicked} blocks={} bg_clicked={}",
                block_rects.len(),
                bg.clicked()
            ),
        );
    }

    post_keys::handle_post_keys(
        ctx,
        doc,
        state,
        post_keys::PostKeyInput {
            enter,
            backspace,
            up,
            down,
            tab,
            shift,
            active,
            active_multiline,
            active_buf,
            edit_kind,
            changed,
            buf_was_empty,
            buf_ended_nl,
            pre_buf,
            cursor_idx,
            typed_pair,
            table_edit_src,
            lang_change,
            group_tab_switch,
            group_lang_change,
            group_add_tab,
            group_remove_tab,
            list_tab,
            new_active,
            code_tab,
            editor_id,
        },
    )
}

/// 参考页 `.paper` 各块元素的上下外边距（px），用于块间距的 CSS 外边距折叠。
/// 段落取「设置 → 段落」的段落间距；标题、引用、列表、代码、表格、分割线等
/// 对齐参考页 CSS 的 margin 值。
fn block_vertical_margins(block: &Block, theme: &Theme) -> (f32, f32) {
    let para = theme.paragraph.spacing.max(0.0);
    // 用户调节「块间距」时，段落之外的块外边距以默认 12px 为基准同步增减；
    // 标题间距由标题样式自己的段前距 / 段后距直接决定，不叠加全局偏移。
    let delta = para - 12.0;
    let shift = |m: (f32, f32)| ((m.0 + delta).max(0.0), (m.1 + delta).max(0.0));
    match block {
        Block::Heading { level, .. } => {
            let style = theme.heading_style(*level);
            (style.margin_before(), style.margin_after())
        }
        Block::Paragraph { .. } => (para, para),
        Block::Quote { .. } => shift((16.0, 16.0)),
        Block::List { .. } => shift((12.0, 12.0)),
        Block::Code { .. } | Block::CodeGroup { .. } => shift((16.0, 16.0)),
        Block::Table { .. } | Block::LiveTable { .. } => shift((18.0, 18.0)),
        Block::Rule { .. } => shift((26.0, 26.0)),
        Block::Diagram { .. } | Block::Math { .. } | Block::Div { .. } => shift((16.0, 16.0)),
        Block::FrontMatter { .. } => shift((16.0, 16.0)),
        Block::Footnote { .. } => (para, para),
        Block::Toc { .. } => shift((16.0, 16.0)),
        Block::Blank { .. } => (0.0, 0.0),
    }
}

/// 文本内字符下标 →（从块首起的换行数，列号 1 起），供状态栏光标行列计算。
pub(in crate::editor) fn line_col_in_text(buf: &str, cursor_chars: usize) -> (usize, usize) {
    let mut line = 0usize;
    let mut col = 1usize;
    for (i, ch) in buf.chars().enumerate() {
        if i >= cursor_chars {
            break;
        }
        if ch == '\n' {
            line += 1;
            col = 1;
        } else {
            col += 1;
        }
    }
    (line, col)
}
