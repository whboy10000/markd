//! 代码块编辑态的 Tab / Shift+Tab 缩进。
//!
//! 以字符（不是字节）为下标，和 egui TextEdit 的光标/选区口径一致：
//! - Tab 无选区：在光标处插入 `width` 个空格；
//! - Tab 有选区：选区覆盖的每一行行首补 `width` 个空格（空行跳过），
//!   选区跟着原文字平移，缩进后仍保持同一段代码被选中；
//! - Shift+Tab：选区覆盖的每一行去掉最多 `width` 个前导空格（或一个前导制表符），
//!   无选区时只处理光标所在行；光标/选区落在被删掉的缩进里时收拢到行首。

/// 代码块一次缩进固定 4 个空格（与参考网页一致，不跟随列表缩进宽度）。
pub(crate) const CODE_INDENT_WIDTH: usize = 4;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CodeIndentResult {
    pub text: String,
    /// 规范化后的选区 `(start, end)`；无选区为 `None`。
    pub selection: Option<(usize, usize)>,
    /// 无选区时的光标下标（有选区时为 `selection.0`）。
    pub cursor: usize,
    pub changed: bool,
}

#[derive(Clone, Copy)]
struct Line {
    start: usize,
    end: usize,
}

/// 对代码文本执行一次缩进 / 反缩进。
pub(crate) fn code_indent_edit(
    text: &str,
    selection: Option<(usize, usize)>,
    cursor: usize,
    outdent: bool,
    width: usize,
) -> CodeIndentResult {
    let width = width.max(1);
    let chars: Vec<char> = text.chars().collect();
    let len = chars.len();

    let mut lines: Vec<Line> = Vec::new();
    let mut start = 0usize;
    for (i, &ch) in chars.iter().enumerate() {
        if ch == '\n' {
            lines.push(Line { start, end: i });
            start = i + 1;
        }
    }
    lines.push(Line { start, end: len });

    let sel = selection
        .map(|(a, b)| (a.min(len), b.min(len)))
        .map(|(a, b)| (a.min(b), a.max(b)))
        .filter(|(a, b)| a < b);

    // 无选区 + Tab：直接在光标处插入 4 个空格，不动其它行。
    if sel.is_none() && !outdent {
        let pos = cursor.min(len);
        let mut out = Vec::with_capacity(len + width);
        out.extend_from_slice(&chars[..pos]);
        out.extend(std::iter::repeat_n(' ', width));
        out.extend_from_slice(&chars[pos..]);
        return CodeIndentResult {
            text: out.into_iter().collect(),
            selection: None,
            cursor: pos + width,
            changed: true,
        };
    }

    // 哪些行要改：有选区时按选区覆盖的行；无选区时只有光标行。
    let (start_line, end_line) = match sel {
        Some((a, b)) => {
            let sl = line_of(&lines, a);
            let mut el = line_of(&lines, b);
            // 选区终点正好落在下一行行首（例如整行选中含换行符）时，
            // 下一行不算被选中，不参与缩进。
            if el > sl && b == lines[el].start {
                el -= 1;
            }
            (sl, el)
        }
        None => {
            let l = line_of(&lines, cursor.min(len));
            (l, l)
        }
    };

    let mut deltas: Vec<isize> = vec![0; lines.len()];
    // 反缩进时每行原始正文起点（被删缩进之后的位置），用于把落在缩进里的光标/选区收拢到行首。
    let mut cut_starts: Vec<Option<usize>> = vec![None; lines.len()];
    let mut out: Vec<char> = Vec::with_capacity(len + (end_line - start_line + 1) * width);
    let mut idx = 0usize;
    let mut any_changed = false;

    for (i, line) in lines.iter().enumerate() {
        // 先拷贝行首之前的分隔换行符。
        while idx < line.start {
            out.push(chars[idx]);
            idx += 1;
        }
        let affected = i >= start_line && i <= end_line;
        let mut content_start = line.start;
        if affected {
            if outdent {
                let mut end = line.start;
                if end < line.end && chars[end] == '\t' {
                    end += 1;
                } else {
                    while end < line.end && end - line.start < width && chars[end] == ' ' {
                        end += 1;
                    }
                }
                if end > line.start {
                    deltas[i] = -((end - line.start) as isize);
                    cut_starts[i] = Some(end);
                    content_start = end;
                    any_changed = true;
                }
            } else if line.start < line.end {
                // 选区缩进跳过空行，避免给空行平白加一串尾随空格。
                out.extend(std::iter::repeat_n(' ', width));
                deltas[i] = width as isize;
                any_changed = true;
            }
        }
        for &ch in &chars[content_start..line.end] {
            out.push(ch);
        }
        idx = line.end;
        if idx < len && chars[idx] == '\n' {
            out.push('\n');
            idx += 1;
        }
    }

    if !any_changed {
        return CodeIndentResult {
            text: text.to_string(),
            selection: sel,
            cursor: cursor.min(len),
            changed: false,
        };
    }

    let map_pos = |p: usize| -> usize {
        let li = line_of(&lines, p.min(len));
        let prior: isize = deltas[..li].iter().sum();
        let own = deltas[li];
        let mapped = if own < 0 && cut_starts[li].is_some_and(|cut| p < cut) {
            // 落在被删掉的缩进里：收拢到新的行首。
            lines[li].start as isize + prior
        } else {
            p as isize + prior + own
        };
        mapped.clamp(0, out.len() as isize) as usize
    };

    match sel {
        Some((a, b)) => {
            let na = map_pos(a);
            let nb = map_pos(b);
            let (na, nb) = (na.min(nb), na.max(nb));
            CodeIndentResult {
                text: out.into_iter().collect(),
                selection: (na < nb).then_some((na, nb)),
                cursor: na,
                changed: true,
            }
        }
        None => {
            let nc = map_pos(cursor.min(len));
            CodeIndentResult {
                text: out.into_iter().collect(),
                selection: None,
                cursor: nc,
                changed: true,
            }
        }
    }
}

