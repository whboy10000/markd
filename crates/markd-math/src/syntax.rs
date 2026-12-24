//! 数学公式定界符语法：识别、抽取与 AI 定界符自动转换。
//!
//! 支持的标准写法（与 GitHub / GitLab / Obsidian / Typora / Notion / VS Code 对齐）：
//! - 行内：`$...$`，开 `$` 右侧、闭 `$` 左侧紧邻空白时不识别（避免 `价格 $5 和 $10` 被误配）；
//!   闭 `$` 后紧跟 ASCII 数字时也不识别（Pandoc 金额规则）；
//! - 行内变体：`$`...`$`（美元符号包住一个反引号代码段，适合公式里含 `$` 等 Markdown 敏感字符）；
//! - 块级：`$$...$$`，支持单行 `$$E=mc^2$$` 与多行围栏；
//! - 兼容：`^...^` 行内公式（避开 `x^2^` / `H^2^O` 这类紧贴字母数字的写法）；
//! - 兼容：AI 常用的 LaTeX 定界符 `\(...\)` / `\[...\]`，既可直接识别，也会在粘贴时自动转换；
//! - 兼容：```` ```math ```` / ```` ```latex ```` 围栏。
//!
//! 源码永远原样保留：这里只给出定界符区间与 LaTeX 文本，解析器负责把原文写回 AST 的
//! `SourceText`，保证 `source()` 无损往返。

use std::ops::Range;

/// 定界符形态。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MathForm {
    /// `$...$`
    Dollar,
    /// `` $`...`$ ``
    DollarBacktick,
    /// `^...^`
    Caret,
    /// `\(...\)`
    LatexParen,
    /// `\[...\]`
    LatexBracket,
    /// `$$...$$`（行内解析里出现的显示公式，或块级解析）
    DisplayDollar,
}

/// 行内数学公式匹配结果。下标单位由所用扫描函数决定（字符下标或字节下标）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MathMatch<I> {
    /// 闭合定界符结束后的下标（不含）。
    pub end: I,
    /// LaTeX 文本在原文中的起始下标（`$`...`$` 会跳过代码段首尾空格）。
    pub content_start: I,
    /// LaTeX 内容结束下标（不含）。
    pub content_end: I,
    /// 抽取出的 LaTeX 文本。
    pub tex: String,
    pub form: MathForm,
}

pub type CharMathMatch = MathMatch<usize>;
pub type ByteMathMatch = MathMatch<usize>;

/// 是否启用 `^...^` 兼容写法。
///
/// 仍保留一些保守限制：开 `^` 不能紧贴 ASCII 字母数字，闭 `^` 后不能紧跟 ASCII 字母数字，
/// 内容至少要含字母数字或反斜杠命令，避免把 `H^2^O`、`^_^` 这类普通文本误判成公式。
pub const SUPPORT_CARET_MATH: bool = true;

fn is_ascii_alnum(ch: Option<char>) -> bool {
    ch.is_some_and(|c| c.is_ascii_alphanumeric())
}

fn has_math_content(s: &str) -> bool {
    s.chars().any(|c| c.is_alphanumeric() || c == '\\')
}

fn is_escaped_chars(c: &[char], i: usize) -> bool {
    let mut n = 0usize;
    let mut j = i;
    while j > 0 && c[j - 1] == '\\' {
        n += 1;
        j -= 1;
    }
    n % 2 == 1
}

fn is_escaped_bytes(s: &str, byte: usize) -> bool {
    let mut n = 0usize;
    let mut j = byte;
    let b = s.as_bytes();
    while j > 0 && b[j - 1] == b'\\' {
        n += 1;
        j -= 1;
    }
    n % 2 == 1
}

// ------------------------------------------------------------ 字符版扫描（AST 主解析）

/// 从字符下标 `i` 尝试识别一条行内公式（`$`、`$``、`^`、`\(`, `\[`）。
pub fn scan_inline_math_chars(c: &[char], i: usize) -> Option<CharMathMatch> {
    let ch = *c.get(i)?;
    match ch {
        '$' => {
            if c.get(i + 1) == Some(&'`') {
                scan_dollar_backtick_chars(c, i)
            } else if c.get(i + 1) == Some(&'$') {
                scan_display_dollar_chars(c, i)
            } else {
                scan_dollar_chars(c, i)
            }
        }
        '\\' => match c.get(i + 1).copied() {
            Some('(') => scan_latex_delim_chars(c, i, '(', ')', MathForm::LatexParen),
            Some('[') => scan_latex_delim_chars(c, i, '[', ']', MathForm::LatexBracket),
            _ => None,
        },
        '^' if SUPPORT_CARET_MATH => scan_caret_chars(c, i),
        _ => None,
    }
}

/// 计算 `$` + 反引号代码段 + `$` 的 LaTeX 内容在字符切片里的精确区间与文本。
///
/// 按 Markdown 代码段规则：两侧都被单个空格包裹且内部非全空白时剥掉这一对保护空格，
/// 再裁掉首尾空白；返回的区间与 `tex` 一一对应（字符下标）。
fn dollar_backtick_content(c: &[char], start: usize, end: usize) -> Option<(usize, usize, String)> {
    let raw = &c[start..end];
    let (mut s0, mut e0) = (start, end);
    if raw.len() >= 2 && raw[0] == ' ' && raw[raw.len() - 1] == ' ' {
        let inner = &c[start + 1..end - 1];
        if !inner.is_empty() && inner.iter().any(|&ch| ch != ' ') {
            s0 += 1;
            e0 -= 1;
        }
    }
    while s0 < e0 && c[s0].is_whitespace() {
        s0 += 1;
    }
    while e0 > s0 && c[e0 - 1].is_whitespace() {
        e0 -= 1;
    }
    if s0 >= e0 {
        return None;
    }
    Some((s0, e0, c[s0..e0].iter().collect()))
}

fn scan_dollar_chars(c: &[char], i: usize) -> Option<CharMathMatch> {
    let len = c.len();
    if i + 1 >= len || c[i] != '$' || c[i + 1] == '$' {
        return None;
    }
    if is_escaped_chars(c, i) {
        return None;
    }
    // 开 `$` 右侧紧邻空白 ⇒ 不是公式（金额 `$ 5` / 普通美元符号）。
    if c[i + 1].is_whitespace() {
        return None;
    }
    let mut j = i + 1;
    while j < len {
        let ch = c[j];
        if ch == '\\' {
            if j + 1 < len {
                j += 2;
                continue;
            }
            return None;
        }
        if ch == '\n' || ch == '\r' {
            return None;
        }
        if ch == '$' {
            let prev = c[j - 1];
            let next = c.get(j + 1).copied();
            let valid = !prev.is_whitespace()
                && !next.is_some_and(|n| n.is_ascii_digit())
                && next != Some('$')
                && j > i + 1;
            if !valid {
                // 这个 `$` 不能作为闭合符：该开头的 `$` 不构成公式，
                // 不能让后面的 `$` 跨过它去配对（否则 `$5 和 $x$` 会把金额吞进公式）。
                return None;
            }
            let tex: String = c[i + 1..j].iter().collect();
            return Some(CharMathMatch {
                end: j + 1,
                content_start: i + 1,
                content_end: j,
                tex,
                form: MathForm::Dollar,
            });
        }
        j += 1;
    }
    None
}

