//! LaTeX 后处理，移植自 Pix2Text 官方 `latex_ocr.py` 的 `post_process`。
//! 末尾额外做用户文档要求的首尾清理与未闭合 `$$` 修复。

use std::sync::{LazyLock, OnceLock};

use regex::Regex;

fn re(cell: &'static OnceLock<Regex>, pattern: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(pattern).expect("内置 LaTeX 后处理正则必须合法"))
}

const EMPTY_PATTERNS: &[&str] = &[
    r"\\hat\s*\{\s*\}",
    r"\^\s*\{\s*\}",
    r"_\s*\{\s*\}",
    r"\\text\s*\{\s*\}",
    r"\\tilde\s*\{\s*\}",
    r"\\bar\s*\{\s*\}",
    r"\\vec\s*\{\s*\}",
    r"\\acute\s*\{\s*\}",
    r"\\grave\s*\{\s*\}",
    r"\\breve\s*\{\s*\}",
    r"\\overline\s*\{\s*\}",
    r"\\dot\s*\{\s*\}",
    r"\\ddot\s*\{\s*\}",
    r"\\widehat\s*\{\s*\}",
    r"\\widetilde\s*\{\s*\}",
];

const TRAILING_PATTERNS: &[&str] = &[
    r"\\ +",
    r"\\quad\s*",
    r"\\qquad\s*",
    r"\\,\s*",
    r"\\:\s*",
    r"\\;\s*",
    r"\\enspace\s*",
    r"\\thinspace\s*",
    r"\\!\s*",
];

fn trailing_re() -> &'static Regex {
    static CELL: OnceLock<Regex> = OnceLock::new();
    CELL.get_or_init(|| {
        let joined = TRAILING_PATTERNS
            .iter()
            .map(|p| format!("(?:{p})"))
            .collect::<Vec<_>>()
            .join("|");
        Regex::new(&format!("(?:{joined})+$")).expect("trailing regex")
    })
}

/// 清洗模型输出，得到可直接排版的 LaTeX 源码。
pub fn clean_latex(raw: &str) -> String {
    static LEAD_SCRIPT: OnceLock<Regex> = OnceLock::new();
    static OVER: OnceLock<Regex> = OnceLock::new();
    static UNDER: OnceLock<Regex> = OnceLock::new();
    static WS: OnceLock<Regex> = OnceLock::new();

    let mut text = raw.trim().to_string();
    // 去掉开头多余的 ^ { ... } / _ { ... }
    let lead = re(&LEAD_SCRIPT, r"^\^\s*\{\s*(.*?)\s*\}");
    if let Some(caps) = lead.captures(&text) {
        let whole = caps.get(0).unwrap();
        let rest = &text[whole.end()..];
        text = format!("{}{}", &caps[1], rest);
    }
    let under = re(&UNDER, r"^_\s*\{\s*(.*?)\s*\}");
    if let Some(caps) = under.captures(&text) {
        let whole = caps.get(0).unwrap();
        let rest = &text[whole.end()..];
        text = format!("{}{}", &caps[1], rest);
    }
    text = text.trim().to_string();

    // 去掉末尾空白命令（\quad、\,、\ 等）
    text = trailing_re().replace(&text, "").trim().to_string();

    // 非法转义：\. \= \- \~ 后面补空格
    for (from, to) in [
        (r"\.", r"\ ."),
        (r"\=", r"\ ="),
        (r"\-", r"\ -"),
        (r"\~", r"\ ~"),
    ] {
        text = text.replace(from, to);
    }

    // 反复清理空壳命令（最多 10 轮，和官方一致）
    for _ in 0..10 {
        static EMPTY_RES: LazyLock<Vec<Regex>> = LazyLock::new(|| {
            EMPTY_PATTERNS
                .iter()
                .map(|p| Regex::new(p).expect("empty pattern"))
                .collect()
        });
        let mut next = text.clone();
        for r in EMPTY_RES.iter() {
            next = r.replace_all(&next, "").into_owned();
        }
        // 去掉上下标周围的空格
        let over = re(&OVER, r"\s*(\^|_)\s*");
        next = over.replace_all(&next, "$1").into_owned();
        next = next.trim().to_string();
        if next == text {
            break;
        }
        text = next;
    }

    // 配对 \left / \right：未配对的把命令名替换为等长空格
    text = fix_left_right(&text);
    let ws = re(&WS, r"\s+");
    text = ws.replace_all(&text, " ").trim().to_string();

    text = remove_unnecessary_spaces(&text);

    text = text.trim().to_string();
    fix_dollar(&text)
}

