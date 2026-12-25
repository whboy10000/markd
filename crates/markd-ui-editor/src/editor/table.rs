//! 表格结构操作：行列增删与源码重建。

use super::*;

/// 由单元格内容还原出 Markdown 表格源码。
pub use markd_ui_shared::TableOp;

/// 对字符串网格执行表格结构操作，返回是否发生变化。
/// 行/列下标按「含表头」计：0 = 表头行，数据行从 1 起（grid[0] 即表头）。
pub fn table_op_on_grid(
    grid: &mut Vec<Vec<String>>,
    align: &mut Vec<crate::ast::Align>,
    op: TableOp,
) -> bool {
    use crate::ast::Align;
    // 列数必须按最宽的一行算：只取第一行会在表头短于数据行时把后面的
    // 列操作全部夹到同一位置。
    let cols = grid.iter().map(|r| r.len()).max().unwrap_or(0);
    match op {
        TableOp::InsertRow(r) => {
            // 在第 r 行下方插入：r=0（表头）→ 数据区最前；其余插到其后
            grid.insert((r + 1).min(grid.len()), vec![String::new(); cols.max(1)]);
            true
        }
        TableOp::DeleteRow(r) => {
            // 表头行不可删
            if r >= 1 && grid.len() > 1 {
                grid.remove(r.min(grid.len() - 1));
                true
            } else {
                false
            }
        }
        TableOp::InsertCol(c) => {
            let at = (c + 1).min(cols.max(1));
            for row in grid.iter_mut() {
                row.insert(at.min(row.len()), String::new());
            }
            align.insert(at.min(align.len()), Align::Left);
            true
        }
        TableOp::DeleteCol(c) => {
            if cols > 1 {
                let at = c.min(cols - 1);
                for row in grid.iter_mut() {
                    if at < row.len() {
                        row.remove(at);
                    }
                }
                if at < align.len() {
                    align.remove(at);
                }
                true
            } else {
                false
            }
        }
        TableOp::SetAlign(a) => {
            for al in align.iter_mut() {
                *al = a;
            }
            true
        }
        TableOp::SetAlignCol(c, a) => {
            if c < cols {
                while align.len() <= c {
                    align.push(Align::Left);
                }
                align[c] = a;
                true
            } else {
                false
            }
        }
        TableOp::ClearCell(r, c) => {
            if let Some(cell) = grid.get_mut(r).and_then(|row| row.get_mut(c))
                && !cell.is_empty()
            {
                cell.clear();
                true
            } else {
                false
            }
        }
        TableOp::Delete => false,
    }
}

/// 表格结构操作之后把光标交给新的目标格，四种增删都要处理。
///
/// 行/列下标按「含表头」计：
/// - 加行：落到刚插入的那一行（原位置下方）；
/// - 删行：落到顶上来的那一行（删最后一行时落到新的最后一行）；
/// - 加列：落到刚插入的那一列；
/// - 删列：落到顶上来的那一列。
///
/// 增删行保留列、增删列保留行；删除类操作尽量沿用格内光标位置（新格更短时
/// 由视图层 clamp），插入类操作的格子是空的，光标落在开头。
/// 不设聚焦请求的话，操作后没有任何单元格收到焦点，光标就凭空消失了。
pub fn focus_after_table_op(
    state: &mut EditorState,
    idx: usize,
    op: TableOp,
    rows_after: usize,
    cols_after: usize,
) {
    let rows_after = rows_after.max(1);
    let cols_after = cols_after.max(1);
    let Some((_, r, c, caret)) = state.table_cell.filter(|(b, _, _, _)| *b == idx) else {
        return;
    };
    let (row, col, keep_caret) = match op {
        TableOp::InsertRow(_) => ((r + 1).min(rows_after - 1), c, false),
        TableOp::DeleteRow(_) => (r.min(rows_after - 1), c, true),
        TableOp::InsertCol(_) => (r, (c + 1).min(cols_after - 1), false),
        TableOp::DeleteCol(_) => (r, c.min(cols_after - 1), true),
        TableOp::ClearCell(..) => (r.min(rows_after - 1), c.min(cols_after - 1), true),
        _ => return,
    };
    state.table_focus = Some((row, col));
    state.table_focus_select_all = matches!(op, TableOp::InsertRow(_) | TableOp::InsertCol(_));
    state.table_focus_caret = keep_caret.then_some(caret);
}

