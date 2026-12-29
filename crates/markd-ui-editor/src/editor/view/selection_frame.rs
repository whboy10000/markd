//! 跨块拖选的帧末聚合：按下锚点补齐（原子块 / 块间留白）、各类选区动作
//! （PressCell / CrossDrag / TableDrag / WordSel / BlockSel / ShiftClick）、
//! 拖选端点兜底与越界自动滚动。
//!
//! 只在渲染完各块后跑一次，直接读写 `EditorState.cross_sel` 等状态，并从
//! `actions` 中消费掉选区相关的动作，app 层不需要关心这些细节。

use super::super::*;

/// 选区锚点补正：按下点所在的那个字必须留在选区里。
///
/// 锚点始终由 `press_hit`（按下字符格）与当前终点 `(head_block, head_char)` 直接算出：
/// 往右拖锚取字符格左界，往左拖锚取字符格右界。旧实现只在选区「零长度」时补正一次，
/// 一旦首帧抖动让选区先有了长度就把错误锚点冻住，后续反向拖回或滑到行尾时空格/
/// 首字就会漏在选区外。有 `press_hit` 时每次重算，按下那个字任何时刻都在选区内。
fn correct_anchor(
    sel: (usize, usize, usize, usize),
    state: &EditorState,
    head_pos: (usize, usize),
    plain_len: impl Fn(usize) -> usize,
) -> usize {
    let (a, ac, ..) = sel;
    match state.press_hit {
        Some(h) if h.block == a => h.anchor_for(head_pos.0, head_pos.1, plain_len(a)),
        _ => ac,
    }
}

/// 把跨块选区两端对齐到完整字素簇（emoji + 变体选择符、ZWJ 序列等）。
///
/// 选区坐标按所见文本字符下标计，起点/终点落在多码点字素簇内部时：
/// 选区前进方向的终点向上取簇尾、锚点向下取簇首，反向选区对称处理。
/// 否则拖选或双击只覆盖半个 emoji，退格后会留下不可见的变体选择符，
/// 或残留表情本体删不掉。
fn normalize_cross_sel_graphemes(doc: &Document, state: &mut EditorState) {
    let Some((a, ac, b, bc)) = state.cross_sel else {
        return;
    };
    let (Some(ba), Some(bb)) = (doc.blocks.get(a), doc.blocks.get(b)) else {
        return;
    };
    let pa = ba.plain();
    let pb = bb.plain();
    let clamp = |text: &str, i: usize| i.min(text.chars().count());
    let ac = clamp(&pa, ac);
    let bc = clamp(&pb, bc);
    let anchor_before = (a, ac) <= (b, bc);
    let down = |text: &str, i: usize| render::grapheme_span_around(text, i).map_or(i, |(s, _)| s);
    let up = |text: &str, i: usize| render::grapheme_span_around(text, i).map_or(i, |(_, e)| e);
    let (na, nb) = if anchor_before {
        (down(&pa, ac), up(&pb, bc))
    } else {
        (up(&pa, ac), down(&pb, bc))
    };
    state.cross_sel = Some((a, na, b, nb));
}

