//! 活动表格块的行内编辑：草稿网格、快捷工具条、单元格 TextEdit、选区与边框。
//!
//! 渲染层负责表格在静止态的样子，这里负责活动块进入编辑后的交互（单元格内联
//! 编辑、Tab/Enter 导航、行列/对齐操作、单元格拖选与圆角外框重描）。从主块循环
//! 独立出来后，只通过 [`TableEditOutcome`] 回传写回源码与变更标记。

use super::super::*;
use super::paint_ghost_text_clipped;
use super::table_cell_at;

/// 表格表头与首列的基础字重是粗体：行内排版默认把 proportional 段落在
/// 常规字体和加粗字体之间切换，这里把「非标记的 proportional 段落」统一
/// 指到 `markd-bold`，既保留表头 / 首列的粗体外观，也不影响行内代码与
/// 0.1px 透明标记占位。
fn apply_table_bold(job: &mut egui::text::LayoutJob) {
    let bold = egui::FontFamily::Name("markd-bold".into());
    for section in &mut job.sections {
        if section.format.font_id.size > 0.5
            && section.format.font_id.family == egui::FontFamily::Proportional
        {
            section.format.font_id.family = bold.clone();
        }
    }
}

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
    let mut table_caption = String::new();
    if let Block::Table {
        caption,
        head,
        rows,
        align,
        ..
    } = block
    {
        table_caption = caption.clone();
        let need = !matches!(&state.table_draft, Some((i, _, _)) if *i == idx);
        if need {
            let mut grid: Vec<Vec<String>> = Vec::new();
            // 单元格草稿用真实换行：inline_cell_source 先按渲染口径
            // 取出 `<br>`，再转成 `\n` 让编辑态的 TextEdit 真的断行；
            // 写回时由 table_source 转回 `<br>`，源码口径不变。
            // 用整段行内 Markdown 序列化构造草稿：进入编辑态时单元格里的
            // `**加粗**`、`<em>`、`<u>`、反引号、`[文字](URL)` 等标记原样保留，
            // 不会在第一次点进单元格时被摊平成纯文本。
            grid.push(
                head.iter()
                    .map(|c| cell_source_to_draft(&crate::export::inline_markdown(c)))
                    .collect(),
            );
            for r in rows.iter() {
                grid.push(
                    r.iter()
                        .map(|c| cell_source_to_draft(&crate::export::inline_markdown(c)))
                        .collect(),
                );
            }
            state.table_draft = Some((idx, grid, align.clone()));
            state.table_text_sel = None;
            // 首次进入编辑：默认聚焦第一个单元格。若渲染态刚
            // 报上来 TableCellClick，app 已把 table_focus 设为
            // 点击的格子，这里不要覆盖它。
            if state.table_focus.is_none() {
                state.table_focus = Some((0, 0));
            }
        }
    }
    // 程序改写过草稿（行内格式快捷键、粘贴 TSV、加行列快捷键）时，本帧必须把
    // 草稿写回源码，否则下一次按键会用旧草稿盖掉这些改动。
    let mut edited = state.table_draft_dirty;
    state.table_draft_dirty = false;
    let mut changed = false;
    let mut table_edit_src: Option<String> = None;
    // 已保存的自定义列宽权重（分隔行连字符比例）；编辑态写回源码时也要保留，
    // 否则改一个字就会把用户拖好的列宽冲掉。
    let source_weights = crate::ast::table_width_weights(block.source());
    let pal = render::table_palette(theme);
    let display = render::table_display(ctx);
    // 当前表格是否折叠：与代码块共用 EditorState.folded（app 层持久化），
    // 编辑态与渲染态读同一份状态，工具栏折叠按钮 / 底部展开栏都切它。
    let table_folded = state.folded.contains(&idx);
    if let Some((clicked, _)) =
        render::table_caption_ui(ui, theme, idx, &table_caption, ui.available_width())
        && clicked
    {
        actions.push(render::Action::OpenTableCaption(idx));
    }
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
    let mut op_origin: Option<(usize, usize)> = None;
    let mut any_cell_focus = false;
    let inner = frame.show(ui, |ui| {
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
            // 复制 / 删除 / 折叠 / 设置收进表格右上角悬浮操作盒，等网格
            // 画完拿到表头矩形后再绘制（见下方 `table_float_bar`）。
            // 结构操作可能改变行列数，绘图前重新取一遍。
            let cols = grid.iter().map(|r| r.len()).max().unwrap_or(1).max(1);
            let total_data_rows = grid.len().saturating_sub(1);
            let visible_data_rows =
                render::table_visible_data_rows_for(table_folded, &display, total_data_rows);
            let active_draw = active_cell.map(|(r, c)| {
                (
                    r.min(visible_data_rows).min(grid.len().saturating_sub(1)),
                    c.min(cols - 1),
                )
            });
            let viewport_w = ui.available_width().min(page_w).max(60.0);
            let content_w =
                render::table_scroll_content_width(viewport_w, cols, display.hscroll_over_five);
            let mut plain_grid: Vec<Vec<String>> = grid
                .iter()
                .map(|row| {
                    row.iter()
                        .map(|c| {
                            let mut plain = String::new();
                            crate::ast::plain_inline(c, &mut plain);
                            plain
                        })
                        .collect()
                })
                .collect();
            let col_widths = render::table_column_widths_weighted(
                ui,
                theme,
                cols,
                content_w,
                display.smart_width,
                &plain_grid,
                source_weights.as_deref(),
            );
            plain_grid.clear();
            // 拖拽分隔线期间用实时列宽覆盖，松手后写回源码。
            let col_widths = render::table_col_drag_widths(ctx, idx, &col_widths);
            ui.set_min_width(viewport_w);
            ui.set_max_width(viewport_w);
            let viewport_left = ui.max_rect().left();
            // 与渲染态一致：表格表头和正文都使用表格字号（默认比正文段落小一档），
            // 避免编辑态/渲染态切换时字号跳动。
            let table_font_size = render::table_text_size(theme, &display);
            let head_size = table_font_size;
            let body_size = table_font_size;
            let grid_total_rows = grid.len();
            const CELL_MARGIN_Y: f32 = 8.0;
            let min_content_h = (body_size * 1.25).max(20.0);
            let extra_line_spacing = ui.spacing().extra_text_line_spacing;
            // 与 TextEdit 默认 layouter 同口径预量每行最大文字高度：
            // 同一行所有单元格统一到该行高度，避免换行行里短单元格的底色、
            // 活动格描边和列分隔线悬空或断开。
            let mut row_heights: Vec<f32> = Vec::with_capacity(visible_data_rows + 1);
            // 每格文字（含空格的单行光标高度）的实测高度：用于把每格文字块在整行高度里
            // 垂直居中，而不是让 TextEdit 按整行最小高度把文字顶在上/下边缘。
            let mut cell_text_heights: Vec<Vec<f32>> = Vec::with_capacity(visible_data_rows + 1);
            for (ri, row) in grid.iter().take(visible_data_rows + 1).enumerate() {
                let is_head = ri == 0;
                let text_size = if is_head { head_size } else { body_size };
                let mut max_h = min_content_h;
                let mut row_text_heights = vec![0.0_f32; cols];
                for (ci, cell) in row.iter().enumerate() {
                    let cell_w = col_widths.get(ci).copied().unwrap_or(col_widths[cols - 1]);
                    // 单元格 TextEdit 的外框宽度就是列宽 `cell_w`，左右各 13px
                    // 内边距（合计 26）吃掉后可排文字宽度为 `cell_w - 26`；
                    // 预量用同一个宽度，长文本的换行行数才与真正画出来的一致。
                    let inner = (cell_w - 26.0).max(1.0);
                    let family = if is_head || ci == 0 {
                        egui::FontFamily::Name("markd-bold".into())
                    } else {
                        egui::FontFamily::Proportional
                    };
                    let font_id = egui::FontId::new(text_size, family);
                    let row_h = ui.fonts_mut(|f| f.row_height(&font_id));
                    let line_h = row_h + extra_line_spacing;
                    let color = if is_head {
                        pal.head_ink()
                    } else if ci == 0 {
                        pal.ink
                    } else {
                        pal.ink_soft
                    };
                    // 用和单元格 TextEdit 完全相同的行内排版预量高度：隐藏掉的
                    // `**`、`<em>`、`<span>` 等标记不占宽度，换行位置和行数才
                    // 会和真正画出来的富文本一致。
                    let mut job = render::inline_job_for_table(
                        cell, theme, text_size, color, inner, None, None,
                    );
                    if is_head || ci == 0 {
                        apply_table_bold(&mut job);
                    }
                    for section in &mut job.sections {
                        section.format.line_height = Some(line_h);
                    }
                    let h = ui.fonts_mut(|f| f.layout_job(job)).size().y;
                    // 空单元格的 galley 高度为 0，但光标仍占一个 row_height；
                    // 按 row_height 参与居中，空表插入后光标才会垂直居中。
                    if ci < cols {
                        row_text_heights[ci] = h.max(row_h);
                    }
                    max_h = max_h.max(h);
                }
                cell_text_heights.push(row_text_heights);
                row_heights.push(max_h + CELL_MARGIN_Y);
            }
            // 行左侧的悬浮加号要画在表格外侧（左侧留白），不能放在横向 ScrollArea
            // 里面：ScrollArea 的 clip_rect 从表格左缘开始，加号会被
            // `table_edge_plus_menu` 夹回单元格左内边距，正好盖住首列文字——用户点
            // 第二行首字母时会误触「插入行」，光标跳到新行、退格也删不掉换行。
            // 因此把几何信息带出 ScrollArea，等它在外部 UI（完整编辑区裁剪）里绘制/命中。
            let mut edge_row_rects: Vec<Vec<egui::Rect>> = Vec::new();
            let mut edge_sticky: Option<egui::Rect> = None;
            render::apply_table_scroll_style(ui, theme);
            egui::ScrollArea::horizontal()
                .id_salt(("table_edit_scroll", idx))
                .max_width(viewport_w)
                .auto_shrink([false, true])
                .scroll_bar_visibility(if content_w > viewport_w + 0.5 {
                    egui::scroll_area::ScrollBarVisibility::AlwaysVisible
                } else {
                    egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded
                })
                .show(ui, |ui| {
                    ui.set_min_width(content_w);
                    ui.set_max_width(content_w);
                    let mut row_rects: Vec<Vec<egui::Rect>> = Vec::new();
                    let mut cell_fills: Vec<Vec<egui::Color32>> = Vec::new();
                    let mut sticky_for_plus: Option<egui::Rect> = None;
                    egui::Grid::new(("table_edit", idx))
                        .spacing(egui::Vec2::new(0.0, 0.0))
                        .min_col_width(0.0)
                        .max_col_width(content_w)
                        .show(ui, |ui| {
                            for (ri, row) in grid.iter_mut().enumerate().take(visible_data_rows + 1)
                            {
                                let mut cell_rects: Vec<egui::Rect> = Vec::new();
                                let mut cell_row_fills: Vec<egui::Color32> = Vec::new();
                                let cell_min_h = row_heights
                                    .get(ri)
                                    .copied()
                                    .unwrap_or(min_content_h + CELL_MARGIN_Y);
                                for (ci, cell) in row.iter_mut().enumerate() {
                                    let cell_w =
                                        col_widths.get(ci).copied().unwrap_or(col_widths[cols - 1]);
                                    let is_head = ri == 0;
                                    let active_here = active_draw == Some((ri, ci));
                                    let active_row = active_draw.map(|(r, _)| r) == Some(ri);
                                    let active_col = active_draw.map(|(_, c)| c) == Some(ci);
                                    let fill = render::table_cell_fill(
                                        &pal,
                                        display.zebra,
                                        is_head,
                                        ri.saturating_sub(1),
                                        active_here,
                                        active_row,
                                        active_col,
                                    );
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
                                    let a =
                                        aligns.get(ci).copied().unwrap_or(crate::ast::Align::Left);
                                    // 文字块在格内垂直居中靠 TextEdit 上下内边距补齐，垂直对齐必须是
                                    // TOP：否则空单元格 galley 高度为 0，CENTER 会把光标起点放在格子
                                    // 中线，光标只往下延伸半截，看起来一直靠下。
                                    let align2 = match a {
                                        crate::ast::Align::Left => egui::Align2::LEFT_TOP,
                                        crate::ast::Align::Center => egui::Align2::CENTER_TOP,
                                        crate::ast::Align::Right => egui::Align2::RIGHT_TOP,
                                    };
                                    let will_focus = state.table_focus == Some((ri, ci));
                                    let before_cell_state =
                                        (state.table_cell, state.table_text_sel);
                                    let font_id = egui::FontId::new(text_size, family);
                                    let line_h = ui.fonts_mut(|f| f.row_height(&font_id))
                                        + extra_line_spacing;
                                    let content_h = cell_text_heights
                                        .get(ri)
                                        .and_then(|r| r.get(ci))
                                        .copied()
                                        .unwrap_or(0.0)
                                        .max(line_h);
                                    let pad_total = (cell_min_h - content_h).max(0.0);
                                    let pad_top = (pad_total * 0.5).round() as i8;
                                    let pad_bottom = (pad_total - pad_top as f32).round() as i8;
                                    // 单元格与主编辑区同一套行内富文本排版：缓冲区仍是原始
                                    // Markdown，标记以 0.1px 透明字隐藏，光标仍按缓冲区字符
                                    // 下标工作。只有当光标停在本格（且没有拖选）时才把光标
                                    // 位置交给排版器——这样点在加粗 / 颜色正文内部不展开源码，
                                    // 只有光标落到格式正文首字之前才露出对应开闭标记。
                                    let cell_selected =
                                        state.table_text_sel.is_some_and(|(b, sr, sc, a, z)| {
                                            b == idx && sr == ri && sc == ci && a != z
                                        });
                                    let cell_cursor = if cell_selected {
                                        None
                                    } else {
                                        state
                                            .table_cell
                                            .filter(|(b, r, c, _)| (*b, *r, *c) == (idx, ri, ci))
                                            .map(|(_, _, _, caret)| caret)
                                    };
                                    let table_bold = is_head || ci == 0;
                                    let mut layouter =
                                        |ui: &egui::Ui, buf: &dyn egui::TextBuffer, wrap: f32| {
                                            let mut job = render::inline_job_for_table(
                                                buf.as_str(),
                                                theme,
                                                text_size,
                                                color,
                                                wrap,
                                                cell_cursor,
                                                None,
                                            );
                                            job.halign = align2.x();
                                            job.keep_trailing_whitespace = true;
                                            if table_bold {
                                                apply_table_bold(&mut job);
                                            }
                                            for section in &mut job.sections {
                                                section.format.line_height = Some(line_h);
                                            }
                                            render::strip_link_underlines(&mut job, theme.link);
                                            ui.fonts_mut(|f| f.layout_job(job))
                                        };
                                    // 单元格底色与行内代码 / 井号胶囊底形要垫在文字下层：先在
                                    // 当前 painter 占一个槽位，等 TextEdit 排版完成后统一塞进去，
                                    // 否则 TextEdit 的文字 / 选区会反过来盖在芯片底色上。
                                    let under_text = ui.painter().add(egui::Shape::Noop);
                                    let out = egui::TextEdit::multiline(cell)
                                        // 单行自然高度 + min_size 撑到整格高度：TextEdit 本身仍占满
                                        // 整格（底色 / 命中 / 边框一致），但文字块通过上下内边距在格内
                                        // 垂直居中；多行内容超过行高时仍可自然撑高。
                                        .desired_rows(1)
                                        .min_size(egui::Vec2::new(0.0, cell_min_h))
                                        // 0.37 的 TextEdit 外框宽度等于 desired_width（内边距
                                        // 在框内扣，不额外加宽）：这里必须给整列宽，否则每列
                                        // 都会在右侧少 26px，表格末尾留白、行线接不上外框。
                                        .desired_width(cell_w.max(8.0))
                                        .align(align2)
                                        .font(font_id)
                                        .text_color(color)
                                        .frame(egui::Frame::NONE.inner_margin(egui::Margin {
                                            left: 13,
                                            right: 13,
                                            top: pad_top,
                                            bottom: pad_bottom,
                                        }))
                                        .layouter(&mut layouter)
                                        .show(ui);
                                    let r = out.response.clone();
                                    let mut bg_shapes =
                                        vec![egui::Shape::rect_filled(r.rect, 0.0, fill)];
                                    let styles = crate::ast::inline_code_styles_in_source(
                                        &out.galley.job.text,
                                    );
                                    bg_shapes.extend(render::inline_code_bg_shapes_styled(
                                        &out.galley,
                                        out.galley_pos,
                                        theme,
                                        &styles,
                                    ));
                                    let hover = ui.input(|i| i.pointer.hover_pos());
                                    bg_shapes.extend(render::tag_bg_shapes(
                                        &out.galley,
                                        out.galley_pos,
                                        theme,
                                        hover,
                                    ));
                                    bg_shapes.extend(render::block_ref_bg_shapes_from_source(
                                        &out.galley,
                                        out.galley_pos,
                                        theme,
                                        hover,
                                    ));
                                    ui.painter().set(under_text, egui::Shape::Vec(bg_shapes));
                                    cell_rects.push(r.rect);
                                    cell_row_fills.push(fill);
                                    // 聚焦请求：点击进入那一格时按点击位置放光标；
                                    // Tab / Enter / 插入行列后全选内容。
                                    if will_focus {
                                        state.table_focus = None;
                                        let select_all = state.table_focus_select_all;
                                        state.table_focus_select_all = false;
                                        let mut ts = egui::TextEdit::load_state(ui.ctx(), r.id)
                                            .unwrap_or_default();
                                        let len = cell.chars().count();
                                        if let Some((fa, fz)) = state.table_focus_range.take() {
                                            // 行内格式包好标记后保持选中，方便再按一次同一快捷键取消。
                                            let (a, z) = (fa.min(len), fz.min(len));
                                            let cr = if a == z {
                                                egui::text::CCursorRange::one(
                                                    egui::text::CCursor::new(a),
                                                )
                                            } else {
                                                egui::text::CCursorRange::two(
                                                    egui::text::CCursor::new(a),
                                                    egui::text::CCursor::new(z),
                                                )
                                            };
                                            ts.cursor.set_char_range(Some(cr));
                                            state.table_text_sel = Some((idx, ri, ci, a, z));
                                            state.table_cell = Some((idx, ri, ci, a));
                                        } else if select_all {
                                            ts.cursor.set_char_range(Some(
                                                egui::text::CCursorRange::two(
                                                    egui::text::CCursor::new(0),
                                                    egui::text::CCursor::new(len),
                                                ),
                                            ));
                                            state.table_text_sel = Some((idx, ri, ci, 0, len));
                                            state.table_cell = Some((idx, ri, ci, 0));
                                        } else {
                                            let pos = state
                                                .table_focus_caret
                                                .take()
                                                .unwrap_or(if state.table_caret_end {
                                                    len
                                                } else {
                                                    0
                                                })
                                                .min(len);
                                            ts.cursor.set_char_range(Some(
                                                egui::text::CCursorRange::one(
                                                    egui::text::CCursor::new(pos),
                                                ),
                                            ));
                                            state.table_text_sel = Some((idx, ri, ci, pos, pos));
                                            state.table_cell = Some((idx, ri, ci, pos));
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
                                            crate::ast::Align::Right => {
                                                r.rect.right() - 13.0 - g.size().x
                                            }
                                        };
                                        p.galley(
                                            egui::Pos2::new(
                                                x,
                                                r.rect.center().y - g.size().y / 2.0,
                                            ),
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
                                        let (caret, sel_pair) =
                                            egui::TextEdit::load_state(ui.ctx(), r.id)
                                                .and_then(|ts| ts.cursor.char_range())
                                                .map(|cr| {
                                                    let p = cr.primary.index.0;
                                                    let s = cr.secondary.index.0;
                                                    (p, (s.min(p), s.max(p)))
                                                })
                                                .unwrap_or_else(|| {
                                                    let n = cell.chars().count();
                                                    (n, (n, n))
                                                });
                                        state.table_cell = Some((idx, ri, ci, caret));
                                        state.table_text_sel =
                                            Some((idx, ri, ci, sel_pair.0, sel_pair.1));
                                    }
                                    // 表格单元格续写幽灵文字：只在当前格聚焦、无选区、
                                    // 光标停在格尾且幽灵绑定的版本 / 行列 / 光标仍一致时绘制。
                                    if r.has_focus()
                                        && let Some(ghost) = state.table_ghost_completion.as_ref()
                                        && ghost.block == idx
                                        && ghost.row == ri
                                        && ghost.col == ci
                                        && ghost.doc_rev == state.doc_rev
                                        && !ghost.text.is_empty()
                                        && state.table_cell == Some((idx, ri, ci, ghost.cursor))
                                        && state.table_text_sel.is_none_or(|(b, sr, sc, a, z)| {
                                            !(b == idx && sr == ri && sc == ci && a != z)
                                        })
                                    {
                                        let ghost_family = if is_head || ci == 0 {
                                            egui::FontFamily::Name("markd-bold".into())
                                        } else {
                                            egui::FontFamily::Proportional
                                        };
                                        paint_ghost_text_clipped(
                                            ui,
                                            theme,
                                            &out,
                                            &ghost.text,
                                            ghost.cursor,
                                            text_size,
                                            ghost_family,
                                            r.rect,
                                        );
                                    }
                                    // 「换行」按钮 / HTML 弹窗的请求：往这一格的
                                    // 草稿里插标签。必须在本帧置 edited，草稿才会
                                    // 写回源码，否则下一次按键会用旧草稿把标签盖掉。
                                    let pending = state
                                        .table_inline_req
                                        .as_ref()
                                        .filter(|((bi, br, bc, _), _)| {
                                            (*bi, *br, *bc) == (idx, ri, ci)
                                        })
                                        .map(|((_, _, _, bp), tag)| (*bp, tag.clone()));
                                    if let Some((bp, tag)) = pending {
                                        state.table_inline_req = None;
                                        let mut cs: Vec<char> = cell.chars().collect();
                                        let at = bp.min(cs.len());
                                        cs.splice(at..at, tag.chars());
                                        let next = at + tag.chars().count();
                                        *cell = cs.into_iter().collect();
                                        let mut ts = egui::TextEdit::load_state(ui.ctx(), r.id)
                                            .unwrap_or_default();
                                        ts.cursor.set_char_range(Some(
                                            egui::text::CCursorRange::one(
                                                egui::text::CCursor::new(next),
                                            ),
                                        ));
                                        ts.store(ui.ctx(), r.id);
                                        state.table_cell = Some((idx, ri, ci, next));
                                        edited = true;
                                    }
                                    // 单元格光标 / 选区变化会改变「部分源码模式」露不露标记；
                                    // 排版已经在本帧跑完，必须再排一帧才能立刻看到开闭标记。
                                    if (state.table_cell, state.table_text_sel) != before_cell_state
                                    {
                                        ctx.request_repaint();
                                    }
                                }
                                row_rects.push(cell_rects);
                                cell_fills.push(cell_row_fills);
                                ui.end_row();
                            }
                        });
                    // 兜底：若个别格子因字体回退仍比同行矮，用同色补齐底部空缺，
                    // 再把同行矩形统一到整行高度（选区/分隔线/命中都按整格算）。
                    for (ri, row) in row_rects.iter_mut().enumerate() {
                        let row_bottom = row
                            .iter()
                            .map(|r| r.bottom())
                            .reduce(f32::max)
                            .unwrap_or(0.0);
                        for (ci, rect) in row.iter_mut().enumerate() {
                            if row_bottom > rect.bottom() + 0.5 {
                                if let Some(fill) = cell_fills.get(ri).and_then(|f| f.get(ci)) {
                                    ui.painter().rect_filled(
                                        egui::Rect::from_min_max(
                                            egui::Pos2::new(rect.left(), rect.bottom()),
                                            egui::Pos2::new(rect.right(), row_bottom),
                                        ),
                                        0.0,
                                        *fill,
                                    );
                                }
                                rect.max.y = row_bottom;
                            }
                        }
                    }
                    render::normalize_table_row_rects(&mut row_rects);

                    // 列分隔线拖拽：与渲染态共用同一套手柄；松手后把最终宽度交给 app 写回源码。
                    let resize =
                        render::table_column_resize_ui(ui, theme, idx, &col_widths, &row_rects);
                    let resize_active = resize.active;
                    if let Some(widths) = resize.commit {
                        actions.push(Action::TableColumnWidths(idx, widths));
                    }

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
                    if pressed && !resize_active {
                        state.table_drag_from = pointer
                            .and_then(|p| table_cell_at(&row_rects, p))
                            .map(|(r, c)| (idx, r, c));
                    } else if !down {
                        state.table_drag_from = None;
                    } else if !resize_active
                        && let Some(range) =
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
                                state.cross_sel =
                                    Some((idx, 0, idx, block.plain().chars().count()));
                                surrender(ui);
                            }
                        }
                    }
                    if let Some(sel) = state.table_sel.filter(|s| s.0 == idx) {
                        let sel = table_sel_rect(sel);
                        render::paint_table_sel(ui, theme, &row_rects, sel);
                    }
                    // 单线分隔 + 活动单元格描边，与渲染态共用同一套框线规则。
                    render::paint_table_grid_lines(
                        ui.painter(),
                        &pal,
                        display.border,
                        &row_rects,
                        active_draw,
                    );
                    // 表头冻结：编辑态滚动到表格中段时，同样在视口顶部钉住一条静态表头；
                    // 用一层交互挡住覆盖区域，避免点到被盖住的正文单元格。
                    if display.freeze_header
                        && let Some(head_rects) = row_rects.first()
                        && let (Some(first), Some(last)) = (head_rects.first(), head_rects.last())
                    {
                        let grid_top = first.top();
                        let grid_bottom = row_rects
                            .last()
                            .and_then(|r| r.first())
                            .map(|r| r.bottom())
                            .unwrap_or(grid_top);
                        let clip_top = ui.clip_rect().top();
                        if grid_top < clip_top - 0.5 && clip_top < grid_bottom {
                            let header_rect = egui::Rect::from_min_max(
                                egui::pos2(first.left(), first.top()),
                                egui::pos2(last.right(), first.bottom()),
                            );
                            let head_plain: Vec<String> = grid
                                .first()
                                .map(|row| {
                                    row.iter()
                                        .map(|c| {
                                            let mut plain = String::new();
                                            crate::ast::plain_inline(c, &mut plain);
                                            plain
                                        })
                                        .collect()
                                })
                                .unwrap_or_default();
                            if let Some(sticky) = render::paint_table_sticky_header(
                                ui,
                                theme,
                                &pal,
                                display.border,
                                &head_plain,
                                aligns,
                                &col_widths,
                                header_rect,
                                clip_top,
                                active_draw,
                            ) {
                                sticky_for_plus = Some(sticky);
                                ui.interact(
                                    sticky,
                                    Id::unique(("table_sticky_block", idx)),
                                    Sense::click(),
                                );
                            }
                        }
                    }
                    // 单元格内右键：打开表格专用菜单。
                    if !resize_active
                        && ui.ctx().input(|i| i.pointer.secondary_clicked())
                        && let Some(p) = ui
                            .ctx()
                            .input(|i| i.pointer.interact_pos())
                            .or_else(|| ui.ctx().input(|i| i.pointer.hover_pos()))
                        && !sticky_for_plus.is_some_and(|sr| sr.contains(p))
                        && let Some((ri, ci)) = table_cell_at(&row_rects, p)
                    {
                        actions.push(Action::TableContextMenu(idx, ri, ci, p));
                    }
                    edge_row_rects = row_rects;
                    edge_sticky = sticky_for_plus;
                });
            // 表格边缘悬浮加号：放在 ScrollArea 外面的完整编辑区裁剪里绘制/命中，
            // 这样行加号落在表格左侧留白，不会盖到首列文字上（见上方说明）。
            if let Some(edge_op) =
                render::table_edge_plus_menu(ui, theme, &pal, idx, &edge_row_rects, edge_sticky)
            {
                let (row, col) = match edge_op {
                    TableOp::InsertRow(row) => (row, active_draw.map(|(_, c)| c).unwrap_or(0)),
                    TableOp::InsertCol(col) => (active_draw.map(|(r, _)| r).unwrap_or(0), col),
                    _ => (0, 0),
                };
                op_origin = Some((
                    row.min(grid.len().saturating_sub(1)),
                    col.min(cols.saturating_sub(1)),
                ));
                if table_op_on_grid(grid, aligns, edge_op) {
                    edited = true;
                    op_done = Some(edge_op);
                }
            }
            // 表格折叠摘要栏：固定在视口宽度内，不随横向滚动移动。
            if table_folded {
                let clicked = render::table_partial_footer(
                    ui,
                    theme,
                    &pal,
                    idx,
                    viewport_w,
                    grid_total_rows.saturating_sub(1),
                    visible_data_rows,
                    display.partial_rows.max(1),
                    false,
                );
                if clicked {
                    actions.push(Action::FoldToggle(idx));
                    ctx.request_repaint();
                }
            }
            // 复制 / 删除 / 折叠 / 设置：悬浮在表格右上角，只在活动编辑态（点击单元格后）显示。
            if !state.table_bar_hidden
                && let Some(head_cell) = edge_row_rects.first().and_then(|r| r.first()).copied()
            {
                let header_rect = egui::Rect::from_min_max(
                    egui::Pos2::new(viewport_left, head_cell.top()),
                    egui::Pos2::new(viewport_left + viewport_w, head_cell.bottom()),
                );
                let out = render::table_float_bar(
                    ui,
                    theme,
                    render::TableFloatParams {
                        idx,
                        folded: table_folded,
                        table_rect: header_rect,
                        header_rect,
                    },
                );
                if out.copy {
                    // 草稿里是 Markdown 行内源码；复制给 Excel / WPS 时先剥成可见纯文本。
                    let plain = table_draft_plain_grid(grid);
                    ctx.copy_text(render::table_tsv(&plain));
                    actions.push(render::Action::Notify(
                        "已复制表格内容（含表头）".to_string(),
                    ));
                }
                if out.delete {
                    // 交给 app 层弹确认窗，避免误点直接丢数据。
                    actions.push(render::Action::AskDeleteTable(idx));
                }
                if out.open_settings {
                    actions.push(render::Action::OpenTableSettings);
                }
                if out.export_csv {
                    actions.push(render::Action::TableExportCsv(idx));
                }
                if out.import_csv {
                    actions.push(render::Action::TableImportCsv(idx));
                }
                if out.export_image {
                    actions.push(render::Action::TableExportImage(idx));
                }
                if out.toggle_fold {
                    actions.push(render::Action::FoldToggle(idx));
                }
                if let Some(v) = out.set_hscroll_over_five {
                    actions.push(render::Action::SetTableHScroll(v));
                }
                if let Some(v) = out.set_fold_preview {
                    actions.push(render::Action::SetTableFoldPreview(v));
                }
                if let Some(n) = out.set_fold_rows {
                    actions.push(render::Action::SetTableFoldRows(n));
                }
                if let Some(v) = out.fold_all_tables {
                    actions.push(render::Action::FoldAllTables(v));
                }
                if let Some(msg) = out.notify {
                    actions.push(render::Action::Notify(msg));
                }
            }
            state.table_keyboard_focus = any_cell_focus;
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
        if let Some((r, c)) = op_origin {
            state.table_cell = Some((idx, r, c, 0));
        }
        focus_after_table_op(state, idx, op, rows_after, cols_after);
        // 结构操作把焦点送到折叠隐藏的行时，自动展开，避免光标落在看不见的格子里。
        if let Some((r, _)) = state.table_focus
            && table_folded
            && r > render::table_visible_data_rows_for(
                table_folded,
                &render::table_display(ctx),
                rows_after.saturating_sub(1),
            )
        {
            actions.push(Action::FoldToggle(idx));
            ctx.request_repaint();
        }
    }
    if edited {
        if let Some((_, grid, aligns)) = state.table_draft.as_ref() {
            table_edit_src = Some(table_source_with_widths(
                grid,
                aligns,
                &table_caption,
                source_weights.as_deref(),
            ));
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