/// 对第 idx 块（表格）执行结构操作：解析块、改结构、重建源码写回。
pub fn apply_table_op(doc: &mut Document, idx: usize, op: TableOp) {
    use crate::ast::Block;
    let Some(Block::Table {
        caption,
        head,
        rows,
        align,
        source,
        ..
    }) = doc.blocks.get(idx)
    else {
        return;
    };
    let caption = caption.clone();
    let widths = crate::ast::table_width_weights(source.as_str());
    let head = head.clone();
    let rows = rows.clone();
    let mut align = align.clone();
    if let TableOp::Delete = op {
        doc.record();
        doc.edit_block(idx, "");
        return;
    }
    // 用整段行内 Markdown 序列化，保留单元格里的加粗/斜体/下划线/行内代码/链接
    // 等富文本格式；旧实现用 inline_plain 会把格式在结构操作时全部摊平。
    let mut grid: Vec<Vec<String>> = vec![
        head.iter()
            .map(|c| crate::export::inline_markdown(c))
            .collect(),
    ];
    grid.extend(rows.iter().map(|r| {
        r.iter()
            .map(|c| crate::export::inline_markdown(c))
            .collect::<Vec<String>>()
    }));
    if !table_op_on_grid(&mut grid, &mut align, op) {
        return;
    }
    doc.record();
    doc.edit_block(
        idx,
        &table_source_with_widths(&grid, &align, &caption, widths.as_deref()),
    );
}

/// 设置 / 修改 / 移除表格标题（空串即移除）。源码按 Pandoc table_captions
/// 写成表格上方的 `: 标题` 行，保留表格单元格现有行内格式。
pub fn set_table_caption(doc: &mut Document, idx: usize, caption: &str) -> bool {
    use crate::ast::Block;
    let Some(Block::Table {
        caption: old,
        head,
        rows,
        align,
        source,
        ..
    }) = doc.blocks.get(idx)
    else {
        return false;
    };
    let widths = crate::ast::table_width_weights(source.as_str());
    let next = crate::ast::normalize_table_caption(caption);
    if next == *old {
        return false;
    }
    let align = align.clone();
    let mut grid: Vec<Vec<String>> = vec![
        head.iter()
            .map(|c| crate::export::inline_markdown(c))
            .collect(),
    ];
    grid.extend(rows.iter().map(|r| {
        r.iter()
            .map(|c| crate::export::inline_markdown(c))
            .collect::<Vec<String>>()
    }));
    let src = table_source_with_widths(&grid, &align, &next, widths.as_deref());
    doc.record();
    doc.edit_block(idx, &src);
    true
}

/// 拖拽分隔线调整列宽后写回文档：把像素列宽编码进 GFM 分隔行的连字符数量。
/// 返回是否产生真实变化（用于撤销栈去重）。
pub fn apply_table_column_widths(doc: &mut Document, idx: usize, widths: &[f32]) -> bool {
    use crate::ast::Block;
    let Some(Block::Table {
        caption,
        head,
        rows,
        align,
        ..
    }) = doc.blocks.get(idx)
    else {
        return false;
    };
    let cols = head
        .len()
        .max(rows.iter().map(|r| r.len()).max().unwrap_or(0))
        .max(1);
    if widths.len() != cols {
        return false;
    }
    let caption = caption.clone();
    let align = align.clone();
    let mut grid: Vec<Vec<String>> = vec![
        head.iter()
            .map(|c| crate::export::inline_markdown(c))
            .collect(),
    ];
    grid.extend(rows.iter().map(|r| {
        r.iter()
            .map(|c| crate::export::inline_markdown(c))
            .collect::<Vec<String>>()
    }));
    let src = table_source_with_widths(&grid, &align, &caption, Some(widths));
    if src == doc.blocks[idx].source() {
        return false;
    }
    doc.record();
    doc.edit_block(idx, &src);
    true
}