pub(in crate::editor) fn handle_selection_frame(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    doc: &Document,
    state: &mut EditorState,
    actions: &mut Vec<Action>,
    block_rects: &[(usize, egui::Rect)],
    active: usize,
) {
    let pointer_down = ctx.input(|i| i.pointer.primary_down());
    let dragging = ctx.input(|i| i.pointer.is_decidedly_dragging());
    // 按下点落在浮层/弹窗的守卫矩形里（高亮/字体颜色弹窗、选区快捷栏、
    // 角落跳转按钮）时，底下的编辑区不能再把这次按下当成正文点击或拖选：
    // 渲染层仍会按几何上报 CrossDrag / PressCell，直接吞掉这些选区动作，
    // 否则弹窗一盖到正文上，点色块就会把原本的选区改成零长度/错位区间。
    let press_on_guard = ctx
        .input(|i| i.pointer.press_origin())
        .is_some_and(|p| state.pointer_guard.is_some_and(|g| g.contains(p)));
    if press_on_guard {
        actions.retain(|a| {
            !matches!(
                a,
                Action::PressCell(..)
                    | Action::CrossDrag(..)
                    | Action::TableDrag(..)
                    | Action::WordSel(..)
                    | Action::BlockSel(..)
                    | Action::ShiftClick(..)
            )
        });
        return;
    }
    // 按下点必须在编辑区里：按在工具条 / 菜单上时不能延伸正文选区。
    let press_in_editor = ctx.input(|i| i.pointer.press_origin()).is_some_and(|p| {
        ui.clip_rect().expand2(egui::vec2(48.0, 8.0)).contains(p)
            && state.pointer_guard.is_none_or(|g| !g.contains(p))
    });
    // 与块内拖选一致：指针甩出视口时钳到边缘，越界也能持续延伸选区。
    let clip = ui.clip_rect();
    let drag_pointer = ctx.input(|i| i.pointer.interact_pos()).map(|p| {
        if clip.contains(p) {
            p
        } else {
            egui::Pos2::new(p.x, p.y.clamp(clip.top() + 1.0, clip.bottom() - 1.0))
        }
    });
    // 拖表格列分隔线期间，整帧让位给列宽手柄：不能在表格上建立跨块选区，
    // 否则松手后表格仍会残留整块选区，且会抢走表格焦点。
    let table_resize_active =
        doc.blocks.iter().enumerate().any(|(i, b)| {
            matches!(b, Block::Table { .. }) && render::table_col_resize_busy(ctx, i)
        });
    if table_resize_active && pointer_down {
        state.press_hit = None;
        state.cross_sel = None;
        state.table_sel = None;
        state.table_drag_from = None;
        actions.retain(|a| {
            !matches!(
                a,
                Action::PressCell(..)
                    | Action::CrossDrag(..)
                    | Action::TableDrag(..)
                    | Action::ShiftClick(..)
                    | Action::WordSel(..)
                    | Action::BlockSel(..)
            )
        });
        return;
    }
    let over_active_edit = block_rects
        .iter()
        .any(|(i, r)| *i == active && drag_pointer.is_some_and(|p| r.contains(p)));
    let plain_len = |i: usize| -> usize {
        doc.blocks
            .get(i)
            .map(|b| b.plain().chars().count())
            .unwrap_or(0)
    };
    // 两张矩形表只在真正拖拽的这一帧才构造：静置、滚动、敲字帧不分配
    // （1000 万字实测静置一帧约 1.8 ms，不能被每帧的向量化挤掉）。
    let drag_happening = pointer_down && dragging && press_in_editor;
    // 矩形表含空白行：指针停在空行上时，选区落到该空行（锚点仍由文字块/
    // 按下块决定，不会缩成零长度），与逐行选择的用户预期一致。
    // 注意不要把空白行从候选里剔掉——旧做法因此把端点停在上一个块，
    // 表现为「拖到一半只选中一部分」。
    let all_rects: Vec<(usize, egui::Rect)> = if drag_happening {
        block_rects.iter().copied().collect()
    } else {
        Vec::new()
    };
    // 指针压在哪个块上：先按矩形精确命中，再放宽到「同一行带内、左右各 24px」。
    // 表格单元、代码块功能栏、图片预览这些子控件自己不接拖拽事件，
    // 只能在这里按块归属兜住，否则按下它们时选区会退回上一次光标所在块。
    let owner_of = |p: egui::Pos2| -> Option<usize> {
        all_rects
            .iter()
            .find(|(_, r)| r.contains(p))
            .map(|(i, _)| *i)
            .or_else(|| {
                all_rects
                    .iter()
                    .filter(|(_, r)| p.y >= r.top() - 3.0 && p.y <= r.bottom() + 3.0)
                    .filter(|(_, r)| p.x >= r.left() - 24.0 && p.x <= r.right() + 24.0)
                    .min_by_key(|(_, r)| {
                        ((p.x - (r.left() + r.right()) * 0.5).abs() * 1000.0) as i32
                    })
                    .map(|(i, _)| *i)
            })
    };
    // 按下点落在「块内子控件不吃拖拽事件」的原子块（表格单元、代码块功能栏、图片预览）上时，
    // 渲染层这一帧不上报锚点；不先补锚，聚合里 ShiftClick 的「无选区」分支会拿上一次光标当锚点，
    // 表现为「从表格起拖，表格和它前面的内容整块漏掉」。
    // 展开的代码块不在其列：它自己按字符报锚点（渲染态走代码区、编辑态走
    // press_hit），这里再补一个「块首」锚点会把精确落点抹成 0。
    if drag_happening && state.cross_sel.is_none() {
        let press_atomic_owner = ctx
            .input(|i| i.pointer.press_origin())
            .and_then(owner_of)
            .filter(|o| {
                // 纯图片段落处于活动编辑态时，上方露出的 Markdown 源码就是
                // TextEdit：拖选源码必须交给 TextEdit 原生选区。若这里按
                // 「原子块」抢先建立 cross_sel，反向拖选锚点会落在块尾并得到
                // 零长度选区，退格只把选区清掉、源码一个字也删不掉。
                let active_image_source = *o == active
                    && doc
                        .blocks
                        .get(*o)
                        .is_some_and(crate::editor::selection::pure_image_block);
                // 代码组编辑态里拖选走 TextEdit 原生选区；若这里按原子块抢先
                // 建立 cross_sel，退格会按 plain() 拼接文本删改，整组围栏丢失。
                let active_code_group = *o == active
                    && doc
                        .blocks
                        .get(*o)
                        .is_some_and(|b| matches!(b, Block::CodeGroup { .. }))
                    && !state.folded.contains(o);
                !active_image_source
                    && !active_code_group
                    && doc.blocks.get(*o).is_some_and(|b| {
                        !matches!(b, Block::Blank { .. })
                            && !text_selection_block(b)
                            && (!line_selectable_block(b) || state.folded.contains(o))
                    })
            })
            // 按下点落在表格单元格里（编辑态）：这一帧起就在按单元格选，
            // 不能再补「块首」锚点，否则下一帧的互斥判定会把单元格选区清掉。
            .filter(|o| state.table_drag_from.is_none_or(|(b, ..)| b != *o));
        if let Some(o) = press_atomic_owner {
            state.cross_sel = Some((o, 0, o, 0));
            // 与 CrossDrag(start) 一致：开始跨块选区时放弃 TextEdit 焦点。
            if let Some(fid) = ctx.memory(|m| m.focused()) {
                ctx.memory_mut(|m| m.surrender_focus(fid));
            }
        }
    }
    // 按下点落在块间留白（更大段距 / 空行两侧的空白）时，各文本块的
    // 行带容差都够不着它，本帧不会上报 PressCell / CrossDrag。
    // 此时按锁定按下点就近选锚点：空白上方的文字块取块尾，下方取块首，
    // 与拖选终点兜底同一口径；否则从留白起拖永远建立不了选区。
    let has_press_report = actions.iter().any(|a| {
        matches!(
            a,
            Action::PressCell(..)
                | Action::CrossDrag(..)
                | Action::TableDrag(..)
                | Action::ShiftClick(..)
        )
    });
    if drag_happening
        && state.cross_sel.is_none()
        && state.press_hit.is_none()
        && !has_press_report
        && !over_active_edit
        && let Some(po) = ctx.input(|i| i.pointer.press_origin())
    {
        let anchor_at_press = if let Some((i, _)) = all_rects.iter().find(|(_, r)| r.contains(po)) {
            Some((*i, 0))
        } else if let Some((i, _)) = all_rects
            .iter()
            .filter(|(i, r)| {
                !matches!(doc.blocks.get(*i), Some(Block::Blank { .. }))
                    && po.y >= r.top()
                    && po.y <= r.bottom()
                    && po.x >= r.left() - 24.0
                    && po.x <= r.right() + 24.0
            })
            .min_by_key(|(_, r)| ((po.x - (r.left() + r.right()) * 0.5).abs() * 1000.0) as i32)
        {
            // 竖直方向确实落在该块行高内、只是横向偏出左右 24px
            // （例如贴着代码面板右缘外侧按下）：仍归属该块，锚点取块首。
            // 块间空隙不能靠按下容差抢锚点，仍走下方最近块逻辑。
            Some((*i, 0))
        } else {
            // 空行本身在留白里只占一条窄带，不能因为中点落进空行
            // 就把锚点缩到空行上；按视觉上的整段文字就近归属。
            let near = all_rects
                .iter()
                .filter(|(i, _)| !matches!(doc.blocks.get(*i), Some(Block::Blank { .. })));
            let above = near
                .clone()
                .filter(|(_, r)| r.bottom() <= po.y)
                .max_by(|a, b| a.1.bottom().total_cmp(&b.1.bottom()));
            let below = near
                .clone()
                .filter(|(_, r)| r.top() >= po.y)
                .min_by(|a, b| a.1.top().total_cmp(&b.1.top()));
            match (above, below) {
                (Some(a), Some(b)) => {
                    if po.y - a.1.bottom() <= b.1.top() - po.y {
                        Some((a.0, plain_len(a.0)))
                    } else {
                        Some((b.0, 0))
                    }
                }
                (Some(a), None) => Some((a.0, plain_len(a.0))),
                (None, Some(b)) => Some((b.0, 0)),
                (None, None) => None,
            }
        };
        if let Some((ai, ac)) = anchor_at_press {
            state.cross_sel = Some((ai, ac, ai, ac));
            if let Some(fid) = ctx.memory(|m| m.focused()) {
                ctx.memory_mut(|m| m.surrender_focus(fid));
            }
        }
    }

    // 跨块拖选聚合：渲染态块上报的 CrossDrag 在这里聚成全局选区，
    // 并从 actions 中移除（app 层无需关心）。拖选开始时放弃编辑态
    // 焦点，否则活动块的 TextEdit 会抢先消费键盘输入。
    // 双击选词 / 三击选整段 / Shift+点击扩选 也在此聚成 cross_sel。
    let press_origin_for_press_hit = ctx.input(|i| i.pointer.press_origin());
    let mut cross_drag_reported = false;
    let mut selection_touched = false;
    actions.retain(|a| match a {
        // 按下点落在哪个字符格：先记下，下面 CrossDrag 建选区时用它算锚点。
        Action::PressCell(i, cell, caret) => {
            // 相邻块行带边距重叠时可能同帧上报多个 PressCell：按锁定按下点到
            // 块矩形的距离保留真正所属的那一块，避免按下点被邻块抢写。
            let cell_len = plain_len(*i);
            let cell = (*cell).min(cell_len);
            let cell_end = doc
                .blocks
                .get(*i)
                .map(|b| render::grapheme_end_at(&b.plain(), cell).min(cell_len))
                .unwrap_or(cell)
                .max(cell);
            let candidate = PressHit {
                block: *i,
                cell,
                cell_end,
                caret: (*caret).min(cell_len),
            };
            let keep_candidate = match (state.press_hit, press_origin_for_press_hit) {
                (Some(prev), Some(po)) if prev.block != candidate.block => {
                    let dist = |bi: usize| {
                        all_rects
                            .iter()
                            .find(|(bi2, _)| *bi2 == bi)
                            .map(|(_, r)| {
                                let dx = (r.left() - po.x).max(po.x - r.right()).max(0.0);
                                let dy = (r.top() - po.y).max(po.y - r.bottom()).max(0.0);
                                dx * dx + dy * dy
                            })
                            .unwrap_or(f32::INFINITY)
                    };
                    dist(candidate.block) < dist(prev.block)
                }
                (None, _) => true,
                _ => true,
            };
            if keep_candidate {
                state.press_hit = Some(candidate);
            }
            false
        }
        Action::CrossDrag(i, c, start) => {
            cross_drag_reported = true;
            selection_touched = true;
            if *start {
                state.cross_sel = Some((*i, *c, *i, *c));
                if let Some(fid) = ctx.memory(|m| m.focused()) {
                    ctx.memory_mut(|m| m.surrender_focus(fid));
                }
            } else if let Some(sel @ (a, ..)) = state.cross_sel {
                // 起拖后锚点按方向补正一次：按下那帧只能记下最近的插入
                // 点，按在字符右半边时按下那个字会漏在选区外（见
                // `correct_anchor`）。有了长度之后锚点冻住，往回拖不能
                // 跟着收。
                let anchor = correct_anchor(sel, state, (*i, *c), plain_len);
                state.cross_sel = Some((a, anchor, *i, *c));
            }
            false
        }
        // 表格内拖选：Some = 只选中经过的单元格（跨块选区让位）；
        // None = 指针已拖出表格，清除单元格选区，整块端点由同帧的
        // CrossDrag / 越界兜底负责。
        Action::TableDrag(i, range) => {
            match range {
                Some((a, b)) => {
                    state.table_sel = Some((*i, *a, *b));
                    state.cross_sel = None;
                    if let Some(fid) = ctx.memory(|m| m.focused()) {
                        ctx.memory_mut(|m| m.surrender_focus(fid));
                    }
                }
                None => state.table_sel = None,
            }
            false
        }
        // 双击选词：把跨块选区直接设成词区间
        Action::WordSel(i, a, z) => {
            selection_touched = true;
            state.press_hit = None;
            state.cross_sel = Some((*i, *a, *i, *z));
            false
        }
        // 三击选中整块（整行/整段）
        Action::BlockSel(i) => {
            selection_touched = true;
            state.press_hit = None;
            let len = doc
                .blocks
                .get(*i)
                .map(|b| b.plain().chars().count())
                .unwrap_or(0);
            state.cross_sel = Some((*i, 0, *i, len));
            false
        }
        // Shift+点击：有选区时保持锚点、把终点移到点击处；
        // 无选区时从光标（活动块 + 光标字符）选到点击处
        Action::ShiftClick(i, c) => {
            selection_touched = true;
            if state.cross_sel.is_some() {
                // 已有选区：保持锚点、把终点移到点击/拖到的地方。锚点还
                // 是零长度时同样按方向补正——按下后指针一跳就进了邻块，
                // 块内那条逐帧上报根本没机会跑（见 `correct_anchor`）。
                let sel = state.cross_sel.unwrap_or((*i, *c, *i, *c));
                let a = sel.0;
                let anchor = correct_anchor(sel, state, (*i, *c), plain_len);
                state.cross_sel = Some((a, anchor, *i, *c));
            } else {
                let buf_len = doc
                    .blocks
                    .get(active)
                    .map(|b| b.plain().chars().count())
                    .unwrap_or(0);
                // 优先用「按下鼠标时的位置」当锚点（从编辑态段落拖出的场景），
                // 没有记录时退回当前光标。锚点按拖动方向取按下那个字的
                // 左界/右界，否则按在字符右半边时起始那个字会漏选。
                let anchor = state
                    .press_hit
                    .filter(|h| h.block == active)
                    .map(|h| h.anchor_for(*i, *c, buf_len))
                    .unwrap_or_else(|| state.last_cursor.min(buf_len));
                state.cross_sel = Some((active, anchor, *i, *c));
                // 从编辑态的 TextEdit 里拖出来时，放弃它的焦点，
                // 否则 TextEdit 会继续吃键盘/拖拽、和跨块选区打架。
                if let Some(fid) = ctx.memory(|m| m.focused()) {
                    ctx.memory_mut(|m| m.surrender_focus(fid));
                }
            }
            false
        }
        _ => true,
    });
    // 拖选端点兜底：指针落在块与块之间的空档、正文上下方的空白，
    // 或者列表圆点/复选框这类块内留白时，没有任何块上报 CrossDrag，
    // 选区就会停在最后一个命中块（用户反馈的「拖到底选不全」）。
    // 这里按指针的竖直位置补一个端点：向下拖取块尾、向上拖取块首，
    // 拖到正文下方即选中到文档末尾。
    if pointer_down
        && dragging
        && press_in_editor
        && !cross_drag_reported
        && (state.cross_sel.is_some() || state.press_hit.is_some())
        && !(state.cross_sel.is_none() && over_active_edit)
        && let Some(p) = drag_pointer
    {
        let buf_len = doc
            .blocks
            .get(active)
            .map(|b| b.plain().chars().count())
            .unwrap_or(0);
        let anchor_block = state
            .cross_sel
            .map(|(a, ..)| a)
            .or_else(|| state.press_hit.map(|h| h.block))
            .unwrap_or(active);
        let endpoint_at = |i: usize| (i, if i >= anchor_block { plain_len(i) } else { 0 });
        // 指针竖直方向压在某个块上（哪怕 x 在标记/留白区）→ 取该块端点。
        // 候选含空白行：指针停在空行上时选区就落到那一行（锚点仍是文字块，
        // 不会缩成零长度），与逐行选择的用户预期一致。
        let mut endpoint = all_rects
            .iter()
            .find(|(_, r)| p.y >= r.top() && p.y <= r.bottom())
            .map(|(i, _)| endpoint_at(*i));
        // 在块与块的空档里：取竖直距离最近的一块，上方取块尾、下方取块首；
        // 正文上方没有任何块时取第一块块首。
        if endpoint.is_none() {
            let above = all_rects
                .iter()
                .filter(|(_, r)| r.bottom() <= p.y)
                .max_by(|a, b| a.1.bottom().total_cmp(&b.1.bottom()));
            let below = all_rects
                .iter()
                .filter(|(_, r)| r.top() >= p.y)
                .min_by(|a, b| a.1.top().total_cmp(&b.1.top()));
            endpoint = match (above, below) {
                (Some(a), Some(b)) => {
                    if p.y - a.1.bottom() <= b.1.top() - p.y {
                        Some(endpoint_at(a.0))
                    } else {
                        Some((b.0, 0))
                    }
                }
                (Some(a), None) => Some(endpoint_at(a.0)),
                (None, Some(b)) => Some((b.0, 0)),
                (None, None) => None,
            };
        }
        // 端点又落回锚点所在的展开代码块、且指针还在它的矩形里（功能栏、
        // 面板留白这些没有字符的位置）：这一步不做改动，保留上一次的精确端点。
        // 拖出该块矩形时指针落在邻块或空档，仍然照常跨块延伸。
        if endpoint.is_some_and(|(ei, _)| {
            ei == anchor_block
                && doc
                    .blocks
                    .get(ei)
                    .is_some_and(|b| line_selectable_block(b) && !state.folded.contains(&ei))
                && all_rects.iter().any(|(i, r)| *i == ei && r.contains(p))
        }) {
            endpoint = None;
        }
        if let Some((ei, ec)) = endpoint {
            let anchor_char = match state.cross_sel {
                Some(sel) => correct_anchor(sel, state, (ei, ec), plain_len),
                None => state
                    .press_hit
                    .filter(|h| h.block == anchor_block)
                    .map(|h| h.anchor_for(ei, ec, plain_len(anchor_block)))
                    .unwrap_or_else(|| state.last_cursor.min(buf_len)),
            };
            let anchor = (anchor_block, anchor_char);
            if state.cross_sel.is_none() {
                // 和 ShiftClick 分支一致：开始跨块选区时放弃 TextEdit 焦点。
                if let Some(fid) = ctx.memory(|m| m.focused()) {
                    ctx.memory_mut(|m| m.surrender_focus(fid));
                }
            }
            state.cross_sel = Some((anchor.0, anchor.1, ei, ec));
            selection_touched = true;
        }
    }
    if state.cross_sel.is_some() && (selection_touched || cross_drag_reported || drag_happening) {
        normalize_cross_sel_graphemes(doc, state);
    }
    // 拖选越界自动滚动：按住左键拖到编辑区可视范围之外时，
    // 按超出距离持续滚动，选区随之延伸（Typora / VS Code 行为）。
    // 指针停住不动时系统不再送鼠标事件，必须主动请求重绘，
    // 否则只会滚一帧就停住（用户反馈的「拖到底不会继续滚」）。
    // 用 scroll_to_rect 而不是 scroll_with_delta：后者的位移在
    // ScrollArea 里不会生效（实测 offset 始终为 0）。
    // press_hit 也要算进来：在活动段落（TextEdit）里一直往下拖、
    // 段落本身比视口高时还没有跨块选区，但同样应该自动滚动。
    // 本次按下必须落在编辑区内：点工具条时指针在编辑区上方，
    // 若只凭遗留的 cross_sel 就按指针位置滚，正文会被向上拽一截
    // （用户看到的就是「点下划线，滚动条往上跳」）。
    let press_in_editor = ctx
        .input(|i| i.pointer.press_origin())
        .is_some_and(|p| ui.clip_rect().contains(p));
    if press_in_editor
        && (state.cross_sel.is_some() || state.press_hit.is_some())
        && ctx.input(|i| i.pointer.primary_down())
        && let Some(p) = ctx.input(|i| i.pointer.interact_pos())
    {
        let view = ui.clip_rect();
        let (overflow, below) = if p.y > view.bottom() {
            (p.y - view.bottom(), true)
        } else if p.y < view.top() {
            (view.top() - p.y, false)
        } else {
            (0.0, false)
        };
        if overflow > 0.0 {
            // 越界越远滚得越快。
            let step = (overflow * 0.6).clamp(3.0, 40.0);
            let y = if below {
                view.bottom() + step
            } else {
                view.top() - step
            };
            // 在视口边缘外放一个 1px 的虚拟目标，让 ScrollArea 把内容滚过去。
            let target =
                egui::Rect::from_min_size(egui::pos2(view.left(), y), egui::vec2(1.0, 1.0));
            ui.scroll_to_rect_animation(target, None, egui::style::ScrollAnimation::none());
            ctx.request_repaint();
        }
    }
    // 松手后零长度的 cross_sel 只是「点了一下」留下的瞬时锚点，必须清掉：
    // 渲染态块在 pointer-down 时就会先报一次 CrossDrag(start) 建零长选区，
    // 普通文本块靠外层 resp.clicked() 把它清掉；脚注卡片这类外壳响应不携带
    // inner clicked 的块会把它留到下一帧，之后键盘/原生 TextEdit 选中的文字
    // 再按退格就命中了零长跨块选区分支，看起来完全删不掉。
    if !pointer_down
        && state
            .cross_sel
            .is_some_and(|(a, ac, b, bc)| a == b && ac == bc)
    {
        state.cross_sel = None;
    }
}