/// Rust `regex` 不支持 lookaround，这里按官方正则的意图手写扫描：
/// 命令后只在下一个字符仍是字母时保留一个空格（否则 `\alpha` 会和后面字母粘成一个命令）；
/// 去掉花括号内侧、二元运算符和上下标两侧的多余空格。
fn remove_unnecessary_spaces(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut cmd = String::with_capacity(text.len());
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '\\' && i + 1 < chars.len() && chars[i + 1].is_ascii_alphabetic() {
            cmd.push('\\');
            i += 1;
            while i < chars.len() && chars[i].is_ascii_alphabetic() {
                cmd.push(chars[i]);
                i += 1;
            }
            let mut j = i;
            while j < chars.len() && chars[j].is_whitespace() {
                j += 1;
            }
            if j < chars.len() && chars[j].is_ascii_alphabetic() && j > i {
                cmd.push(' ');
            }
            i = j;
        } else {
            cmd.push(chars[i]);
            i += 1;
        }
    }

    let chars: Vec<char> = cmd.chars().collect();
    let mut out = String::with_capacity(cmd.len());
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c.is_whitespace() {
            let mut j = i;
            while j < chars.len() && chars[j].is_whitespace() {
                j += 1;
            }
            let prev = out.chars().last();
            let next = chars.get(j).copied();
            let drop = prev.is_none()
                || next.is_none()
                || prev == Some('{')
                || next == Some('}')
                || matches!(next, Some('+' | '-' | '=' | '^' | '_'));
            if !drop {
                out.push(' ');
            }
            i = j;
            continue;
        }
        if matches!(c, '+' | '-' | '=') {
            // 反斜杠后的 =- 是转义/命令的一部分，不能当成二元运算符
            if out.chars().last() != Some('\\') {
                while out.ends_with(' ') {
                    out.pop();
                }
            }
            out.push(c);
            i += 1;
            while i < chars.len() && chars[i].is_whitespace() {
                i += 1;
            }
            continue;
        }
        if matches!(c, '^' | '_') {
            while out.ends_with(' ') {
                out.pop();
            }
            out.push(c);
            i += 1;
            while i < chars.len() && chars[i].is_whitespace() {
                i += 1;
            }
            continue;
        }
        if c == '{' {
            out.push(c);
            i += 1;
            while i < chars.len() && chars[i].is_whitespace() {
                i += 1;
            }
            continue;
        }
        if c == '}' {
            while out.ends_with(' ') {
                out.pop();
            }
            out.push(c);
            i += 1;
            continue;
        }
        out.push(c);
        i += 1;
    }
    out.trim().to_string()
}