/// 对表格执行一个操作，并同时兼容「活动表格草稿」与「静止态文档块」：
/// - 活动表格正在编辑时直接改 `table_draft` 并标记 `table_draft_dirty`，
///   否则下一次单元格按键会用旧草稿把右键/悬浮操作盖掉；
/// - 静止态则走 [`apply_table_op`] 重写文档源码。
///
/// `origin` 是触发操作的单元格（右键格 / 悬浮加号所在行/列），用于把焦点
/// 送到操作后的目标格；不传时沿用当前 `table_cell`。
/// 返回是否真的改动了表格。
pub fn apply_table_op_live(
    state: &mut EditorState,
    doc: &mut Document,
    idx: usize,
    op: TableOp,
    origin: Option<(usize, usize)>,
) -> bool {
    let draft_active = matches!(&state.table_draft, Some((i, _, _)) if *i == idx);
    if draft_active {
        let Some((_, grid, aligns)) = state.table_draft.as_mut() else {
            return false;
        };
        if !table_op_on_grid(grid, aligns, op) {
            return false;
        }
        let rows_after = grid.len().max(1);
        let cols_after = grid.iter().map(|r| r.len()).max().unwrap_or(1).max(1);
        state.table_draft_dirty = true;
        let origin = origin
            .or_else(|| {
                state
                    .table_cell
                    .filter(|(b, _, _, _)| *b == idx)
                    .map(|(_, r, c, _)| (r, c))
            })
            .unwrap_or((0, 0));
        if let TableOp::ClearCell(r, c) = op {
            let r = r.min(rows_after - 1);
            let c = c.min(cols_after - 1);
            state.table_cell = Some((idx, r, c, 0));
            state.table_focus = Some((r, c));
            state.table_focus_select_all = false;
            state.table_focus_caret = Some(0);
            return true;
        }
        if !matches!(op, TableOp::SetAlign(_) | TableOp::SetAlignCol(_, _)) {
            let (r, c) = (origin.0.min(rows_after - 1), origin.1.min(cols_after - 1));
            state.table_cell = Some((idx, r, c, 0));
            focus_after_table_op(state, idx, op, rows_after, cols_after);
            if let Some((fr, fc)) = state.table_focus {
                state.table_cell = Some((idx, fr, fc, 0));
            }
        }
        return true;
    }

    let (rows_before, cols_before) = match doc.blocks.get(idx) {
        Some(crate::ast::Block::Table { head, rows, .. }) => (
            1 + rows.len(),
            head.len()
                .max(rows.iter().map(|r| r.len()).max().unwrap_or(0)),
        ),
        _ => return false,
    };
    let allowed = match op {
        TableOp::InsertRow(_) | TableOp::InsertCol(_) => rows_before > 0 && cols_before > 0,
        TableOp::DeleteRow(r) => r >= 1 && rows_before > 1,
        TableOp::DeleteCol(c) => cols_before > 1 && c < cols_before,
        TableOp::SetAlign(_) => rows_before > 0,
        TableOp::SetAlignCol(c, _) => c < cols_before,
        TableOp::ClearCell(r, c) => r < rows_before && c < cols_before,
        TableOp::Delete => rows_before > 0,
    };
    if !allowed {
        return false;
    }
    if let Some((r, c)) = origin {
        state.table_cell = Some((
            idx,
            r.min(rows_before.saturating_sub(1)),
            c.min(cols_before.saturating_sub(1)),
            0,
        ));
    }
    let rows_after = match op {
        TableOp::InsertRow(_) => rows_before + 1,
        TableOp::DeleteRow(_) => rows_before.saturating_sub(1).max(1),
        TableOp::Delete => 0,
        _ => rows_before,
    };
    let cols_after = match op {
        TableOp::InsertCol(_) => cols_before + 1,
        TableOp::DeleteCol(_) => cols_before.saturating_sub(1).max(1),
        TableOp::Delete => 0,
        _ => cols_before,
    };
    apply_table_op(doc, idx, op);
    if let TableOp::ClearCell(r, c) = op {
        let r = r.min(rows_after.saturating_sub(1));
        let c = c.min(cols_after.saturating_sub(1));
        state.table_cell = Some((idx, r, c, 0));
        state.table_focus = Some((r, c));
        state.table_focus_select_all = false;
        state.table_focus_caret = Some(0);
        return true;
    }
    if matches!(
        op,
        TableOp::InsertRow(_)
            | TableOp::InsertCol(_)
            | TableOp::DeleteRow(_)
            | TableOp::DeleteCol(_)
    ) {
        focus_after_table_op(state, idx, op, rows_after, cols_after);
        if let Some((fr, fc)) = state.table_focus {
            state.table_cell = Some((idx, fr, fc, 0));
        }
    }
    true
}

/// 编辑态的单元格草稿里，硬换行存成真实 `\n`（所见即所得，TextEdit 才会断行）；
/// 写回 Markdown 时必须转回 `<br>`，否则裸换行会把表格行拆开。
pub fn cell_draft_to_source(cell: &str) -> String {
    let normalized = cell.replace("\r\n", "\n").replace('\r', "\n");
    // 裸竖线会把 Markdown 表格的一行劈成多列；统一转义成 `\|`（已转义的不重复加）。
    escape_table_pipes(&normalized.replace('\n', "<br>"))
}

