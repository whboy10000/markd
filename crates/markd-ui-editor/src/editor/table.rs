//! 表格结构操作：与编辑器状态机耦合的部分。
//!
//! 纯数据操作（行列增删、源码重建、CSV/TSV 解析）已抽取到
//! `markd-ui-table::ops`，这里通过 `pub use` 保持原有调用路径不变，
//! 仅保留需要读写 `EditorState` 的草稿/选区/焦点逻辑。

use super::*;
pub use markd_ui_table::ops::*;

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

/// 对表格执行一个操作，并同时兼容「活动表格草稿」与「静止态文档块」：
/// - 活动表格正在编辑时直接改 `table_draft` 并标记 `table_draft_dirty`，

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