fn scan_dollar_backtick_chars(c: &[char], i: usize) -> Option<CharMathMatch> {
    let len = c.len();
    if i + 3 >= len || c[i] != '$' || c[i + 1] != '`' {
        return None;
    }
    let mut j = i + 2;
    while j + 1 < len {
        let ch = c[j];
        if ch == '\n' || ch == '\r' {
            return None;
        }
        if ch == '\\' && j + 1 < len {
            j += 2;
            continue;
        }
        if ch == '`' && c[j + 1] == '$' {
            let (content_start, content_end, tex) = dollar_backtick_content(c, i + 2, j)?;
            return Some(CharMathMatch {
                end: j + 2,
                content_start,
                content_end,
                tex,
                form: MathForm::DollarBacktick,
            });
        }
        j += 1;
    }
    None
}

fn scan_display_dollar_chars(c: &[char], i: usize) -> Option<CharMathMatch> {
    let len = c.len();
    if i + 3 >= len || c[i] != '$' || c[i + 1] != '$' {
        return None;
    }
    let mut j = i + 2;
    while j < len {
        if c[j] == '\n' || c[j] == '\r' {
            return None;
        }
        if c[j] == '\\' && j + 1 < len {
            j += 2;
            continue;
        }
        if c[j] == '$' && c.get(j + 1) == Some(&'$') {
            let tex: String = c[i + 2..j].iter().collect();
            let tex = tex.trim().to_string();
            if tex.is_empty() {
                return None;
            }
            return Some(CharMathMatch {
                end: j + 2,
                content_start: i + 2,
                content_end: j,
                tex,
                form: MathForm::DisplayDollar,
            });
        }
        j += 1;
    }
    None
}

fn scan_caret_chars(c: &[char], i: usize) -> Option<CharMathMatch> {
    let len = c.len();
    if c[i] != '^' || c.get(i + 1) == Some(&'^') {
        return None;
    }
    // 紧贴字母数字的 `^` 是普通乘方/上标写法（`x^2^`、`H^2^O`），不当公式。
    if is_ascii_alnum(c.get(i.wrapping_sub(1)).copied()) || i == 0 {
        if i == 0 {
            // 句首 `^` 可以开公式（如 `^x^`）。
        } else {
            return None;
        }
    }
    if i > 0 && matches!(c[i - 1], '}' | '\\' | '^') {
        return None;
    }
    let after = *c.get(i + 1)?;
    if after.is_whitespace() || after == '^' {
        return None;
    }
    let mut j = i + 1;
    while j < len {
        let ch = c[j];
        if ch == '\\' {
            if j + 1 < len {
                j += 2;
                continue;
            }
            return None;
        }
        if ch == '\n' || ch == '\r' {
            return None;
        }
        if ch == '^' {
            let prev = c[j - 1];
            let next = c.get(j + 1).copied();
            let content: String = c[i + 1..j].iter().collect();
            let valid = j > i + 1
                && !prev.is_whitespace()
                && !is_ascii_alnum(next)
                && next != Some('^')
                && has_math_content(&content);
            if !valid {
                return None;
            }
            return Some(CharMathMatch {
                end: j + 1,
                content_start: i + 1,
                content_end: j,
                tex: content,
                form: MathForm::Caret,
            });
        }
        j += 1;
    }
    None
}

fn scan_latex_delim_chars(
    c: &[char],
    i: usize,
    open: char,
    close: char,
    form: MathForm,
) -> Option<CharMathMatch> {
    let len = c.len();
    if c.get(i) != Some(&'\\') || c.get(i + 1) != Some(&open) {
        return None;
    }
    let mut j = i + 2;
    while j < len {
        let ch = c[j];
        if ch == '\n' || ch == '\r' {
            return None;
        }
        if ch == '\\' {
            if c.get(j + 1) == Some(&close) {
                let raw: String = c[i + 2..j].iter().collect();
                let tex = raw.trim().to_string();
                if tex.is_empty() {
                    return None;
                }
                return Some(CharMathMatch {
                    end: j + 2,
                    content_start: i + 2,
                    content_end: j,
                    tex,
                    form,
                });
            }
            if j + 1 < len {
                j += 2;
                continue;
            }
            return None;
        }
        j += 1;
    }
    None
}

// ------------------------------------------------------------ 字节版扫描（plain_inline_at）

fn char_at_byte(s: &str, i: usize) -> Option<char> {
    s.get(i..)?.chars().next()
}

fn prev_char_at(s: &str, i: usize) -> Option<char> {
    s.get(..i)?.chars().next_back()
}

fn next_byte_after_char(_s: &str, i: usize, ch: char) -> usize {
    i + ch.len_utf8()
}

/// 从字节下标 `i` 尝试识别一条行内公式。规则与 [`scan_inline_math_chars`] 完全一致。
pub fn scan_inline_math_bytes(s: &str, i: usize) -> Option<ByteMathMatch> {
    let b = s.as_bytes();
    let ch = *b.get(i)?;
    match ch {
        b'$' => {
            if b.get(i + 1) == Some(&b'`') {
                scan_dollar_backtick_bytes(s, i)
            } else if b.get(i + 1) == Some(&b'$') {
                scan_display_dollar_bytes(s, i)
            } else {
                scan_dollar_bytes(s, i)
            }
        }
        b'\\' => match b.get(i + 1).copied() {
            Some(b'(') => scan_latex_delim_bytes(s, i, b'(', b')', MathForm::LatexParen),
            Some(b'[') => scan_latex_delim_bytes(s, i, b'[', b']', MathForm::LatexBracket),
            _ => None,
        },
        b'^' if SUPPORT_CARET_MATH => scan_caret_bytes(s, i),
        _ => None,
    }
}

fn scan_dollar_bytes(s: &str, i: usize) -> Option<ByteMathMatch> {
    let b = s.as_bytes();
    if i + 1 >= b.len() || b[i] != b'$' || b[i + 1] == b'$' {
        return None;
    }
    if is_escaped_bytes(s, i) {
        return None;
    }
    let first = char_at_byte(s, i + 1)?;
    if first.is_whitespace() {
        return None;
    }
    let mut j = i + 1;
    while j < b.len() {
        match b[j] {
            b'\\' => {
                let Some(next) = char_at_byte(s, j + 1) else {
                    return None;
                };
                j = next_byte_after_char(s, j + 1, next);
                continue;
            }
            b'\n' | b'\r' => return None,
            b'$' => {
                let prev = prev_char_at(s, j)?;
                let next = char_at_byte(s, j + 1);
                let valid = !prev.is_whitespace()
                    && !next.is_some_and(|n| n.is_ascii_digit())
                    && next != Some('$')
                    && j > i + 1;
                if !valid {
                    return None;
                }
                return Some(ByteMathMatch {
                    end: j + 1,
                    content_start: i + 1,
                    content_end: j,
                    tex: s[i + 1..j].to_string(),
                    form: MathForm::Dollar,
                });
            }
            _ => j += 1,
        }
    }
    None
}