/// 从 Markdown 源码重建单元格草稿：`<br>` 等标签转成真实 `\n` 供编辑态显示。
pub fn cell_source_to_draft(cell: &str) -> String {
    // 渲染口径已由 inline_cell_source 统一成规范 `<br>`，这里只需反转
    cell.replace("<br>", "\n")
}

pub fn table_source(grid: &[Vec<String>], align: &[crate::ast::Align]) -> String {
    table_source_with_caption(grid, align, "")
}

/// 带可选标题的表格源码：标题非空时在表格上方写 Pandoc 兼容的 `: 标题` 行。
pub fn table_source_with_caption(
    grid: &[Vec<String>],
    align: &[crate::ast::Align],
    caption: &str,
) -> String {
    table_source_with_widths(grid, align, caption, None)
}

/// 把用户拖拽得到的像素列宽编码进 Markdown 分隔行的连字符数量：
/// 每 8px 一个 `-`（至少 3 个），颜色/对齐标记不变。这样源码仍是标准 GFM 表格，
/// 我们的解析侧按连字符比例还原列宽，其它 Markdown 渲染器也能正常识别对齐。
fn table_separator_dashes(width: f32) -> usize {
    (width / 8.0).round().clamp(3.0, 200.0) as usize
}

/// 带可选标题与列宽的表格源码；`widths` 非空且长度与列数一致时写进分隔行。
pub fn table_source_with_widths(
    grid: &[Vec<String>],
    align: &[crate::ast::Align],
    caption: &str,
    widths: Option<&[f32]>,
) -> String {
    use crate::ast::Align;
    let cols = grid.iter().map(|r| r.len()).max().unwrap_or(0);
    let mut s = String::new();
    let cap = crate::ast::normalize_table_caption(caption);
    if !cap.is_empty() {
        s.push_str(": ");
        s.push_str(&cap);
        s.push_str("\n\n");
    }
    let row = |cells: &Vec<String>| {
        let mut line = String::from("|");
        for c in 0..cols {
            line.push(' ');
            line.push_str(
                &cells
                    .get(c)
                    .map(|x| cell_draft_to_source(x))
                    .unwrap_or_default(),
            );
            line.push_str(" |");
        }
        line
    };
    if let Some(head) = grid.first() {
        s.push_str(&row(head));
        s.push('\n');
    }
    let custom_dashes: Option<Vec<usize>> = widths
        .filter(|w| w.len() == cols)
        .map(|w| w.iter().map(|x| table_separator_dashes(*x)).collect());
    s.push('|');
    for c in 0..cols {
        let n = custom_dashes
            .as_ref()
            .and_then(|d| d.get(c).copied())
            .unwrap_or(3);
        let dashes = "-".repeat(n);
        match align.get(c).copied().unwrap_or(Align::Left) {
            Align::Left => {
                s.push_str(" :");
                s.push_str(&dashes);
                s.push_str(" |");
            }
            Align::Center => {
                s.push_str(" :");
                s.push_str(&dashes);
                s.push_str(": |");
            }
            Align::Right => {
                s.push(' ');
                s.push_str(&dashes);
                s.push_str(": |");
            }
        }
    }
    for r in grid.iter().skip(1) {
        s.push('\n');
        s.push_str(&row(r));
    }
    s
}

// ---------------------------------------------------------------- 单元格富文本

/// 单元格内文字在草稿里的选区：`((块下标, 行, 列, 起, 止), 选中的文字)`。
/// 无选区（只有光标）时区间起止相同、文字为空，仍返回目标供链接弹窗使用。
pub fn table_cell_link_context(
    state: &EditorState,
) -> Option<((usize, usize, usize, usize, usize), String)> {
    let (idx, grid, _) = state.table_draft.as_ref()?;
    let (bi, row, col, a, z) = state.table_text_sel.filter(|s| s.0 == *idx).or_else(|| {
        state
            .table_cell
            .filter(|(b, _, _, _)| b == idx)
            .map(|(b, r, c, caret)| (b, r, c, caret, caret))
    })?;
    let cell = grid.get(row)?.get(col)?;
    let len = cell.chars().count();
    let (a, z) = (a.min(len), z.min(len));
    let (lo, hi) = if a <= z { (a, z) } else { (z, a) };
    let text: String = cell.chars().skip(lo).take(hi - lo).collect();
    Some(((bi, row, col, lo, hi), text))
}