fn fix_left_right(latex: &str) -> String {
    #[derive(Clone)]
    struct Info {
        start: usize,
        token: String,
        matched: bool,
    }
    fn find(latex: &str, kind: &str) -> Vec<Info> {
        let prefix_len = kind.len() + 1; // '\' + kind
        let bytes = latex.as_bytes();
        let mut out = Vec::new();
        let mut i = 0;
        while i + prefix_len < bytes.len() {
            let cmd_start = i + 1;
            if bytes[i] == b'\\' && latex[cmd_start..].starts_with(kind) {
                // 确认是独立命令，不是 \leftarrow 之类
                let after_cmd = cmd_start + kind.len();
                let boundary = after_cmd >= bytes.len() || !bytes[after_cmd].is_ascii_alphabetic();
                if boundary {
                    let mut end = after_cmd;
                    // 跳过空白和字母（如 \left \big(），找第一个非空字符
                    while end < bytes.len() && bytes[end].is_ascii_whitespace() {
                        end += 1;
                    }
                    // 截取 `\left` + 可选空格 + 一个定界符 token（可能是 { 或字母命令）
                    let tok_end = token_end(latex, end);
                    if tok_end > end {
                        let token = latex[i..tok_end].trim().to_string();
                        out.push(Info {
                            start: i,
                            token,
                            matched: false,
                        });
                        i = tok_end;
                        continue;
                    }
                }
            }
            i += 1;
        }
        out
    }
    fn token_end(s: &str, pos: usize) -> usize {
        let bytes = s.as_bytes();
        if pos >= bytes.len() {
            return pos;
        }
        if bytes[pos] == b'\\' {
            let mut e = pos + 1;
            while e < bytes.len() && bytes[e].is_ascii_alphabetic() {
                e += 1;
            }
            // \left \{ 这类命令后的定界符也吞进来
            while e < bytes.len() && bytes[e].is_ascii_whitespace() {
                e += 1;
            }
            if e < bytes.len()
                && matches!(
                    bytes[e],
                    b'{' | b'}' | b'(' | b')' | b'[' | b']' | b'.' | b'|'
                )
            {
                e += 1;
            }
            e
        } else {
            let ch = s[pos..].chars().next().unwrap();
            pos + ch.len_utf8()
        }
    }
    fn match_pair(left: &str, right: &str) -> bool {
        let norm = |s: &str| -> String {
            s.trim()
                .chars()
                .filter(|c| !c.is_whitespace())
                .collect::<String>()
        };
        let l = norm(left);
        let r = norm(right);
        let l = l.strip_prefix("\\left").unwrap_or(&l);
        let r = r.strip_prefix("\\right").unwrap_or(&r);
        // 去掉共同前缀（官方实现：\\left 后剩下的字符直接比较）
        let mut l_rest = l;
        let mut r_rest = r;
        while !l_rest.is_empty() && !r_rest.is_empty() {
            let lc = l_rest.chars().next().unwrap();
            let rc = r_rest.chars().next().unwrap();
            if lc == rc {
                l_rest = &l_rest[lc.len_utf8()..];
                r_rest = &r_rest[rc.len_utf8()..];
            } else {
                break;
            }
        }
        let pairs = [
            ("", ""),
            ("(", ")"),
            ("\\{", "."),
            ("⟮", "⟯"),
            ("[", "]"),
            ("⟨", "⟩"),
            ("{", "}"),
            ("⌈", "⌉"),
            ("┌", "┐"),
            ("⌊", "⌋"),
            ("└", "┘"),
            ("⎰", "⎱"),
            ("lt", "gt"),
            ("lang", "rang"),
            ("langle", "rangle"),
            ("lbrace", "rbrace"),
            ("lBrace", "rBrace"),
            ("lbracket", "rbracket"),
            ("lceil", "rceil"),
            ("lcorner", "rcorner"),
            ("lfloor", "rfloor"),
            ("lgroup", "rgroup"),
            ("lmoustache", "rmoustache"),
            ("lparen", "rparen"),
            ("lvert", "rvert"),
            ("lVert", "rVert"),
        ];
        pairs.iter().any(|(a, b)| *a == l_rest && *b == r_rest)
    }

    let mut lefts = find(latex, "left");
    let mut rights = find(latex, "right");
    for l in &mut lefts {
        for r in &mut rights {
            if !r.matched && r.start > l.start && match_pair(&l.token, &r.token) {
                l.matched = true;
                r.matched = true;
                break;
            }
        }
    }
    let bytes = latex.as_bytes();
    let mut replacements: Vec<(usize, usize)> = Vec::new();
    for l in lefts.iter().filter(|l| !l.matched) {
        let end = (l.start + 5).min(bytes.len());
        replacements.push((l.start, end));
    }
    for r in rights.iter().filter(|r| !r.matched) {
        let end = (r.start + 6).min(bytes.len());
        replacements.push((r.start, end));
    }
    if replacements.is_empty() {
        return latex.to_string();
    }
    replacements.sort_by_key(|(s, _)| *s);
    let mut out = String::with_capacity(latex.len());
    let mut last = 0;
    for (s, e) in replacements {
        if s < last {
            continue;
        }
        out.push_str(&latex[last..s]);
        for _ in s..e {
            out.push(' ');
        }
        last = e;
    }
    out.push_str(&latex[last..]);
    out
}

/// 成对 `$` / `$$` 已闭合则原样保留；单边未闭合时去掉开头的定界符。
fn fix_dollar(text: &str) -> String {
    let text = text.trim();
    if text.starts_with("$$") {
        if text == "$$" {
            return String::new();
        }
        if text[2..].contains("$$") {
            return text.to_string();
        }
        return fix_dollar(text[2..].trim());
    }
    if text.starts_with('$') && !text[1..].contains('$') {
        return text[1..].trim().to_string();
    }
    text.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cleans_redundant_script_and_trailing_spaces() {
        assert_eq!(clean_latex("^{ x^2 } + y"), "x^2+y");
        assert_eq!(clean_latex(r"a + b \quad"), "a+b");
        assert_eq!(clean_latex(r"\hat{} x + y"), "x+y");
        assert_eq!(clean_latex(r"\frac{ a }{ b }"), r"\frac{a}{b}");
    }

    #[test]
    fn fixes_unmatched_left_right() {
        let s = clean_latex(r"\left( a + b");
        assert!(s.contains('('), "got {s:?}");
        assert!(!s.contains(r"\left"), "got {s:?}");
        let ok = clean_latex(r"\left( a + b \right)");
        assert!(ok.contains(r"\left("), "got {ok:?}");
        assert!(ok.contains(r"\right)"), "got {ok:?}");
    }

    #[test]
    fn dollar_delimiters_are_balanced() {
        assert_eq!(clean_latex("$$x+1$$"), "$$x+1$$");
        assert_eq!(clean_latex("$$x+1"), "x+1");
        assert_eq!(clean_latex("$x+1$"), "$x+1$");
    }
}
