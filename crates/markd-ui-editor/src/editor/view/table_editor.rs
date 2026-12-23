//! 活动表格块的行内编辑：草稿网格、快捷工具条、单元格 TextEdit、选区与边框。
//!
//! 渲染层负责表格在静止态的样子，这里负责活动块进入编辑后的交互（单元格内联
//! 编辑、Tab/Enter 导航、行列/对齐操作、单元格拖选与圆角外框重描）。从主块循环
//! 独立出来后，只通过 [`TableEditOutcome`] 回传写回源码与变更标记。

use super::super::*;
use super::table_cell_at;

pub(in crate::editor) struct TableEditOutcome {
    pub response: egui::Response,
    /// 单元格编辑后的整块源码（None 表示本帧没有产生写回）。
    pub table_edit_src: Option<String>,
    /// 本帧是否修改了表格内容。
    pub changed: bool,
}

pub(in crate::editor) fn show_active_table(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    theme: &Theme,
    state: &mut EditorState,
    idx: usize,
    block: &Block,
    page_w: f32,
    actions: &mut Vec<Action>,
) -> TableEditOutcome {
    // 表格：像 Typora 一样直接在表格单元格里编辑，不看管道源码。
    if let Block::Table {
        head, rows, align, ..
    } = block
    {
        let need = !matches!(&state.table_draft, Some((i, _, _)) if *i == idx);
        if need {
            let mut grid: Vec<Vec<String>> = Vec::new();
            // 单元格草稿用真实换行：inline_cell_source 先按渲染口径
            // 取出 `<br>`，再转成 `\n` 让编辑态的 TextEdit 真的断行；
            // 写回时由 table_source 转回 `<br>`，源码口径不变。
            grid.push(
                head.iter()
                    .map(|c| cell_source_to_draft(&crate::ast::inline_cell_source(c)))
                    .collect(),
            );
            for r in rows.iter() {
                grid.push(
                    r.iter()
                        .map(|c| cell_source_to_draft(&crate::ast::inline_cell_source(c)))
                        .collect(),
                );
            }
            state.table_draft = Some((idx, grid, align.clone()));
            // 首次进入编辑：默认聚焦第一个单元格。若渲染态刚
            // 报上来 TableCellClick，app 已把 table_focus 设为
            // 点击的格子，这里不要覆盖它。
            if state.table_focus.is_none() {
                state.table_focus = Some((0, 0));
            }
        }
    }
    let mut edited = false;
    let mut changed = false;
    let mut table_edit_src: Option<String> = None;
    let pal = render::table_palette(theme);
    let frame = egui::Frame::new()
        .fill(pal.paper)
        .corner_radius(16.0)
        .inner_margin(egui::Margin::ZERO);
    // 光标所在单元格要在借用 draft 前读出（Copy 类型），
    // 否则 state 同时被可变借用 + 读取会编译失败
    let focus = state.table_focus;
    // 结构操作在草稿里改的是 grid，这里只记下操作；聚焦请求要等
    // draft 的可变借用结束后再写进 state，否则借用冲突。
    let mut op_done: Option<TableOp> = None;
    let mut any_cell_focus = false;
    let inner = frame.show(ui, |ui| {
        let mut deleted = false;
        if let Some((_, grid, aligns)) = state.table_draft.as_mut() {
            ui.spacing_mut().item_spacing = egui::Vec2::new(0.0, 0.0);
            let cols = grid.iter().map(|r| r.len()).max().unwrap_or(1).max(1);
            let cursor_cell = state
                .table_cell
                .filter(|(b, _, _, _)| *b == idx)
                .map(|(_, r, c, _)| (r, c));
            let cell_key = Id::unique(("table_cell_ref", idx));
            let active_cell = focus
                .or(cursor_cell)
                .or_else(|| {
                    ui.ctx()
                        .memory(|m| m.data.get_temp::<(usize, usize)>(cell_key))
                })
                .map(|(r, c)| (r.min(grid.len().saturating_sub(1)), c.min(cols - 1)));
            // ---------------- 快捷工具条 ----------------
            if !state.table_bar_hidden {
                let out = render::table_bar(
                    ui,
                    theme,
                    render::TableBarParams {
                        idx,
                        rows: grid.len(),
                        cols,
                        active: active_cell,
                        aligns,
                        show_bar: true,
                    },
                );
                if let Some(op) = out.op {
                    match op {
                        TableOp::Delete => deleted = true,
                        other => {
                            if table_op_on_grid(grid, aligns, other) {
                                edited = true;
                                op_done = Some(other);
                            }
                        }
                    }
                }
                if out.copy {
                    ctx.copy_text(render::table_tsv(grid));
                    actions.push(render::Action::Notify(
                        "已复制表格内容（含表头）".to_string(),
                    ));
                }
                if out.delete {
                    // 交给 app 层弹确认窗，避免误点直接丢数据。
                    actions.push(render::Action::AskDeleteTable(idx));
                }
                if let Some(v) = out.set_show {
                    state.table_bar_hidden = !v;
                    render::set_table_bar_visible(ctx, v);
                    actions.push(render::Action::SetTableQuickBar(v));
                }
                if out.open_settings {
                    actions.push(render::Action::OpenTableSettings);
                }
                if let Some(msg) = out.notify {
                    actions.push(render::Action::Notify(msg));
                }
            }
            // 结构操作可能改变行列数，绘图前重新取一遍。
            let cols = grid.iter().map(|r| r.len()).max().unwrap_or(1).max(1);
            let active_draw =
                active_cell.map(|(r, c)| (r.min(grid.len().saturating_sub(1)), c.min(cols - 1)));
            let col_w = (ui.available_width().min(page_w).max(60.0) / cols as f32).max(28.0);
            ui.set_min_width(col_w * cols as f32);
            // 与渲染态一致：表格表头和正文都用正文字号，
            // 避免编辑态/渲染态切换时字号跳动，也解决小字发虚。
            let head_size = theme.body;
            let body_size = theme.body;
            let mut row_rects: Vec<Vec<egui::Rect>> = Vec::new();
            egui::Grid::new(("table_edit", idx))
                .spacing(egui::Vec2::new(0.0, 0.0))
                .min_col_width(col_w)
                .max_col_width(col_w)
                .show(ui, |ui| {
                    for (ri, row) in grid.iter_mut().enumerate() {
                        let mut cell_rects: Vec<egui::Rect> = Vec::new();
                        for (ci, cell) in row.iter_mut().enumerate() {
                            let is_head = ri == 0;
                            let active_here = active_draw == Some((ri, ci));
                            let active_row = active_draw.map(|(r, _)| r) == Some(ri);
                            let active_col = active_draw.map(|(_, c)| c) == Some(ci);
                            let base = if is_head {
                                pal.mix(pal.paper, pal.primary, if pal.dark { 0.09 } else { 0.065 })
                            } else {
                                pal.paper
                            };
                            let fill = if active_here {
                                pal.mix(base, pal.primary, if is_head { 0.05 } else { 0.06 })
                            } else if active_row {
                                pal.mix(base, pal.primary, if is_head { 0.02 } else { 0.05 })
                            } else if active_col {
                                pal.mix(base, pal.primary, if is_head { 0.035 } else { 0.026 })
                            } else {
                                base
                            };
                            let color = if is_head {
                                pal.head_ink()
                            } else if ci == 0 {
                                pal.ink
                            } else {
                                pal.ink_soft
                            };
                            let text_size = if is_head { head_size } else { body_size };
                            let family = if is_head || ci == 0 {
                                egui::FontFamily::Name("markd-bold".into())
                            } else {
                                egui::FontFamily::Proportional
                            };
                            let a = aligns.get(ci).copied().unwrap_or(crate::ast::Align::Left);
                            let align2 = match a {
                                crate::ast::Align::Left => egui::Align2::LEFT_CENTER,
                                crate::ast::Align::Center => egui::Align2::CENTER_CENTER,
                                crate::ast::Align::Right => egui::Align2::RIGHT_CENTER,
                            };
                            let will_focus = state.table_focus == Some((ri, ci));
                            let r = ui.add(
                                egui::TextEdit::multiline(cell)
                                    .desired_rows(1)
                                    .desired_width((col_w - 26.0).max(8.0))
                                    .align(align2)
                                    .font(egui::FontId::new(text_size, family))
                                    .text_color(color)
                                    .frame(egui::Frame::NONE.fill(fill).inner_margin(
                                        egui::Margin {
                                            left: 13,
                                            right: 13,
                                            top: 8,
                                            bottom: 8,
                                        },
                                    )),
                            );
                            cell_rects.push(r.rect);
                            // 聚焦请求：点击进入那一格时按点击位置放光标；
                            // Tab / Enter / 插入行列后全选内容。
                            if will_focus {
                                state.table_focus = None;
                                let select_all = state.table_focus_select_all;
                                state.table_focus_select_all = false;
                                let mut ts =
                                    egui::TextEdit::load_state(ui.ctx(), r.id).unwrap_or_default();
                                let len = cell.chars().count();
                                if select_all {
                                    ts.cursor.set_char_range(Some(egui::text::CCursorRange::two(
                                        egui::text::CCursor::new(0),
                                        egui::text::CCursor::new(len),
                                    )));
                                } else {
                                    let pos = state
                                        .table_focus_caret
                                        .take()
                                        .unwrap_or(if state.table_caret_end { len } else { 0 })
                                        .min(len);
                                    ts.cursor.set_char_range(Some(egui::text::CCursorRange::one(
                                        egui::text::CCursor::new(pos),
                                    )));
                                }
                                ts.store(ui.ctx(), r.id);
                                r.request_focus();
                            }
                            // 单元格空值与未聚焦时显示柔和破折号占位。
                            if cell.trim().is_empty() && !r.has_focus() && !will_focus {
                                let p = ui.painter();
                                let ph = pal.alpha(pal.muted, 0.5);
                                let g = p.layout_no_wrap(
                                    "—".to_owned(),
                                    egui::FontId::proportional(text_size),
                                    ph,
                                );
                                let x = match a {
                                    crate::ast::Align::Left => r.rect.left() + 13.0,
                                    crate::ast::Align::Center => {
                                        r.rect.center().x - g.size().x / 2.0
                                    }
                                    crate::ast::Align::Right => r.rect.right() - 13.0 - g.size().x,
                                };
                                p.galley(
                                    egui::Pos2::new(x, r.rect.center().y - g.size().y / 2.0),
                                    g,
                                    ph,
                                );
                            }
                            if r.changed() {
                                edited = true;
                            }
                            // 记下光标所在单元格（含格内光标下标）。
                            // 只在持有焦点时刷新：点工具条按钮后编辑框失焦，
                            // 上一帧记下的位置才是用户真正在改的那一格。
                            if r.has_focus() {
                                any_cell_focus = true;
                                let caret = egui::TextEdit::load_state(ui.ctx(), r.id)
                                    .and_then(|ts| ts.cursor.char_range())
                                    .map(|cr| cr.primary.index.0)
                                    .unwrap_or_else(|| cell.chars().count());
                                state.table_cell = Some((idx, ri, ci, caret));
                            }
                            // 「换行」按钮 / HTML 弹窗的请求：往这一格的
                            // 草稿里插标签。必须在本帧置 edited，草稿才会
                            // 写回源码，否则下一次按键会用旧草稿把标签盖掉。
                            let pending = state
                                .table_inline_req
                                .as_ref()
                                .filter(|((bi, br, bc, _), _)| (*bi, *br, *bc) == (idx, ri, ci))
                                .map(|((_, _, _, bp), tag)| (*bp, tag.clone()));
                            if let Some((bp, tag)) = pending {
                                state.table_inline_req = None;
                                let mut cs: Vec<char> = cell.chars().collect();
                                let at = bp.min(cs.len());
                                cs.splice(at..at, tag.chars());
                                let next = at + tag.chars().count();
                                *cell = cs.into_iter().collect();
                                let mut ts =
                                    egui::TextEdit::load_state(ui.ctx(), r.id).unwrap_or_default();
                                ts.cursor.set_char_range(Some(egui::text::CCursorRange::one(
                                    egui::text::CCursor::new(next),
                                )));
                                ts.store(ui.ctx(), r.id);
                                state.table_cell = Some((idx, ri, ci, next));
                                edited = true;
                            }
                        }
                        row_rects.push(cell_rects);
                        ui.end_row();
                    }
                });
            state.table_keyboard_focus = any_cell_focus;

            // 单元格里拖选：只选中经过的那几格（与渲染态同一套规则），
            // 拖出表格边界才把整张表交给跨块选区，好连着上下文一起选走。
            let pointer = ui.ctx().input(|i| i.pointer.interact_pos());
            let pressed = ui
                .ctx()
                .input(|i| i.pointer.button_pressed(egui::PointerButton::Primary));
            let down = ui.ctx().input(|i| i.pointer.primary_down());
            let dragging = ui.ctx().input(|i| i.pointer.is_decidedly_dragging());
            let press_pt = ui.ctx().input(|i| i.pointer.press_origin()).or(pointer);
            let surrender = |ui: &egui::Ui| {
                if let Some(fid) = ui.ctx().memory(|m| m.focused()) {
                    ui.ctx().memory_mut(|m| m.surrender_focus(fid));
                }
            };
            if pressed {
                state.table_drag_from = pointer
                    .and_then(|p| table_cell_at(&row_rects, p))
                    .map(|(r, c)| (idx, r, c));
            } else if !down {
                state.table_drag_from = None;
            } else if let Some(range) =
                render::table_drag_range(&row_rects, press_pt, pointer, dragging)
            {
                match range {
                    Some((from, to)) => {
                        if to != from {
                            state.table_sel = Some((idx, from, to));
                            surrender(ui);
                        }
                    }
                    None => {
                        state.table_drag_from = None;
                        state.table_sel = None;
                        state.cross_sel = Some((idx, 0, idx, block.plain().chars().count()));
                        surrender(ui);
                    }
                }
            }
            if let Some(sel) = state.table_sel.filter(|s| s.0 == idx) {
                let sel = table_sel_rect(sel);
                render::paint_table_sel(ui, theme, &row_rects, sel);
            }
            // 单线分隔 + 活动单元格描边，与渲染态一致。
            let p = ui.painter();
            if let Some(head_rects) = row_rects.first() {
                let left = head_rects.first().map(|x| x.left()).unwrap_or(0.0);
                let right = head_rects.last().map(|x| x.right()).unwrap_or(0.0);
                let grid_top = head_rects.first().map(|x| x.top()).unwrap_or(0.0);
                let grid_bottom = row_rects
                    .last()
                    .and_then(|r| r.first())
                    .map(|x| x.bottom())
                    .unwrap_or(grid_top);
                for i in 1..row_rects.len() {
                    let y = row_rects[i].first().map(|x| x.top()).unwrap_or(grid_top);
                    let color = if i == 1 { pal.line_strong } else { pal.line };
                    p.line_segment(
                        [egui::Pos2::new(left, y), egui::Pos2::new(right, y)],
                        egui::Stroke::new(1.0, color),
                    );
                }
                for k in 1..head_rects.len() {
                    let x = head_rects[k].left();
                    p.line_segment(
                        [
                            egui::Pos2::new(x, grid_top),
                            egui::Pos2::new(x, grid_bottom),
                        ],
                        egui::Stroke::new(1.0, pal.line),
                    );
                }
                if let Some((r, c)) = active_draw
                    && let Some(rect) = row_rects.get(r).and_then(|row| row.get(c)).copied()
                {
                    p.rect_stroke(
                        rect.shrink(1.0),
                        0.0,
                        egui::Stroke::new(1.5, pal.alpha(pal.primary, 0.62)),
                        egui::StrokeKind::Inside,
                    );
                }
            }
        }
        // 删除表格：清空草稿并把写回源码置空（整块变空段落）
        if deleted {
            state.table_draft = None;
            table_edit_src = Some(String::new());
            changed = true;
        }
    });
    // 编辑态单元格背景同样是直角矩形，会遮住圆角描边：
    // 在子内容之上裁圆角并重描完整外框。
    render::paint_table_rounded_frame(
        ui.painter(),
        inner.response.rect,
        16.0,
        theme.bg,
        egui::Stroke::new(1.0, pal.line_strong),
    );
    if let Some(op) = op_done
        && let Some((_, grid, _)) = state.table_draft.as_ref()
    {
        let cols_after = grid.iter().map(|r| r.len()).max().unwrap_or(1);
        let rows_after = grid.len();
        focus_after_table_op(state, idx, op, rows_after, cols_after);
    }
    if edited {
        if let Some((_, grid, aligns)) = state.table_draft.as_ref() {
            table_edit_src = Some(table_source(grid, aligns));
        }
        changed = true;
    }
    // 编辑态不要给整块再盖一层点击感应：那层会挡住单元格 TextEdit
    // 的点击聚焦，表现为「点了没反应」。单元格自己处理点击。
    TableEditOutcome {
        response: inner.response,
        table_edit_src,
        changed,
    }
}