/// 用一对行内标记包裹单元格里的选区（或整格），再次执行同一操作则取消。
/// 与正文 `editor::wrap` 同口径：** / `<em>` / ~~ / `<u>` / `==` / 反引号。
pub fn table_cell_wrap(
    state: &mut EditorState,
    open: &str,
    close: &str,
    whole_block: bool,
    replace_marker: Option<&str>,
) -> bool {
    if open.is_empty() && close.is_empty() {
        // 目前单元格里没有专门的「清除颜色」入口，保持原样不误改。
        let _ = (whole_block, replace_marker);
        return false;
    }
    let idx = state.active;
    let Some((dbi, _, _)) = state.table_draft.as_ref() else {
        return false;
    };
    if *dbi != idx {
        return false;
    }
    let (row, col, a, z) = if let Some((_, r, c, a, z)) = state.table_text_sel {
        (r, c, a, z)
    } else if let Some((_, r, c, caret)) = state.table_cell {
        (r, c, caret, caret)
    } else {
        return false;
    };
    let open_c = open.chars().count();
    let close_c = close.chars().count();
    let open_chars: Vec<char> = open.chars().collect();
    let close_chars: Vec<char> = close.chars().collect();
    let Some((_, grid, _)) = state.table_draft.as_mut() else {
        return false;
    };
    let Some(cell) = grid.get_mut(row).and_then(|r| r.get_mut(col)) else {
        return false;
    };
    let chars: Vec<char> = cell.chars().collect();
    let len = chars.len();
    let (mut a, mut z) = (a.min(len), z.min(len));
    if a > z {
        std::mem::swap(&mut a, &mut z);
    }
    if a == z {
        if !whole_block {
            // 光标处插一对空标记，光标落中间，接着输入就是带格式的文字。
            let mut out: String = chars[..a].iter().collect();
            out.push_str(open);
            out.push_str(close);
            out.extend(chars[a..].iter());
            *cell = out;
            let at = a + open_c;
            state.table_text_sel = Some((idx, row, col, at, at));
            state.table_cell = Some((idx, row, col, at));
            state.table_focus = Some((row, col));
            state.table_focus_range = Some((at, at));
            state.table_focus_select_all = false;
            state.table_focus_caret = None;
            state.table_draft_dirty = true;
            return true;
        }
        if len == 0 {
            return false;
        }
        a = 0;
        z = len;
    }
    let seg: String = chars[a..z].iter().collect();
    let includes_markers =
        z >= a + open_c + close_c && seg.starts_with(open) && seg.ends_with(close);
    let surrounded = a >= open_c
        && z + close_c <= len
        && chars[a - open_c..a] == open_chars[..]
        && chars[z..z + close_c] == close_chars[..];
    let whole_matches = a == 0
        && z == len
        && len >= open_c + close_c
        && cell.starts_with(open)
        && cell.ends_with(close);

    let (new_chars, new_a, new_z) = if includes_markers {
        // 选区连标记一起选中：剥掉首尾标记。
        let mut out: Vec<char> = Vec::with_capacity(len - open_c - close_c);
        out.extend_from_slice(&chars[..a]);
        out.extend_from_slice(&chars[a + open_c..z - close_c]);
        out.extend_from_slice(&chars[z..]);
        (out, a, z - open_c - close_c)
    } else if surrounded {
        // 选区只是中间文字、外层紧贴同款标记：把标记一起剥掉（WPS 式开关）。
        let mut out: Vec<char> = Vec::with_capacity(len - open_c - close_c);
        out.extend_from_slice(&chars[..a - open_c]);
        out.extend_from_slice(&chars[a..z]);
        out.extend_from_slice(&chars[z + close_c..]);
        (out, a - open_c, z - open_c)
    } else if whole_matches {
        let mut out: Vec<char> = Vec::with_capacity(len - open_c - close_c);
        out.extend_from_slice(&chars[open_c..len - close_c]);
        (out, 0, len - open_c - close_c)
    } else {
        let mut out: Vec<char> = Vec::with_capacity(len + open_c + close_c);
        out.extend_from_slice(&chars[..a]);
        out.extend_from_slice(&open_chars);
        out.extend_from_slice(&chars[a..z]);
        out.extend_from_slice(&close_chars);
        out.extend_from_slice(&chars[z..]);
        (out, a + open_c, z + open_c)
    };
    *cell = new_chars.into_iter().collect();
    let na = new_a;
    let nz = new_z;
    state.table_text_sel = Some((idx, row, col, na, nz));
    state.table_cell = Some((idx, row, col, na));
    state.table_focus = Some((row, col));
    state.table_focus_range = Some((na, nz));
    state.table_focus_select_all = false;
    state.table_focus_caret = None;
    state.table_draft_dirty = true;
    true
}