/// 字节版 [`dollar_backtick_content`]：规则完全一致，区间为字节下标。
fn dollar_backtick_content_bytes(
    s: &str,
    start: usize,
    end: usize,
) -> Option<(usize, usize, String)> {
    let raw = s.get(start..end)?;
    let (mut s0, mut e0) = (start, end);
    if raw.len() >= 2 && raw.starts_with(' ') && raw.ends_with(' ') {
        let inner = &raw[1..raw.len() - 1];
        if !inner.is_empty() && inner.chars().any(|ch| ch != ' ') {
            s0 += 1;
            e0 -= 1;
        }
    }
    let slice = s.get(s0..e0)?;
    let trimmed = slice.trim();
    if trimmed.is_empty() {
        return None;
    }
    let lead = slice.len() - slice.trim_start().len();
    let content_start = s0 + lead;
    Some((
        content_start,
        content_start + trimmed.len(),
        trimmed.to_string(),
    ))
}

fn scan_dollar_backtick_bytes(s: &str, i: usize) -> Option<ByteMathMatch> {
    let b = s.as_bytes();
    if i + 3 >= b.len() || b[i] != b'$' || b[i + 1] != b'`' {
        return None;
    }
    let mut j = i + 2;
    while j + 1 < b.len() {
        match b[j] {
            b'\n' | b'\r' => return None,
            b'\\' => {
                let Some(next) = char_at_byte(s, j + 1) else {
                    return None;
                };
                j = next_byte_after_char(s, j + 1, next);
                continue;
            }
            b'`' if b[j + 1] == b'$' => {
                let (content_start, content_end, tex) = dollar_backtick_content_bytes(s, i + 2, j)?;
                return Some(ByteMathMatch {
                    end: j + 2,
                    content_start,
                    content_end,
                    tex,
                    form: MathForm::DollarBacktick,
                });
            }
            _ => j += 1,
        }
    }
    None
}

fn scan_display_dollar_bytes(s: &str, i: usize) -> Option<ByteMathMatch> {
    let b = s.as_bytes();
    if i + 3 >= b.len() || b[i] != b'$' || b[i + 1] != b'$' {
        return None;
    }
    let mut j = i + 2;
    while j < b.len() {
        match b[j] {
            b'\n' | b'\r' => return None,
            b'\\' => {
                let Some(next) = char_at_byte(s, j + 1) else {
                    return None;
                };
                j = next_byte_after_char(s, j + 1, next);
                continue;
            }
            b'$' if b.get(j + 1) == Some(&b'$') => {
                let tex = s[i + 2..j].trim().to_string();
                if tex.is_empty() {
                    return None;
                }
                return Some(ByteMathMatch {
                    end: j + 2,
                    content_start: i + 2,
                    content_end: j,
                    tex,
                    form: MathForm::DisplayDollar,
                });
            }
            _ => j += 1,
        }
    }
    None
}

fn scan_caret_bytes(s: &str, i: usize) -> Option<ByteMathMatch> {
    let b = s.as_bytes();
    if b[i] != b'^' || b.get(i + 1) == Some(&b'^') {
        return None;
    }
    if i > 0 {
        let prev = prev_char_at(s, i)?;
        if prev.is_ascii_alphanumeric() || matches!(prev, '}' | '\\' | '^') {
            return None;
        }
    }
    let after = char_at_byte(s, i + 1)?;
    if after.is_whitespace() || after == '^' {
        return None;
    }
    let mut j = i + 1;
    while j < b.len() {
        match b[j] {
            b'\\' => {
                let Some(next) = char_at_byte(s, j + 1) else {
                    return None;
                };
                j = next_byte_after_char(s, j + 1, next);
                continue;
            }
            b'\n' | b'\r' => return None,
            b'^' => {
                let prev = prev_char_at(s, j)?;
                let next = char_at_byte(s, j + 1);
                let content = &s[i + 1..j];
                let valid = j > i + 1
                    && !prev.is_whitespace()
                    && !is_ascii_alnum(next)
                    && next != Some('^')
                    && has_math_content(content);
                if !valid {
                    return None;
                }
                return Some(ByteMathMatch {
                    end: j + 1,
                    content_start: i + 1,
                    content_end: j,
                    tex: content.to_string(),
                    form: MathForm::Caret,
                });
            }
            _ => j += 1,
        }
    }
    None
}

fn scan_latex_delim_bytes(
    s: &str,
    i: usize,
    open: u8,
    close: u8,
    form: MathForm,
) -> Option<ByteMathMatch> {
    let b = s.as_bytes();
    if b.get(i) != Some(&b'\\') || b.get(i + 1) != Some(&open) {
        return None;
    }
    let mut j = i + 2;
    while j < b.len() {
        match b[j] {
            b'\n' | b'\r' => return None,
            b'\\' => {
                if b.get(j + 1) == Some(&close) {
                    let tex = s[i + 2..j].trim().to_string();
                    if tex.is_empty() {
                        return None;
                    }
                    return Some(ByteMathMatch {
                        end: j + 2,
                        content_start: i + 2,
                        content_end: j,
                        tex,
                        form,
                    });
                }
                let Some(next) = char_at_byte(s, j + 1) else {
                    return None;
                };
                j = next_byte_after_char(s, j + 1, next);
                continue;
            }
            _ => j += 1,
        }
    }
    None
}

// ------------------------------------------------------------ 块级公式块解析

/// 块级公式块的解析结果。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DisplayMathBlock {
    /// 块内 LaTeX（已去掉首尾空行/空白）。
    pub tex: String,
    /// 结束行下标（不含）：调用方下一次从 `end` 继续。
    pub end: usize,
    /// 是否真的遇到了闭合定界符（`$$` 未闭合时沿用旧行为收至文末）。
    pub closed: bool,
    pub form: MathForm,
    /// 整块原始 Markdown 源码（行之间用 `\n` 拼接），用于无损往返。
    pub source: String,
}

fn find_unescaped_seq(line: &str, needle: &[u8]) -> Option<usize> {
    if needle.is_empty() {
        return None;
    }
    let b = line.as_bytes();
    let mut i = 0usize;
    while i + needle.len() <= b.len() {
        if &b[i..i + needle.len()] == needle {
            // 候选匹配前有奇数个反斜杠时，起始字符已被转义（如 `\$$`、`\\\\]`）。
            let mut slashes = 0usize;
            let mut k = i;
            while k > 0 && b[k - 1] == b'\\' {
                slashes += 1;
                k -= 1;
            }
            if slashes % 2 == 0 {
                return Some(i);
            }
        }
        i += 1;
    }
    None
}