/// 字符下标所在行：位置落在行尾（换行符前）仍归当前行，落在下一行首才归下一行。
fn line_of(lines: &[Line], pos: usize) -> usize {
    for (i, line) in lines.iter().enumerate() {
        if pos <= line.end {
            return i;
        }
    }
    lines.len().saturating_sub(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn indent(text: &str, sel: Option<(usize, usize)>, cursor: usize) -> CodeIndentResult {
        code_indent_edit(text, sel, cursor, false, CODE_INDENT_WIDTH)
    }

    fn outdent(text: &str, sel: Option<(usize, usize)>, cursor: usize) -> CodeIndentResult {
        code_indent_edit(text, sel, cursor, true, CODE_INDENT_WIDTH)
    }

    #[test]
    fn tab_without_selection_inserts_four_spaces_at_caret() {
        let r = indent("let x = 1;", None, 0);
        assert_eq!(r.text, "    let x = 1;");
        assert_eq!(r.cursor, 4);
        assert_eq!(r.selection, None);

        // 在行中间按 Tab 也是插入 4 个空格，而不是把整行重排
        let r = indent("ab", None, 1);
        assert_eq!(r.text, "a    b");
        assert_eq!(r.cursor, 5);
    }

    #[test]
    fn tab_with_selection_indents_each_covered_line_and_keeps_selection() {
        // "aa\nbb\ncc" 中选中 "aa\nbb"（0..5）
        let r = indent("aa\nbb\ncc", Some((0, 5)), 0);
        assert_eq!(r.text, "    aa\n    bb\ncc");
        assert_eq!(r.selection, Some((4, 13)));

        // 选区终点落在下一行行首（含换行）时不缩进下一行
        let r = indent("aa\nbb\ncc", Some((0, 6)), 0);
        assert_eq!(r.text, "    aa\n    bb\ncc");
        assert_eq!(r.selection, Some((4, 14)));

        // 从中间开始选、只覆盖部分行时，该行仍整行缩进
        let r = indent("aa\nbb\ncc", Some((1, 4)), 0);
        assert_eq!(r.text, "    aa\n    bb\ncc");
        assert_eq!(r.selection, Some((5, 12)));
    }

    #[test]
    fn shift_tab_with_selection_outdents_up_to_four_spaces() {
        let r = outdent("    aa\n    bb\ncc", Some((4, 14)), 0);
        assert_eq!(r.text, "aa\nbb\ncc");
        assert_eq!(r.selection, Some((0, 6)));

        // 不足 4 个空格时只去掉已有的空格
        let r = outdent("  aa\n      bb", Some((0, 13)), 0);
        assert_eq!(r.text, "aa\n  bb");
        assert_eq!(r.selection, Some((0, 7)));

        // 制表符按一级缩进移除
        let r = outdent("\taa\n\tbb", Some((0, 7)), 0);
        assert_eq!(r.text, "aa\nbb");
        assert_eq!(r.selection, Some((0, 5)));
    }

    #[test]
    fn shift_tab_without_selection_outdents_caret_line_and_clamps_caret() {
        let r = outdent("    abc", None, 6);
        assert_eq!(r.text, "abc");
        assert_eq!(r.cursor, 2);

        // 光标落在被删缩进中间时收拢到行首
        let r = outdent("    abc", None, 2);
        assert_eq!(r.text, "abc");
        assert_eq!(r.cursor, 0);

        // 没有前导空白时不变
        let r = outdent("abc", None, 1);
        assert!(!r.changed);
        assert_eq!(r.text, "abc");
        assert_eq!(r.cursor, 1);
    }

    #[test]
    fn indent_skips_empty_lines_but_outdent_cleans_whitespace_lines() {
        let r = indent("aa\n\nbb", Some((0, 6)), 0);
        assert_eq!(r.text, "    aa\n\n    bb");

        let r = outdent("    aa\n  \n    bb", Some((0, 17)), 0);
        assert_eq!(r.text, "aa\n\nbb");
    }
}