/// 链接弹窗确认：把选中的单元格文字（或光标处）写成 `[文字](URL)`。
pub fn table_cell_insert_link(
    state: &mut EditorState,
    target: (usize, usize, usize, usize, usize),
    label: &str,
    url: &str,
) -> bool {
    let (idx, row, col, a, z) = target;
    let Some((dbi, grid, _)) = state.table_draft.as_mut() else {
        return false;
    };
    if *dbi != idx {
        return false;
    }
    let Some(cell) = grid.get_mut(row).and_then(|r| r.get_mut(col)) else {
        return false;
    };
    let chars: Vec<char> = cell.chars().collect();
    let len = chars.len();
    let (mut a, mut z) = (a.min(len), z.min(len));
    if a > z {
        std::mem::swap(&mut a, &mut z);
    }
    let selected: String = chars[a..z].iter().collect();
    let text = if label.trim().is_empty() {
        if selected.trim().is_empty() {
            url.to_string()
        } else {
            selected.clone()
        }
    } else {
        label.to_string()
    };
    let link = format!("[{text}]({url})");
    let mut out: String = chars[..a].iter().collect();
    out.push_str(&link);
    out.extend(chars[z..].iter());
    *cell = out;
    let end = a + link.chars().count();
    state.table_text_sel = Some((idx, row, col, a, end));
    state.table_cell = Some((idx, row, col, end));
    state.table_focus = Some((row, col));
    state.table_focus_range = Some((a, end));
    state.table_focus_select_all = false;
    state.table_focus_caret = None;
    state.table_draft_dirty = true;
    true
}

// ---------------------------------------------------------------- 快捷键加行列

/// `Ctrl/Cmd+Enter`：在表格末尾追加一行，并聚焦新行的当前列。
pub fn table_append_row(state: &mut EditorState, idx: usize) -> bool {
    let Some((dbi, grid, _)) = state.table_draft.as_mut() else {
        return false;
    };
    if *dbi != idx {
        return false;
    }
    let cols = grid.iter().map(|r| r.len()).max().unwrap_or(1).max(1);
    let cur = state
        .table_cell
        .filter(|(b, _, _, _)| *b == idx)
        .map(|(_, r, c, _)| (r.min(grid.len().saturating_sub(1)), c.min(cols - 1)))
        .unwrap_or((0, 0));
    grid.push(vec![String::new(); cols]);
    let new_row = grid.len() - 1;
    state.table_focus = Some((new_row, cur.1));
    state.table_cell = Some((idx, new_row, cur.1, 0));
    state.table_focus_select_all = true;
    state.table_focus_range = None;
    state.table_focus_caret = None;
    state.table_text_sel = None;
    state.table_dirty_after_structure();
    true
}

/// `Ctrl/Cmd+Shift+Enter`：在表格末尾追加一列，并聚焦新列的当前行。
pub fn table_append_col(state: &mut EditorState, idx: usize) -> bool {
    let Some((dbi, grid, aligns)) = state.table_draft.as_mut() else {
        return false;
    };
    if *dbi != idx {
        return false;
    }
    let cur = state
        .table_cell
        .filter(|(b, _, _, _)| *b == idx)
        .map(|(_, r, _c, _)| r.min(grid.len().saturating_sub(1)))
        .unwrap_or(0);
    let new_col = grid.iter().map(|r| r.len()).max().unwrap_or(0);
    for row in grid.iter_mut() {
        while row.len() < new_col + 1 {
            row.push(String::new());
        }
    }
    while aligns.len() < new_col + 1 {
        aligns.push(crate::ast::Align::Left);
    }
    state.table_focus = Some((cur, new_col));
    state.table_cell = Some((idx, cur, new_col, 0));
    state.table_focus_select_all = true;
    state.table_focus_range = None;
    state.table_focus_caret = None;
    state.table_text_sel = None;
    state.table_dirty_after_structure();
    true
}