/// 从 `lines[start]` 开始识别块级公式块：`$$...$$`（单行或多行）或 `\[...\]`。
///
/// 与老解析器的差异：
/// - `$$E = mc^2$$` 这种**单行完整块**只占一行，不再把后续行吞进公式正文；
/// - 多行 `$$` 的闭合行既可以是单独的 `$$`，也可以是 `... $$` 结尾；
/// - 兼容 AI 输出遗留的 `\[...\]`（未闭合时不收块，避免误吞正文）。
pub fn parse_display_math_block(lines: &[&str], start: usize) -> Option<DisplayMathBlock> {
    let raw = *lines.get(start)?;
    let trimmed_start = raw.trim_start();

    if let Some(after_open) = trimmed_start.strip_prefix("$$") {
        // 单行 `$$...$$`：闭合后还有非空内容时不当块级公式，留给行内解析。
        if let Some(close) = find_unescaped_seq(after_open, b"$$") {
            let trailing = after_open[close + 2..].trim();
            let inner = after_open[..close].trim();
            if trailing.is_empty() && !inner.is_empty() {
                return Some(DisplayMathBlock {
                    tex: inner.to_string(),
                    end: start + 1,
                    closed: true,
                    form: MathForm::DisplayDollar,
                    source: raw.to_string(),
                });
            }
            return None;
        }

        // 多行：首行 `$$` 后面可以跟正文，也可以什么都不跟。
        let mut body: Vec<String> = Vec::new();
        let first = after_open.trim_end();
        if !first.trim().is_empty() {
            body.push(first.to_string());
        }
        let mut j = start + 1;
        let mut closed = false;
        while j < lines.len() {
            let line = lines[j];
            let t = line.trim();
            if t == "$$" {
                closed = true;
                j += 1;
                break;
            }
            // 行尾 `... $$` 也可闭合；排除行首就是 `$$` 但后面还有内容的歧义写法。
            if let Some(close) = find_unescaped_seq(line, b"$$") {
                if line[close + 2..].trim().is_empty() {
                    let prefix = line[..close].trim_end();
                    if !prefix.trim().is_empty() {
                        body.push(prefix.to_string());
                    }
                    closed = true;
                    j += 1;
                    break;
                }
            }
            body.push(line.to_string());
            j += 1;
        }
        let tex = body.join("\n").trim().to_string();
        let source = lines[start..j].join("\n");
        return Some(DisplayMathBlock {
            tex,
            end: j,
            closed,
            form: MathForm::DisplayDollar,
            source,
        });
    }

    if let Some(after_open) = trimmed_start.strip_prefix("\\[") {
        // 单行 `\[...\]`
        if let Some(close) = find_unescaped_seq(after_open, b"\\]") {
            let trailing = after_open[close + 2..].trim();
            let inner = after_open[..close].trim();
            if trailing.is_empty() && !inner.is_empty() {
                return Some(DisplayMathBlock {
                    tex: inner.to_string(),
                    end: start + 1,
                    closed: true,
                    form: MathForm::LatexBracket,
                    source: raw.to_string(),
                });
            }
            return None;
        }
        // 多行 `\[ ... \]`
        let mut body: Vec<String> = Vec::new();
        let first = after_open.trim_end();
        if !first.trim().is_empty() {
            body.push(first.to_string());
        }
        let mut j = start + 1;
        let mut closed = false;
        while j < lines.len() {
            let line = lines[j];
            let t = line.trim();
            if t == "\\]" {
                closed = true;
                j += 1;
                break;
            }
            if let Some(close) = find_unescaped_seq(line, b"\\]") {
                if line[close + 2..].trim().is_empty() {
                    let prefix = line[..close].trim_end();
                    if !prefix.trim().is_empty() {
                        body.push(prefix.to_string());
                    }
                    closed = true;
                    j += 1;
                    break;
                }
            }
            body.push(line.to_string());
            j += 1;
        }
        if !closed {
            return None;
        }
        let tex = body.join("\n").trim().to_string();
        let source = lines[start..j].join("\n");
        return Some(DisplayMathBlock {
            tex,
            end: j,
            closed,
            form: MathForm::LatexBracket,
            source,
        });
    }

    None
}

// ------------------------------------------------------------ 兼容旧 API：抽 LaTeX / 围栏识别

/// 从一段文本中识别行内公式（`$...$` / `$`...`$` / `^...^` / `\(...\)`）并取出 LaTeX（兼容旧 API）。
pub fn inline_math_tex(source: &str) -> Option<String> {
    let b = source.as_bytes();
    let mut i = 0usize;
    while i < b.len() {
        // 跳过行内代码段，代码里的公式记号不算公式。
        if b[i] == b'`' {
            let mut n = 1usize;
            while i + n < b.len() && b[i + n] == b'`' {
                n += 1;
            }
            let mut j = i + n;
            let mut closed = None;
            while j < b.len() {
                if b[j] == b'`' {
                    let rs = j;
                    let mut k = j;
                    while k < b.len() && b[k] == b'`' {
                        k += 1;
                    }
                    if k - rs == n {
                        closed = Some(k);
                        break;
                    }
                    j = k;
                } else {
                    j += 1;
                }
            }
            i = closed.unwrap_or(i + n);
            continue;
        }
        if b[i] == b'$' || b[i] == b'\\' || (b[i] == b'^' && SUPPORT_CARET_MATH) {
            if let Some(m) = scan_inline_math_bytes(source, i) {
                if m.form != MathForm::DisplayDollar {
                    return Some(m.tex);
                }
                i = m.end;
                continue;
            }
        }
        i += 1;
    }
    None
}

/// 识别块级公式 `$$...$$` / `\[...\]` 并取出其中的 LaTeX（保留内层换行，兼容旧 API）。
pub fn display_math_tex(source: &str) -> Option<String> {
    let b = source.as_bytes();
    let mut i = 0usize;
    while i < b.len() {
        if b[i] == b'\\' {
            if b.get(i + 1) == Some(&b'[') {
                let mut j = i + 2;
                while j < b.len() {
                    if b[j] == b'\\' {
                        if b.get(j + 1) == Some(&b']') {
                            return Some(source[i + 2..j].to_string());
                        }
                        j += 2;
                        continue;
                    }
                    j += 1;
                }
            }
            i += 2;
            continue;
        }
        if b[i] == b'$' && b.get(i + 1) == Some(&b'$') {
            let start = i + 2;
            let mut j = start;
            while j < b.len() {
                if b[j] == b'\\' {
                    j += 2;
                    continue;
                }
                if b[j] == b'$' && b.get(j + 1) == Some(&b'$') {
                    let inner = &source[start..j];
                    if !inner.trim().is_empty() {
                        return Some(inner.to_string());
                    }
                    j += 2;
                    continue;
                }
                j += 1;
            }
            return None;
        }
        i += 1;
    }
    None
}

