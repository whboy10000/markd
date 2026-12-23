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
        _ => return,
    };
    state.table_focus = Some((row, col));
    state.table_focus_select_all =
        matches!(op, TableOp::InsertRow(_) | TableOp::InsertCol(_));
    state.table_focus_caret = keep_caret.then_some(caret);
}

/// 对第 idx 块（表格）执行结构操作：解析块、改结构、重建源码写回。
pub fn apply_table_op(doc: &mut Document, idx: usize, op: TableOp) {
    use crate::ast::Block;
    let Some(Block::Table {
        head, rows, align, ..
    }) = doc.blocks.get(idx)
    else {
        return;
    };
    let head = head.clone();
    let rows = rows.clone();
    let mut align = align.clone();
    if let TableOp::Delete = op {
        doc.record();
        doc.edit_block(idx, "");
        return;
    }
    let mut grid: Vec<Vec<String>> =
        vec![head.iter().map(|c| crate::ast::inline_plain(c)).collect()];
    grid.extend(rows.iter().map(|r| {
        r.iter()
            .map(|c| crate::ast::inline_plain(c))
            .collect::<Vec<String>>()
    }));
    if !table_op_on_grid(&mut grid, &mut align, op) {
        return;
    }
    doc.record();
    doc.edit_block(idx, &table_source(&grid, &align));
}

/// 编辑态的单元格草稿里，硬换行存成真实 `\n`（所见即所得，TextEdit 才会断行）；
/// 写回 Markdown 时必须转回 `<br>`，否则裸换行会把表格行拆开。
pub fn cell_draft_to_source(cell: &str) -> String {
    cell.replace('\n', "<br>")
}

/// 从 Markdown 源码重建单元格草稿：`<br>` 等标签转成真实 `\n` 供编辑态显示。
pub fn cell_source_to_draft(cell: &str) -> String {
    // 渲染口径已由 inline_cell_source 统一成规范 `<br>`，这里只需反转
    cell.replace("<br>", "\n")
}

pub fn table_source(grid: &[Vec<String>], align: &[crate::ast::Align]) -> String {
    use crate::ast::Align;
    let cols = grid.iter().map(|r| r.len()).max().unwrap_or(0);
    let mut s = String::new();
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
    s.push('|');
    for c in 0..cols {
        s.push_str(match align.get(c).copied().unwrap_or(Align::Left) {
            Align::Left => " :--- |",
            Align::Center => " :---: |",
            Align::Right => " ---: |",
        });
    }
    for r in grid.iter().skip(1) {
        s.push('\n');
        s.push_str(&row(r));
    }
    s
}