impl EditorState {
    fn table_dirty_after_structure(&mut self) {
        self.table_draft_dirty = true;
    }
}

// ---------------------------------------------------------------- CSV / TSV 互通

/// 转义 Markdown 表格单元格里的竖线（已转义的不重复加反斜杠）。
fn escape_table_pipes(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut escaped = false;
    for ch in s.chars() {
        if escaped {
            out.push(ch);
            escaped = false;
        } else if ch == '\\' {
            out.push(ch);
            escaped = true;
        } else if ch == '|' {
            out.push_str("\\|");
        } else {
            out.push(ch);
        }
    }
    out
}

/// 来自剪贴板/CSV 的纯文本 → 单元格草稿：保留换行为草稿的 `\n`，只转义竖线。
pub fn plain_cell_to_draft(s: &str) -> String {
    let normalized = s
        .replace("\r\n", "\n")
        .replace('\r', "\n")
        .trim_matches('\u{feff}')
        .to_string();
    escape_table_pipes(&normalized)
}

/// 单个 CSV 字段编码：含逗号、引号、换行时用双引号包起来，内部引号翻倍。
pub fn csv_field(s: &str) -> String {
    if s.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

/// 把网格按 RFC 4180 编码成 CSV 文本（不含 BOM；写文件时由调用方决定加不加）。
pub fn table_to_csv(rows: &[Vec<String>]) -> String {
    rows.iter()
        .map(|row| {
            row.iter()
                .map(|c| csv_field(c))
                .collect::<Vec<_>>()
                .join(",")
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// 通用分隔文本解析（CSV / TSV）：支持双引号包裹、`""` 转义、引号内换行、
/// CRLF/LF、UTF-8 BOM。返回的每行列数可能不同，由调用方补齐。
pub fn parse_delimited(text: &str, delim: char) -> Vec<Vec<String>> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut row: Vec<String> = Vec::new();
    let mut field = String::new();
    let mut in_quotes = false;
    let mut chars = text.chars().peekable();
    let mut field_started = false;
    while let Some(ch) = chars.next() {
        if in_quotes {
            if ch == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    field.push('"');
                } else {
                    in_quotes = false;
                }
            } else {
                field.push(ch);
            }
            continue;
        }
        match ch {
            '"' if !field_started && field.is_empty() => {
                in_quotes = true;
                field_started = true;
            }
            c if c == delim => {
                row.push(std::mem::take(&mut field));
                field_started = false;
            }
            '\r' => {
                if chars.peek() == Some(&'\n') {
                    chars.next();
                }
                row.push(std::mem::take(&mut field));
                rows.push(std::mem::take(&mut row));
                field_started = false;
            }
            '\n' => {
                row.push(std::mem::take(&mut field));
                rows.push(std::mem::take(&mut row));
                field_started = false;
            }
            c => {
                field.push(c);
                field_started = true;
            }
        }
    }
    if field_started || !field.is_empty() || !row.is_empty() {
        row.push(field);
        rows.push(row);
    }
    // 末尾空行（表格软件复制时常带一个换行）去掉。
    while rows
        .last()
        .is_some_and(|r| r.len() <= 1 && r.first().is_none_or(|c| c.is_empty()))
    {
        rows.pop();
    }
    rows
}

pub fn parse_csv(text: &str) -> Vec<Vec<String>> {
    parse_delimited(text, ',')
}

pub fn parse_tsv(text: &str) -> Vec<Vec<String>> {
    parse_delimited(text, '\t')
}

/// 把 CSV / TSV 的二维文本规范成等宽网格（缺的列补空串）。
fn normalize_grid(mut rows: Vec<Vec<String>>) -> Vec<Vec<String>> {
    while rows
        .last()
        .is_some_and(|r| r.iter().all(|c| c.trim().is_empty()))
    {
        rows.pop();
    }
    let cols = rows.iter().map(|r| r.len()).max().unwrap_or(0);
    for row in rows.iter_mut() {
        row.resize(cols, String::new());
    }
    rows
}

/// TSV 是否像从 Excel / WPS 复制出来的多单元格表格：至少包含一个制表符。
pub fn looks_like_tsv(text: &str) -> bool {
    text.contains('\t') && !text.trim().is_empty()
}

/// 从剪贴板 TSV 文本生成标准 Markdown 表格源码；不像 TSV 时返回 None。
pub fn tsv_to_markdown_table(text: &str) -> Option<String> {
    if !looks_like_tsv(text) {
        return None;
    }
    let rows = normalize_grid(parse_tsv(text));
    if rows.is_empty() || rows.iter().all(|r| r.iter().all(|c| c.trim().is_empty())) {
        return None;
    }
    let cols = rows[0].len().max(1);
    let grid: Vec<Vec<String>> = rows
        .iter()
        .map(|r| {
            (0..cols)
                .map(|c| plain_cell_to_draft(r.get(c).map(String::as_str).unwrap_or("")))
                .collect()
        })
        .collect();
    let align = vec![crate::ast::Align::Left; cols];
    Some(table_source(&grid, &align))
}

/// CSV 文本 → Markdown 表格源码（导入 CSV 用）。
pub fn csv_to_markdown_table(text: &str) -> Option<String> {
    let rows = normalize_grid(parse_csv(text));
    if rows.is_empty() || rows.iter().all(|r| r.iter().all(|c| c.trim().is_empty())) {
        return None;
    }
    let cols = rows[0].len().max(1);
    let grid: Vec<Vec<String>> = rows
        .iter()
        .map(|r| {
            (0..cols)
                .map(|c| plain_cell_to_draft(r.get(c).map(String::as_str).unwrap_or("")))
                .collect()
        })
        .collect();
    let align = vec![crate::ast::Align::Left; cols];
    Some(table_source(&grid, &align))
}

/// 把剪贴板 TSV 粘贴到活动表格的某个单元格：从该格起向右下铺开，行列不够
/// 就自动扩展，表头与已有内容保持不动。
pub fn paste_tsv_into_table(
    state: &mut EditorState,
    idx: usize,
    at: (usize, usize),
    text: &str,
) -> bool {
    let rows = normalize_grid(parse_tsv(text));
    if rows.is_empty() {
        return false;
    }
    let Some((dbi, grid, aligns)) = state.table_draft.as_mut() else {
        return false;
    };
    if *dbi != idx {
        return false;
    }
    let paste_rows = rows.len();
    let paste_cols = rows[0].len();
    let need_rows = at.0 + paste_rows;
    let cols_now = grid.iter().map(|r| r.len()).max().unwrap_or(1).max(1);
    while grid.len() < need_rows {
        grid.push(vec![String::new(); cols_now]);
    }
    let need_cols = (at.1 + paste_cols).max(cols_now);
    for row in grid.iter_mut() {
        while row.len() < need_cols {
            row.push(String::new());
        }
    }
    while aligns.len() < need_cols {
        aligns.push(crate::ast::Align::Left);
    }
    for (dr, row) in rows.iter().enumerate() {
        for (dc, val) in row.iter().enumerate() {
            let r = at.0 + dr;
            let c = at.1 + dc;
            if let Some(cell) = grid.get_mut(r).and_then(|row| row.get_mut(c)) {
                *cell = plain_cell_to_draft(val);
            }
        }
    }
    state.table_focus = Some(at);
    state.table_cell = Some((idx, at.0, at.1, 0));
    state.table_focus_select_all = false;
    state.table_focus_range = None;
    state.table_focus_caret = Some(0);
    state.table_text_sel = None;
    state.table_draft_dirty = true;
    true
}

/// 草稿网格转可见纯文本网格：TSV / CSV 导出前剥掉 `**`、`<u>`、链接语法等
/// 行内标记，Excel / WPS 里看到的是用户看到的文字。
pub fn table_draft_plain_grid(grid: &[Vec<String>]) -> Vec<Vec<String>> {
    grid.iter()
        .map(|row| {
            row.iter()
                .map(|cell| {
                    let src = cell_draft_to_source(cell);
                    let inlines = crate::ast::parse_inline(&src);
                    crate::ast::inline_plain(&inlines)
                })
                .collect()
        })
        .collect()
}

/// 从文档里的表格块取出可见纯文本网格（渲染态表格的复制 / CSV 导出用）。
pub fn table_block_plain_grid(block: &Block) -> Option<Vec<Vec<String>>> {
    let Block::Table { head, rows, .. } = block else {
        return None;
    };
    let mut grid: Vec<Vec<String>> = Vec::new();
    grid.push(
        head.iter()
            .map(|c| crate::ast::inline_plain(c).trim().to_string())
            .collect(),
    );
    for row in rows {
        grid.push(
            row.iter()
                .map(|c| crate::ast::inline_plain(c).trim().to_string())
                .collect(),
        );
    }
    Some(grid)
}