/// 从原始 Markdown 中提取 ```math / ```latex 围栏内的 LaTeX。
///
/// 用 pulldown-cmark 只做「围栏识别」这一件事，正文块仍由自研解析器生成，
/// 以保留源码与 AST 的无损往返。不是数学围栏时返回 `None`。
pub fn math_fence_tex(source: &str) -> Option<String> {
    use pulldown_cmark::{CodeBlockKind, Event, Parser, Tag, TagEnd};

    let mut in_math = false;
    let mut tex = String::new();
    for ev in Parser::new(source) {
        match ev {
            Event::Start(Tag::CodeBlock(CodeBlockKind::Fenced(info))) => {
                let lang = info.trim().to_ascii_lowercase();
                if lang == "math" || lang == "latex" {
                    in_math = true;
                    tex.clear();
                }
            }
            Event::Text(t) if in_math => tex.push_str(&t),
            Event::End(TagEnd::CodeBlock) if in_math => return Some(tex),
            _ => {}
        }
    }
    None
}

/// 从一段块级公式源码里取出用于渲染的 LaTeX（围栏 → `$$` / `\[` → 兜底 tex）。
pub fn block_latex(source: &str, fallback_tex: &str) -> Option<String> {
    math_fence_tex(source)
        .or_else(|| display_math_tex(source))
        .or_else(|| (!fallback_tex.trim().is_empty()).then(|| fallback_tex.trim().to_string()))
}

// ------------------------------------------------------------ AI LaTeX 定界符自动转换

/// 在 `from` 起寻找 `\\)` / `\\]` 等闭合符，返回 `(内容结束位置, 闭合符结束位置)`。
fn find_latex_close(s: &str, from: usize, close: u8) -> Option<(usize, usize)> {
    let b = s.as_bytes();
    let mut j = from;
    while j + 1 < b.len() {
        if b[j] == b'\\' {
            if b[j + 1] == close {
                return Some((j, j + 2));
            }
            // 跳过被转义的字符（含 `\\` 本身）
            let Some(next) = char_at_byte(s, j + 1) else {
                return None;
            };
            j = next_byte_after_char(s, j + 1, next);
            continue;
        }
        j += 1;
    }
    None
}

fn contains_unescaped_dollar(s: &str) -> bool {
    let b = s.as_bytes();
    let mut i = 0usize;
    while i < b.len() {
        if b[i] == b'\\' {
            i += 2;
            continue;
        }
        if b[i] == b'$' {
            return true;
        }
        i += 1;
    }
    false
}

/// 把 AI 大模型输出常见的 LaTeX 定界符转成 Markdown 数学约定：
/// `\(...\)` → `$...$`，`\[...\]` → `$$...$$`（多行转成独立行围栏）。
///
/// 转换时会跳过 fenced code block 与行内反引号代码段，保留 `\\(` 这类转义写法；
/// 公式里含 `$` 时行内改用 `$`...`$` 变体避免金额/公式边界冲突。
pub fn normalize_latex_delimiters(input: &str) -> String {
    if !input.contains("\\(") && !input.contains("\\[") {
        return input.to_string();
    }
    let b = input.as_bytes();
    let mut out = String::with_capacity(input.len() + 16);
    let mut i = 0usize;
    let mut at_line_start = true;
    let mut fence: Option<(u8, usize)> = None;

    while i < b.len() {
        // fenced code block：行首（最多 3 个空格）至少 3 个 ` 或 ~ 开启/闭合围栏。
        if at_line_start {
            let mut k = i;
            let mut spaces = 0usize;
            while k < b.len() && b[k] == b' ' && spaces < 3 {
                k += 1;
                spaces += 1;
            }
            if k < b.len() && (b[k] == b'`' || b[k] == b'~') {
                let ch = b[k];
                let mut run = 0usize;
                while k + run < b.len() && b[k + run] == ch {
                    run += 1;
                }
                if run >= 3 {
                    let line_end = input[i..]
                        .find('\n')
                        .map(|p| i + p + 1)
                        .unwrap_or(input.len());
                    out.push_str(&input[i..line_end]);
                    match fence {
                        None => fence = Some((ch, run)),
                        Some((fc, flen)) if ch == fc && run >= flen => fence = None,
                        _ => {}
                    }
                    i = line_end;
                    at_line_start = true;
                    continue;
                }
            }
        }

        if fence.is_some() {
            let Some(ch) = char_at_byte(input, i) else {
                break;
            };
            out.push(ch);
            at_line_start = ch == '\n';
            i += ch.len_utf8();
            continue;
        }

        // 行内代码段整段跳过，避免改写示例里的 `\(...\)`。
        if b[i] == b'`' {
            let start = i;
            let mut n = 1usize;
            while i + n < b.len() && b[i + n] == b'`' {
                n += 1;
            }
            let mut j = start + n;
            let mut closed = None;
            while j < b.len() {
                if b[j] == b'`' {
                    let rs = j;
                    let mut k = j;
                    while k < b.len() && b[k] == b'`' {
                        k += 1;
                    }
                    if k - rs == n {
                        closed = Some(k);
                        break;
                    }
                    j = k;
                } else {
                    j += 1;
                }
            }
            if let Some(end) = closed {
                out.push_str(&input[start..end]);
                at_line_start = false;
                i = end;
            } else {
                out.push_str(&input[start..start + n]);
                at_line_start = false;
                i = start + n;
            }
            continue;
        }

        // 反斜杠：处理 `\(` / `\[` 定界符，其余转义原样保留。
        if b[i] == b'\\' && i + 1 < b.len() {
            match b[i + 1] {
                b'(' => {
                    if let Some((content_end, close_end)) = find_latex_close(input, i + 2, b')') {
                        let content = &input[i + 2..content_end];
                        let trimmed = content.trim();
                        if !trimmed.is_empty() && !content.contains('\n') && !content.contains('\r')
                        {
                            if contains_unescaped_dollar(trimmed) && !trimmed.contains('`') {
                                out.push_str("$`");
                                out.push_str(trimmed);
                                out.push_str("`$");
                            } else {
                                out.push('$');
                                out.push_str(trimmed);
                                out.push('$');
                            }
                            at_line_start = false;
                            i = close_end;
                            continue;
                        }
                    }
                    out.push_str("\\(");
                    at_line_start = false;
                    i += 2;
                    continue;
                }
                b'[' => {
                    if let Some((content_end, close_end)) = find_latex_close(input, i + 2, b']') {
                        let content = &input[i + 2..content_end];
                        let trimmed = content.trim();
                        if !trimmed.is_empty() {
                            if content.contains('\n') || content.contains('\r') {
                                out.push_str("$$\n");
                                out.push_str(trimmed);
                                out.push_str("\n$$");
                            } else {
                                out.push_str("$$");
                                out.push_str(trimmed);
                                out.push_str("$$");
                            }
                            let last = out.chars().next_back();
                            at_line_start = last == Some('\n');
                            i = close_end;
                            continue;
                        }
                    }
                    out.push_str("\\[");
                    at_line_start = false;
                    i += 2;
                    continue;
                }
                _ => {
                    // 保留反斜杠与紧随的字符（可能是 `\\` 转义对）。
                    out.push('\\');
                    let next = char_at_byte(input, i + 1).unwrap_or('\0');
                    if next != '\0' {
                        out.push(next);
                    }
                    at_line_start = false;
                    i = next_byte_after_char(input, i + 1, next);
                    continue;
                }
            }
        }

        let Some(ch) = char_at_byte(input, i) else {
            break;
        };
        out.push(ch);
        at_line_start = ch == '\n';
        i += ch.len_utf8();
    }

    out
}

