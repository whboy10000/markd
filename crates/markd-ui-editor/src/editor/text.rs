//! 字符位置与行首标记工具：按字符切分、列表/引用标记的继承与转换。

pub(super) fn split_at_char(s: &str, pos: usize) -> (String, String) {
    let mut a = String::new();
    let mut b = String::new();
    for (i, c) in s.chars().enumerate() {
        if i < pos {
            a.push(c);
        } else {
            b.push(c);
        }
    }
    (a, b)
}

pub(super) fn insert_at_char(s: &str, pos: usize, ins: &str) -> String {
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i == pos {
            out.push_str(ins);
        }
        out.push(c);
    }
    if pos >= s.chars().count() {
        out.push_str(ins);
    }
    out
}

pub(super) fn inherited_marker(s: &str) -> String {
    let indent: String = s.chars().take_while(|c| *c == ' ').collect();
    let rest = &s[indent.len()..];
    let b = rest.as_bytes();
    if b.is_empty() {
        return String::new();
    }
    if matches!(b[0], b'-' | b'*' | b'+') {
        // 任务项（可带 `:<style>`）：换行继承同一标记，勾选状态清空。
        if b.get(1) == Some(&b' ') && b.len() >= 5 && b[2] == b'[' && b[4] == b']' {
            let mut end = 5usize;
            let mut ok = matches!(b[3], b' ' | b'x' | b'X');
            if ok && b.get(end) == Some(&b':') {
                if let Some(len) = crate::ast::list_style_suffix_len(&rest[end..]) {
                    end += len;
                } else {
                    ok = false;
                }
            }
            if ok && (end == b.len() || b[end] == b' ') {
                let marker = rest[..end].replace("[x]", "[ ]").replace("[X]", "[ ]");
                return format!("{indent}{marker} ");
            }
        }
        // 自定义无序项 `-:style`：保留样式。
        if b.get(1) == Some(&b':') {
            if let Some(len) = crate::ast::list_style_suffix_len(&rest[1..]) {
                let end = 1 + len;
                if end == b.len() || b[end] == b' ' {
                    return format!("{indent}{} ", &rest[..end]);
                }
            }
        }
        if b.len() == 1 || b[1] == b' ' {
            return format!("{indent}- ");
        }
    }
    let mut k = 0usize;
    while k < b.len() && b[k].is_ascii_digit() {
        k += 1;
    }
    if k > 0 && k < b.len() && (b[k] == b'.' || b[k] == b')') {
        let mut end = k + 1;
        if b.get(end) == Some(&b':') {
            if let Some(len) = crate::ast::list_style_suffix_len(&rest[end..]) {
                end += len;
            }
        }
        if end == b.len() || b[end] == b' ' {
            return format!("{indent}1{} ", &rest[k..end]);
        }
    }
    String::new()
}

/// 识别有序列表前缀里的起始序号与符号+样式后缀："1. " → (1, ".")，
/// "3) " → (3, ")")，"1.:cn " → (1, ".:cn")。
pub(super) fn ordered_prefix(prefix: &str) -> Option<(u64, String)> {
    let t = prefix.trim();
    let digits: String = t.chars().take_while(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() {
        return None;
    }
    let rest = t[digits.len()..].trim_end();
    let after_digit = rest.as_bytes();
    if after_digit.is_empty() || !matches!(after_digit[0], b'.' | b')') {
        return None;
    }
    if after_digit.len() > 1 {
        if after_digit[1] != b':' {
            return None;
        }
        crate::ast::list_style_suffix_len(&rest[1..])?;
    }
    Some((digits.parse().ok()?, rest.to_string()))
}

/// 任务项标记 `- [x]` → `- [ ]`（回车新建的任务项从不勾选状态开始）。
pub(super) fn replace_task_checkbox(marker: &str) -> String {
    marker.replace("[x]", "[ ]").replace("[X]", "[ ]")
}

/// 有序列表回车新建下一项时的序号：`3.` → `4.`，`9)` → `10)`。
/// 非有序标记原样返回。
pub(super) fn next_ordered_marker(marker: &str) -> String {
    let Some((n, tail)) = ordered_prefix(marker) else {
        return marker.to_string();
    };
    format!("{}{}", n + 1, tail)
}

pub(super) fn pair_close(t: &str) -> Option<&'static str> {
    match t {
        "(" => Some(")"),
        "[" => Some("]"),
        "{" => Some("}"),
        "\"" => Some("\""),
        "'" => Some("'"),
        _ => None,
    }
}