/// `normalize_latex_delimiters` 的语义化别名。
pub fn convert_latex_delimiters(input: &str) -> String {
    normalize_latex_delimiters(input)
}

/// 粘贴文本时使用的数学公式规范化入口。
pub fn normalize_math_paste(input: &str) -> String {
    normalize_latex_delimiters(input)
}

/// 判断一段粘贴文本是否含可自动转换的 AI LaTeX 定界符（供调用方零拷贝跳过）。
pub fn has_latex_delimiters(input: &str) -> bool {
    input.contains("\\(") || input.contains("\\[")
}

/// 供标题/大纲/查找等只看纯文本的场景使用：把常见 LaTeX 命令折成可读符号。
pub fn math_pretty(tex: &str) -> String {
    let mut s = tex.to_string();
    const PAIRS: &[(&str, &str)] = &[
        ("\\times", "×"),
        ("\\cdot", "·"),
        ("\\int", "∫"),
        ("\\sum", "∑"),
        ("\\alpha", "α"),
        ("\\beta", "β"),
        ("\\gamma", "γ"),
        ("\\delta", "δ"),
        ("\\pi", "π"),
        ("\\infty", "∞"),
        ("\\sqrt", "√"),
        ("\\leq", "≤"),
        ("\\geq", "≥"),
        ("\\neq", "≠"),
        ("\\rightarrow", "→"),
        ("\\Rightarrow", "⇒"),
        ("\\in", "∈"),
        ("\\partial", "∂"),
        ("\\nabla", "∇"),
        ("\\approx", "≈"),
        ("\\pm", "±"),
        ("\\frac", ""),
        ("\\left", ""),
        ("\\right", ""),
        ("{", ""),
        ("}", ""),
        ("$$", ""),
    ];
    for (a, b) in PAIRS {
        s = s.replace(a, b);
    }
    s
}

/// 一个公式在源码中的区间（行内解析辅助）。
pub fn span_range(m: &ByteMathMatch, base: usize) -> Range<usize> {
    base..base + m.end
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chars(s: &str) -> Vec<char> {
        s.chars().collect()
    }

    /// 字符扫描结果换算成字节区间，用于和字节版逐项比对。
    fn char_match_as_bytes(s: &str, m: CharMathMatch) -> ByteMathMatch {
        let to_byte = |ci: usize| s.char_indices().nth(ci).map(|(b, _)| b).unwrap_or(s.len());
        ByteMathMatch {
            end: to_byte(m.end),
            content_start: to_byte(m.content_start),
            content_end: to_byte(m.content_end),
            tex: m.tex,
            form: m.form,
        }
    }

    #[test]
    fn standard_inline_dollar_is_recognized() {
        let s = "前 $x^2 + y^2$ 后";
        let c = chars(s);
        let i = c.iter().position(|&ch| ch == '$').unwrap();
        let m = scan_inline_math_chars(&c, i).expect("应识别标准行内公式");
        assert_eq!(m.tex, "x^2 + y^2");
        assert_eq!(m.form, MathForm::Dollar);
        assert_eq!(
            c[m.content_start..m.content_end].iter().collect::<String>(),
            m.tex
        );
        assert_eq!(s_byte_slice(s, &m), "x^2 + y^2");
        assert_eq!(
            char_match_as_bytes(s, m.clone()),
            scan_inline_math_bytes(s, s.char_indices().nth(i).unwrap().0).unwrap()
        );
    }

    fn s_byte_slice(s: &str, m: &CharMathMatch) -> String {
        // 用字符下标切片：供中文场景校验内容区间
        let bytes = char_match_as_bytes(s, m.clone());
        s[bytes.content_start..bytes.content_end].to_string()
    }

    #[test]
    fn currency_dollars_are_not_math() {
        for s in [
            "价格 $5 和 $10",
            "价格 $5 和 $10 美元",
            "这是 $ 空格开头 $ 的普通文本",
            "$5 和 $x$", // 第一个 `$` 不能跨过非法闭合去吞掉后面的公式
            "从 $100 涨到 $200",
        ] {
            let c = chars(s);
            let found: Vec<_> = (0..c.len())
                .filter_map(|i| scan_inline_math_chars(&c, i))
                .collect();
            let expected = match s {
                "$5 和 $x$" => vec!["x"],
                _ => vec![],
            };
            assert_eq!(
                found.iter().map(|m| m.tex.as_str()).collect::<Vec<_>>(),
                expected,
                "金额文本不应误配公式：{s}"
            );
        }
    }

    #[test]
    fn closing_dollar_rules_match_pandoc_and_obsidian() {
        let none = |s: &str| {
            let c = chars(s);
            (0..c.len()).all(|i| scan_inline_math_chars(&c, i).is_none())
        };
        assert!(none("$x $"), "闭 `$` 左侧空白不识别");
        assert!(none("$ x$"), "开 `$` 右侧空白不识别");
        assert!(none("$x$2"), "闭 `$` 后紧跟数字不识别（Pandoc 规则）");
        assert!(none("\\$x$"), "被转义的开 `$` 不识别");
        assert!(none("$x\n$"), "行内公式不跨换行");

        let ok = |s: &str, tex: &str| {
            let c = chars(s);
            let i = c.iter().position(|&ch| ch == '$').unwrap();
            let m = scan_inline_math_chars(&c, i).unwrap_or_else(|| panic!("应识别：{s}"));
            assert_eq!(m.tex, tex, "公式内容不符：{s}");
        };
        ok("$x$", "x");
        ok("$x$，然后", "x");
        ok("价格为 $x+1$。", "x+1");
        ok("$4$", "4");
    }

    #[test]
    fn digit_after_close_does_not_swallow_following_formula() {
        let c = chars("$x$2$y$");
        let m0 = scan_inline_math_chars(&c, 0);
        assert!(
            m0.is_none(),
            "第一个开 `$` 后紧跟数字的闭合非法，应放弃当前 opener"
        );
        let last = c
            .iter()
            .enumerate()
            .skip(3)
            .find(|&(_, ch)| *ch == '$')
            .unwrap()
            .0;
        let m = scan_inline_math_chars(&c, last).expect("后面的 $y$ 仍应识别");
        assert_eq!(m.tex, "y");
    }

    #[test]
    fn escaped_dollars_and_escaped_backslash() {
        let c = chars("$a\\$b$");
        let m = scan_inline_math_chars(&c, 0).unwrap();
        assert_eq!(m.tex, "a\\$b");
        let c2 = chars("\\\\$x$");
        assert!(scan_inline_math_chars(&c2, 0).is_none());
        let m2 = scan_inline_math_chars(&c2, 2).expect("两个反斜杠后是未转义的 `$`");
        assert_eq!(m2.tex, "x");
    }

    #[test]
    fn dollar_backtick_variant_extracts_tex_with_exact_offsets() {
        let s = "前 $`x + $y`$ 后";
        let c = chars(s);
        let i = c.iter().position(|&ch| ch == '$').unwrap();
        let m = scan_inline_math_chars(&c, i).unwrap();
        assert_eq!(m.form, MathForm::DollarBacktick);
        assert_eq!(m.tex, "x + $y");
        assert_eq!(s_byte_slice(s, &m), m.tex);
        let bm = scan_inline_math_bytes(s, s.char_indices().nth(i).unwrap().0).unwrap();
        assert_eq!(bm, char_match_as_bytes(s, m));
        assert_eq!(&s[bm.content_start..bm.content_end], "x + $y");

        // Markdown 代码段的单空格保护：两侧各一个空格时剥掉
        let padded = "$` x `$";
        let m = scan_inline_math_chars(&chars(padded), 0).unwrap();
        assert_eq!(m.tex, "x");
        assert_eq!(&padded[m.content_start..m.content_end], "x");
        let bm = scan_inline_math_bytes(padded, 0).unwrap();
        assert_eq!(&padded[bm.content_start..bm.content_end], "x");

        // 只有空格时不算公式
        assert!(scan_inline_math_chars(&chars("$`  `$"), 0).is_none());
        assert!(scan_inline_math_bytes("$`  `$", 0).is_none());
    }

    #[test]
    fn caret_math_supports_common_cases_and_rejects_exponents() {
        if !SUPPORT_CARET_MATH {
            return;
        }
        let ok = |s: &str, idx: usize, tex: &str| {
            let c = chars(s);
            let m = scan_inline_math_chars(&c, idx).unwrap_or_else(|| panic!("应识别：{s}"));
            assert_eq!(m.tex, tex, "公式内容不符：{s}");
            assert_eq!(m.form, MathForm::Caret);
        };
        ok("^x^", 0, "x");
        ok("值 ^a+b^ 结束", 2, "a+b");
        ok("^\\alpha^", 0, "\\alpha");

        let c = chars("H^2^O");
        assert!(scan_inline_math_chars(&c, 1).is_none(), "x^2^ 不是公式");
        let c = chars("x^2^");
        assert!(scan_inline_math_chars(&c, 1).is_none(), "x^2^ 不是公式");
        let c = chars("^_^");
        assert!(scan_inline_math_chars(&c, 0).is_none(), "^_^ 不含公式内容");
        let c = chars("^x");
        assert!(scan_inline_math_chars(&c, 0).is_none(), "未闭合不识别");
        let c = chars("^x^2");
        assert!(
            scan_inline_math_chars(&c, 0).is_none(),
            "闭 `^` 后紧跟字母数字不识别"
        );
    }

    #[test]
    fn latex_delimiters_inline() {
        let s = "前 \\(x+1\\) 后";
        let c = chars(s);
        let i = c.iter().position(|&ch| ch == '\\').unwrap();
        let m = scan_inline_math_chars(&c, i).unwrap();
        assert_eq!(m.form, MathForm::LatexParen);
        assert_eq!(m.tex, "x+1");
        assert_eq!(s_byte_slice(s, &m), "x+1");

        let s = "前 \\[x^2\\] 后";
        let c = chars(s);
        let i = c.iter().position(|&ch| ch == '\\').unwrap();
        let m = scan_inline_math_chars(&c, i).unwrap();
        assert_eq!(m.form, MathForm::LatexBracket);
        assert_eq!(m.tex, "x^2");

        // 未闭合不识别；转义的双反斜杠不是定界符
        assert!(scan_inline_math_chars(&chars("\\(x"), 0).is_none());
        assert!(scan_inline_math_chars(&chars("\\\\(x\\\\)"), 0).is_none());
    }

    #[test]
    fn display_math_inline_scanner_handles_double_dollar() {
        let s = "前 $$E = mc^2$$ 后";
        let c = chars(s);
        let i = c.iter().position(|&ch| ch == '$').unwrap();
        let m = scan_inline_math_chars(&c, i).unwrap();
        assert_eq!(m.form, MathForm::DisplayDollar);
        assert_eq!(m.tex, "E = mc^2");
        assert_eq!(s_byte_slice(s, &m), "E = mc^2");
    }

    #[test]
    fn char_and_byte_scanners_agree_everywhere() {
        let samples = [
            "前 $x^2 + y^2$ 后",
            "价格 $5 和 $10",
            "价格 $5 和 $x$ 结束",
            "$a\\$b$",
            "\\\\$x$",
            "前 $`x + $y`$ 后",
            "$` x `$",
            "值 ^a+b^ 结束",
            "H^2^O 与 x^2^",
            "^\\alpha^ 与 ^_^",
            "前 \\(x+1\\) 后",
            "前 \\[x^2\\] 后",
            "未闭合 \\(x",
            "前 $$E = mc^2$$ 后",
            "中文$x$中文$y$",
            "$x$2$y$",
            "$x $ 和 $ y$",
            "a\\\\(x\\\\)b",
            "$$ 不是行内 $$ 后",
        ];
        for s in samples {
            let c = chars(s);
            for ci in 0..c.len() {
                let byte_i = s.char_indices().nth(ci).unwrap().0;
                let by_char = scan_inline_math_chars(&c, ci);
                let by_byte = scan_inline_math_bytes(s, byte_i);
                let converted = by_char.map(|m| char_match_as_bytes(s, m));
                assert_eq!(
                    converted, by_byte,
                    "字符/字节扫描结果不一致：{s:?} at char {ci} byte {byte_i}"
                );
            }
        }
    }

    #[test]
    fn display_block_single_line_does_not_swallow_next_lines() {
        let lines = ["$$E = mc^2$$", "下一段正文", "还有一行"];
        let b = parse_display_math_block(&lines, 0).unwrap();
        assert_eq!(b.tex, "E = mc^2");
        assert_eq!(b.end, 1, "单行块只应占一行");
        assert!(b.closed);
        assert_eq!(b.source, "$$E = mc^2$$");

        // 闭合后还有尾文时不当块级，交给行内解析
        assert!(parse_display_math_block(&["$$E$$ 尾文"], 0).is_none());
        // 空内容不是公式
        assert!(parse_display_math_block(&["$$$$"], 0).is_none());
    }

    #[test]
    fn display_block_multiline_forms() {
        let lines = ["$$", "a = b", "c = d", "$$", "tail"];
        let b = parse_display_math_block(&lines, 0).unwrap();
        assert_eq!(b.tex, "a = b\nc = d");
        assert_eq!(b.end, 4);
        assert!(b.closed);
        assert_eq!(b.source, "$$\na = b\nc = d\n$$");

        // 首行带正文
        let lines = ["$$ a = b", "c = d", "$$"];
        let b = parse_display_math_block(&lines, 0).unwrap();
        assert_eq!(b.tex, "a = b\nc = d");
        assert_eq!(b.end, 3);

        // 末行在正文后闭合
        let lines = ["$$", "a = b", "c = d $$", "tail"];
        let b = parse_display_math_block(&lines, 0).unwrap();
        assert_eq!(b.tex, "a = b\nc = d");
        assert_eq!(b.end, 3);
        assert!(b.closed);

        // 未闭合：沿用旧行为收至文末并标记 closed=false
        let lines = ["$$", "a = b", "c = d"];
        let b = parse_display_math_block(&lines, 0).unwrap();
        assert_eq!(b.tex, "a = b\nc = d");
        assert_eq!(b.end, 3);
        assert!(!b.closed);
    }

    #[test]
    fn display_block_latex_bracket_forms() {
        let b = parse_display_math_block(&["\\[E = mc^2\\]"], 0).unwrap();
        assert_eq!(b.tex, "E = mc^2");
        assert_eq!(b.end, 1);
        assert_eq!(b.form, MathForm::LatexBracket);

        let lines = ["\\[", "a = b", "c = d", "\\]", "tail"];
        let b = parse_display_math_block(&lines, 0).unwrap();
        assert_eq!(b.tex, "a = b\nc = d");
        assert_eq!(b.end, 4);

        let lines = ["\\[ a = b", "c = d \\]", "tail"];
        let b = parse_display_math_block(&lines, 0).unwrap();
        assert_eq!(b.tex, "a = b\nc = d");
        assert_eq!(b.end, 2);

        // 未闭合的 `\[` 不收块，避免误吞正文
        assert!(parse_display_math_block(&["\\[", "a = b"], 0).is_none());
        assert!(parse_display_math_block(&["\\[a = b\\] tail"], 0).is_none());
    }

    #[test]
    fn legacy_extractors_share_the_same_rules() {
        assert_eq!(inline_math_tex("前 $x^2$ 后").as_deref(), Some("x^2"));
        assert_eq!(inline_math_tex("价格 $5 和 $10").as_deref(), None);
        assert_eq!(inline_math_tex("代码 `$x$` 里不算").as_deref(), None);
        assert_eq!(inline_math_tex("^a^").as_deref(), Some("a"));
        assert_eq!(inline_math_tex("前 \\(y\\) 后").as_deref(), Some("y"));

        assert_eq!(
            display_math_tex("$$\nE = mc^2\n$$").as_deref(),
            Some("\nE = mc^2\n")
        );
        assert_eq!(
            display_math_tex("$$E = mc^2$$").as_deref(),
            Some("E = mc^2")
        );
        assert_eq!(display_math_tex("\\[a+b\\]").as_deref(), Some("a+b"));
        assert_eq!(display_math_tex("普通文本"), None);

        let fence = "```math\n\\frac{a}{b} = c\n```";
        assert_eq!(math_fence_tex(fence).as_deref(), Some("\\frac{a}{b} = c\n"));
        assert_eq!(math_fence_tex("```rust\nlet x = 1;\n```"), None);
    }

    #[test]
    fn normalize_ai_latex_delimiters() {
        assert_eq!(normalize_latex_delimiters("\\(x+1\\)"), "$x+1$");
        assert_eq!(normalize_latex_delimiters("前 \\(x+1\\) 后"), "前 $x+1$ 后");
        assert_eq!(normalize_latex_delimiters("\\[E = mc^2\\]"), "$$E = mc^2$$");
        assert_eq!(
            normalize_latex_delimiters("\\[\n\\frac{a}{b} = c\n\\]"),
            "$$\n\\frac{a}{b} = c\n$$"
        );
        // 公式内容含 `$` 时改用 GitHub 的 `$`...`$` 变体，避免金额/边界冲突
        assert_eq!(normalize_latex_delimiters("\\(x$y\\)"), "$`x$y`$");
        // 空内容/未闭合保持原样
        assert_eq!(normalize_latex_delimiters("\\(\\)"), "\\(\\)");
        assert_eq!(normalize_latex_delimiters("\\(x"), "\\(x");
        assert_eq!(normalize_latex_delimiters("\\[x"), "\\[x");
        // 已经转好的输入是幂等的
        assert_eq!(
            normalize_latex_delimiters("$x+1$ 与 $$E$$"),
            "$x+1$ 与 $$E$$"
        );
        // 便捷别名与判定
        assert!(has_latex_delimiters("\\(x\\)"));
        assert!(!has_latex_delimiters("$x$"));
        assert_eq!(convert_latex_delimiters("\\(x\\)"), "$x$");
        assert_eq!(normalize_math_paste("\\(x\\)"), "$x$");
    }

    #[test]
    fn normalize_skips_code_and_preserves_escaped_backslashes() {
        let fenced = "```latex\n\\(x+1\\)\n```";
        assert_eq!(normalize_latex_delimiters(fenced), fenced);
        let tilde = "~~~\n\\[x\\]\n~~~";
        assert_eq!(normalize_latex_delimiters(tilde), tilde);
        let inline = "行内 `\\(x+1\\)` 保持";
        assert_eq!(normalize_latex_delimiters(inline), inline);
        // `\\(` 是被转义的反斜杠加左括号，不应被当成 AI 定界符
        assert_eq!(normalize_latex_delimiters("\\\\(x+1)"), "\\\\(x+1)");
        // 公式里含嵌套 LaTeX 命令时，`\)` 之前的其他反斜杠不被误判为闭合
        assert_eq!(
            normalize_latex_delimiters("\\(a\\\\b + \\alpha\\)"),
            "$a\\\\b + \\alpha$"
        );
    }

    #[test]
    fn block_latex_prefers_fence_then_display_then_fallback() {
        let fence = "```math\nx^2\n```";
        assert_eq!(block_latex(fence, "fallback").as_deref(), Some("x^2\n"));
        assert_eq!(block_latex("$$x^2$$", "fallback").as_deref(), Some("x^2"));
        assert_eq!(
            block_latex("no delimiters", " fallback ").as_deref(),
            Some("fallback")
        );
        assert_eq!(block_latex("no delimiters", "  "), None);
    }
}
